//! The HuC6280: a 65C02 core with Hudson's additions, the MMU (eight mapping registers over a
//! 21-bit physical space) and the two clock speeds. The on-chip timer, interrupt controller and
//! PSG live on the bus side (`crate::bus`), which owns their registers at physical $1FEC00-$1FF7FF.
//!
//! Based on a copy of Crabapple's 6502 (`nes-core/src/cpu` at b3071eb, see docs/CLEAN-ROOM.md).
//! The NES core is bus-cycle exact; the HuC6280's documentation gives cycle counts per
//! instruction, not per bus cycle, so this core is table-driven instead: every instruction adds its
//! count from Hudson's HuC6280 Software Manual ("Number of Cycles", SS-17 to SS-108) to the bus
//! clock when it ends, plus the documented extras (a taken branch +2, decimal ADC/SBC +1, the T
//! flag's memory operation +3, block transfers 17 + 6 per byte, ticked byte by byte).
//!
//! Interrupts (Hardware Manual HB-12 to HB-17): sampled after each instruction. Priority TIMER >
//! IRQ1 > IRQ2 (vectors $FFFA, $FFF8, $FFF6); BRK shares IRQ2's vector and pushes B set. An
//! interrupt pushes PCH, PCL, P (B clear, T as it is), sets I and clears D. NMI is not wired on the
//! PC Engine and is not modelled.

mod ops;
#[cfg(test)]
mod tests;

#[cfg(feature = "savestate")]
use serde::{Deserialize, Serialize};

pub const C: u8 = 0x01;
pub const Z: u8 = 0x02;
pub const I: u8 = 0x04;
pub const D: u8 = 0x08;
pub const B: u8 = 0x10;
/// The memory operation flag (Hudson's T, where the 6502 has an unused bit).
pub const T: u8 = 0x20;
pub const V: u8 = 0x40;
pub const N: u8 = 0x80;

pub const IRQ2_VECTOR: u16 = 0xFFF6;
pub const IRQ1_VECTOR: u16 = 0xFFF8;
pub const TIMER_VECTOR: u16 = 0xFFFA;
pub const RESET_VECTOR: u16 = 0xFFFE;

/// Interrupt request bits, as the interrupt request register ($1403) reads them.
pub const IRQ2: u8 = 0x01;
pub const IRQ1: u8 = 0x02;
pub const TIQ: u8 = 0x04;

/// The VDC ($1FE000-$1FE3FF) and the VCE ($1FE400-$1FE7FF) sit outside the CPU: every access to
/// them, a read, a write or an instruction fetch, takes one more cycle (pcetech.txt 3., note 3).
#[inline]
pub(crate) fn video_penalty(phys: u32) -> u32 {
    (phys >> 11 == 0x1FE000 >> 11) as u32
}

/// What the CPU sees of the rest of the machine. Addresses are physical (21 bits): the CPU
/// applies its mapping registers before every access.
pub trait CpuBus {
    fn read(&mut self, addr: u32) -> u8;
    fn write(&mut self, addr: u32, v: u8);
    /// Side-effect-free read for tracing and debugging.
    fn peek(&self, addr: u32) -> u8;
    /// `cycles` CPU cycles have elapsed at the current speed (see [`CpuBus::set_fast`]).
    fn tick(&mut self, cycles: u32);
    /// The interrupt requests not masked by the interrupt disable register ($1402), as
    /// [`IRQ2`] | [`IRQ1`] | [`TIQ`]. The CPU applies the I flag.
    fn irq(&self) -> u8 {
        0
    }
    /// CSH (true, 7.16 MHz) or CSL (false, 1.79 MHz).
    fn set_fast(&mut self, _fast: bool) {}
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub s: u8,
    pub p: u8,
    pub pc: u16,
    /// MPR0-MPR7: the physical bank (8 KB) behind each logical 8 KB page.
    pub mpr: [u8; 8],
    /// CSH: 7.16 MHz (master clock / 3). CSL (after reset): 1.79 MHz (master clock / 12).
    pub fast: bool,
    /// The logical address of the zero page (`$2000` on the HuC6280: SS-11, "its high-order
    /// byte always contains the logical address 20h"); the stack is the page after it (HB-3).
    /// Only the 65C02 SingleStepTests move it, to $0000.
    pub zp: u16,
    pub instr_count: u64,
    /// CPU cycles run since power-on.
    pub cycles: u64,
    /// The T flag as the current instruction's fetch found it (it is cleared by that fetch).
    t_mode: bool,
    /// Cycles of the instruction in progress, ticked when it ends.
    cyc: u32,
    /// What TMA #$00 returns: the last value TAM wrote (with a bit set) or TMA read
    /// (pcetech.txt 2.).
    pub mpr_latch: u8,
    pending_reset: bool,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    /// Power-on state; the first `step` runs the reset sequence.
    pub fn new() -> Self {
        Cpu {
            a: 0,
            x: 0,
            y: 0,
            s: 0,
            p: I,
            pc: 0,
            mpr: [0; 8],
            fast: false,
            zp: 0x2000,
            instr_count: 0,
            cycles: 0,
            t_mode: false,
            cyc: 0,
            mpr_latch: 0,
            pending_reset: true,
        }
    }

    /// A CPU that starts executing at `pc` with the identity mapping (MPRi = i) and the zero page
    /// at $0000: the flat 64 KB machine of the 65C02 test vectors.
    pub fn flat(pc: u16) -> Self {
        Cpu { pc, mpr: [0, 1, 2, 3, 4, 5, 6, 7], zp: 0, pending_reset: false, ..Cpu::new() }
    }

    pub fn request_reset(&mut self) {
        self.pending_reset = true;
    }

    /// The physical address behind logical `addr` (HB-7: the top three bits select an MPR).
    #[inline]
    pub fn phys(&self, addr: u16) -> u32 {
        (self.mpr[(addr >> 13) as usize] as u32) << 13 | (addr & 0x1FFF) as u32
    }

    /// Run one instruction, one interrupt sequence, or the reset sequence.
    pub fn step(&mut self, bus: &mut impl CpuBus) {
        if self.pending_reset {
            self.pending_reset = false;
            self.reset_sequence(bus);
            return;
        }
        if self.p & I == 0 {
            let irq = bus.irq();
            if irq != 0 {
                let vector = if irq & TIQ != 0 {
                    TIMER_VECTOR
                } else if irq & IRQ1 != 0 {
                    IRQ1_VECTOR
                } else {
                    IRQ2_VECTOR
                };
                self.interrupt(bus, vector, false);
                return;
            }
        }
        let op = self.fetch(bus);
        // HB-5: T is "reset in the fetch cycle of the next instruction" and acts on that one.
        self.t_mode = self.p & T != 0;
        self.p &= !T;
        self.cyc = CYCLES[op as usize] as u32;
        self.execute(op, bus);
        self.instr_count += 1;
        self.end(bus);
    }

    /// Ticks the cycles of the instruction or sequence that just ended.
    #[inline]
    fn end(&mut self, bus: &mut impl CpuBus) {
        bus.tick(self.cyc);
        self.cycles += self.cyc as u64;
        self.cyc = 0;
    }

    // ---- memory primitives (logical addresses) ----------------------------------------------

    #[inline]
    pub(crate) fn rd(&mut self, bus: &mut impl CpuBus, addr: u16) -> u8 {
        let p = self.phys(addr);
        self.cyc += video_penalty(p);
        bus.read(p)
    }

    #[inline]
    pub(crate) fn wr(&mut self, bus: &mut impl CpuBus, addr: u16, v: u8) {
        let p = self.phys(addr);
        self.cyc += video_penalty(p);
        bus.write(p, v)
    }

    #[inline]
    pub(crate) fn fetch(&mut self, bus: &mut impl CpuBus) -> u8 {
        let v = self.rd(bus, self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    #[inline]
    pub(crate) fn fetch16(&mut self, bus: &mut impl CpuBus) -> u16 {
        let lo = self.fetch(bus) as u16;
        let hi = self.fetch(bus) as u16;
        hi << 8 | lo
    }

    /// The zero-page byte at `zz`.
    #[inline]
    pub(crate) fn zp_addr(&self, zz: u8) -> u16 {
        self.zp | zz as u16
    }

    #[inline]
    pub(crate) fn push(&mut self, bus: &mut impl CpuBus, v: u8) {
        let a = self.zp + 0x100 + self.s as u16;
        self.wr(bus, a, v);
        self.s = self.s.wrapping_sub(1);
    }

    #[inline]
    pub(crate) fn pull(&mut self, bus: &mut impl CpuBus) -> u8 {
        self.s = self.s.wrapping_add(1);
        let a = self.zp + 0x100 + self.s as u16;
        self.rd(bus, a)
    }

    #[inline]
    pub(crate) fn set_nz(&mut self, v: u8) {
        self.p = (self.p & !(N | Z)) | (v & N) | if v == 0 { Z } else { 0 };
    }

    #[inline]
    pub(crate) fn flag(&mut self, f: u8, on: bool) {
        if on { self.p |= f } else { self.p &= !f }
    }

    // ---- sequences --------------------------------------------------------------------------

    /// HB-18: I set, D and T clear, MPR7 = 0, low speed; the vector is read through MPR7 (so
    /// from physical $001FFE). The other MPRs and S are left as they were.
    fn reset_sequence(&mut self, bus: &mut impl CpuBus) {
        self.p = (self.p | I) & !(D | T);
        self.mpr[7] = 0;
        self.fast = false;
        bus.set_fast(false);
        let lo = self.rd(bus, RESET_VECTOR) as u16;
        let hi = self.rd(bus, RESET_VECTOR + 1) as u16;
        self.pc = hi << 8 | lo;
        self.cyc = 8;
        self.end(bus);
    }

    /// An interrupt (`brk == false`) or BRK (opcode and padding already fetched): push PCH, PCL
    /// and P, set I, clear D, jump through `vector`. Eight cycles (BRK's count, SS-30; the
    /// manuals give no separate count for the hardware sequence).
    pub(crate) fn interrupt(&mut self, bus: &mut impl CpuBus, vector: u16, brk: bool) {
        self.push(bus, (self.pc >> 8) as u8);
        self.push(bus, self.pc as u8);
        let p = if brk { self.p | B } else { self.p & !B };
        self.push(bus, p);
        self.p = (self.p | I) & !D;
        let lo = self.rd(bus, vector) as u16;
        let hi = self.rd(bus, vector + 1) as u16;
        self.pc = hi << 8 | lo;
        if !brk {
            self.cyc = 8;
            self.end(bus);
        }
    }
}

/// Cycles per opcode from Hudson's HuC6280 Software Manual (SS-17 to SS-108) and the instruction
/// map (HB-25), before the documented extras. Opcodes the map leaves blank run as two-cycle,
/// one-byte NOPs (an assumption; see docs/COMPAT.md "CPU").
#[rustfmt::skip]
pub(crate) const CYCLES: [u8; 256] = [
//  0  1  2  3  4  5  6  7  8  9  A  B  C  D  E  F
    8, 7, 3, 4, 6, 4, 6, 7, 3, 2, 2, 2, 7, 5, 7, 6, // 0
    2, 7, 7, 4, 6, 4, 6, 7, 2, 5, 2, 2, 7, 5, 7, 6, // 1
    7, 7, 3, 4, 4, 4, 6, 7, 4, 2, 2, 2, 5, 5, 7, 6, // 2
    2, 7, 7, 2, 4, 4, 6, 7, 2, 5, 2, 2, 5, 5, 7, 6, // 3
    7, 7, 3, 4, 8, 4, 6, 7, 3, 2, 2, 2, 4, 5, 7, 6, // 4
    2, 7, 7, 5, 3, 4, 6, 7, 2, 5, 3, 2, 2, 5, 7, 6, // 5
    7, 7, 2, 2, 4, 4, 6, 7, 4, 2, 2, 2, 7, 5, 7, 6, // 6
    2, 7, 7,17, 4, 4, 6, 7, 2, 5, 4, 2, 7, 5, 7, 6, // 7
    4, 7, 2, 7, 4, 4, 4, 7, 2, 2, 2, 2, 5, 5, 5, 6, // 8
    2, 7, 7, 8, 4, 4, 4, 7, 2, 5, 2, 2, 5, 5, 5, 6, // 9
    2, 7, 2, 7, 4, 4, 4, 7, 2, 2, 2, 2, 5, 5, 5, 6, // A
    2, 7, 7, 8, 4, 4, 4, 7, 2, 5, 2, 2, 5, 5, 5, 6, // B
    2, 7, 2,17, 4, 4, 6, 7, 2, 2, 2, 2, 5, 5, 7, 6, // C
    2, 7, 7,17, 3, 4, 6, 7, 2, 5, 3, 2, 2, 5, 7, 6, // D
    2, 7, 2,17, 4, 4, 6, 7, 2, 2, 2, 2, 5, 5, 7, 6, // E
    2, 7, 7,17, 2, 4, 6, 7, 2, 5, 4, 2, 2, 5, 7, 6, // F
];
