//! Opcode execution. Cycle counts come from `CYCLES` (mod.rs); this file adds only the documented
//! extras. Addressing follows the Software Manual's section 3: the zero page and the stack are at
//! logical $2000 and $2100, zero-page pointers wrap within the page, and indexed modes have no
//! page-crossing penalty.

use super::{B, C, Cpu, CpuBus, D, I, IRQ2_VECTOR, N, T, V, Z};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Imm,
    Zp,
    Zpx,
    Zpy,
    /// (ZZ): zero page indirect.
    Ind,
    /// (ZZ,X)
    Indx,
    /// (ZZ),Y
    Indy,
    Abs,
    Absx,
    Absy,
}

/// The block transfers' address steps (HB-6, Table 2-1-1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Inc,
    Dec,
    Fixed,
    /// +1, -1, +1, ... ("post-increment precedes post-decrement").
    Alt,
}

impl Cpu {
    /// A 16-bit pointer from the zero page, the high byte wrapping within the page.
    #[inline]
    fn zp_ptr(&mut self, bus: &mut impl CpuBus, zz: u8) -> u16 {
        let lo = self.rd(bus, self.zp_addr(zz)) as u16;
        let hi = self.rd(bus, self.zp_addr(zz.wrapping_add(1))) as u16;
        hi << 8 | lo
    }

    /// The effective (logical) address of `mode`.
    fn ea(&mut self, bus: &mut impl CpuBus, mode: Mode) -> u16 {
        match mode {
            Mode::Imm => {
                let a = self.pc;
                self.pc = self.pc.wrapping_add(1);
                a
            }
            Mode::Zp => {
                let zz = self.fetch(bus);
                self.zp_addr(zz)
            }
            Mode::Zpx => {
                let zz = self.fetch(bus).wrapping_add(self.x);
                self.zp_addr(zz)
            }
            Mode::Zpy => {
                let zz = self.fetch(bus).wrapping_add(self.y);
                self.zp_addr(zz)
            }
            Mode::Ind => {
                let zz = self.fetch(bus);
                self.zp_ptr(bus, zz)
            }
            Mode::Indx => {
                let zz = self.fetch(bus).wrapping_add(self.x);
                self.zp_ptr(bus, zz)
            }
            Mode::Indy => {
                let zz = self.fetch(bus);
                self.zp_ptr(bus, zz).wrapping_add(self.y as u16)
            }
            Mode::Abs => self.fetch16(bus),
            Mode::Absx => self.fetch16(bus).wrapping_add(self.x as u16),
            Mode::Absy => self.fetch16(bus).wrapping_add(self.y as u16),
        }
    }

    #[inline]
    fn read_op(&mut self, bus: &mut impl CpuBus, mode: Mode) -> u8 {
        let a = self.ea(bus, mode);
        self.rd(bus, a)
    }

    #[inline]
    fn write_op(&mut self, bus: &mut impl CpuBus, mode: Mode, v: u8) {
        let a = self.ea(bus, mode);
        self.wr(bus, a, v);
    }

    /// Read-modify-write.
    #[inline]
    fn rmw(&mut self, bus: &mut impl CpuBus, mode: Mode, f: fn(&mut Cpu, u8) -> u8) {
        let a = self.ea(bus, mode);
        let v = self.rd(bus, a);
        let r = f(self, v);
        self.wr(bus, a, r);
    }

    /// ORA/AND/EOR/ADC: on A, or with T set (SET just before) on the zero-page byte at X, for
    /// three more cycles (SS-17, SS-18, SS-47, SS-58).
    fn alu(&mut self, bus: &mut impl CpuBus, mode: Mode, f: fn(&mut Cpu, u8, u8) -> u8) {
        let m = self.read_op(bus, mode);
        if self.t_mode {
            let at = self.zp_addr(self.x);
            let acc = self.rd(bus, at);
            let r = f(self, acc, m);
            self.wr(bus, at, r);
            self.cyc += 3;
        } else {
            let a = self.a;
            self.a = f(self, a, m);
        }
    }

    // ---- ALU --------------------------------------------------------------------------------

    fn ora(&mut self, acc: u8, m: u8) -> u8 {
        let r = acc | m;
        self.set_nz(r);
        r
    }

    fn and(&mut self, acc: u8, m: u8) -> u8 {
        let r = acc & m;
        self.set_nz(r);
        r
    }

    fn eor(&mut self, acc: u8, m: u8) -> u8 {
        let r = acc ^ m;
        self.set_nz(r);
        r
    }

    /// ADC. In decimal mode (one more cycle, SS-17) the result is the 65C02's BCD sum (the
    /// adjustment as the WDC datasheet's decimal mode defines it for valid digits, and the
    /// 65C02's for invalid ones, see docs/CLEAN-ROOM.md) with N and Z from it; Hudson's manual
    /// says V is unaffected.
    fn adc(&mut self, acc: u8, m: u8) -> u8 {
        let c = (self.p & C) as u16;
        if self.p & D != 0 {
            self.cyc += 1;
            let mut lo = (acc & 0x0F) as u16 + (m & 0x0F) as u16 + c;
            if lo >= 0x0A {
                lo = ((lo + 0x06) & 0x0F) + 0x10;
            }
            let mut r = (acc & 0xF0) as u16 + (m & 0xF0) as u16 + lo;
            if r >= 0xA0 {
                r += 0x60;
            }
            self.flag(C, r > 0xFF);
            let r = r as u8;
            self.set_nz(r);
            r
        } else {
            let sum = acc as u16 + m as u16 + c;
            let r = sum as u8;
            self.flag(C, sum > 0xFF);
            self.flag(V, (!(acc ^ m) & (acc ^ r) & 0x80) != 0);
            self.set_nz(r);
            r
        }
    }

    /// SBC, on A only (the T flag does not apply: SS-74). Decimal as for ADC.
    fn sbc(&mut self, m: u8) {
        if self.p & D != 0 {
            self.cyc += 1;
            let borrow = 1 - (self.p & C) as i16;
            let a = self.a as i16;
            let lo = (a & 0x0F) - (m & 0x0F) as i16 - borrow;
            let mut r = a - m as i16 - borrow;
            self.flag(C, r >= 0);
            if r < 0 {
                r -= 0x60;
            }
            if lo < 0 {
                r -= 0x06;
            }
            self.a = r as u8;
            self.set_nz(self.a);
        } else {
            let a = self.a;
            let r = self.adc(a, !m);
            self.a = r;
        }
    }

    fn cmp(&mut self, reg: u8, v: u8) {
        let r = reg.wrapping_sub(v);
        self.flag(C, reg >= v);
        self.set_nz(r);
    }

    /// BIT, TST, TSB, TRB: N and V from memory bits 7 and 6 (HB-5; for every mode, BIT #nn too),
    /// Z from `test`.
    fn test_flags(&mut self, m: u8, test: u8) {
        self.p = (self.p & !(N | V | Z)) | (m & (N | V)) | if test == 0 { Z } else { 0 };
    }

    fn asl(&mut self, v: u8) -> u8 {
        self.flag(C, v & 0x80 != 0);
        let r = v << 1;
        self.set_nz(r);
        r
    }

    fn lsr(&mut self, v: u8) -> u8 {
        self.flag(C, v & 1 != 0);
        let r = v >> 1;
        self.set_nz(r);
        r
    }

    fn rol(&mut self, v: u8) -> u8 {
        let c = self.p & C;
        self.flag(C, v & 0x80 != 0);
        let r = v << 1 | c;
        self.set_nz(r);
        r
    }

    fn ror(&mut self, v: u8) -> u8 {
        let c = self.p & C;
        self.flag(C, v & 1 != 0);
        let r = v >> 1 | c << 7;
        self.set_nz(r);
        r
    }

    fn inc(&mut self, v: u8) -> u8 {
        let r = v.wrapping_add(1);
        self.set_nz(r);
        r
    }

    fn dec(&mut self, v: u8) -> u8 {
        let r = v.wrapping_sub(1);
        self.set_nz(r);
        r
    }

    // ---- control flow -----------------------------------------------------------------------

    /// A relative branch: two more cycles when taken (SS-22 and on).
    fn branch(&mut self, bus: &mut impl CpuBus, cond: bool) {
        let off = self.fetch(bus) as i8;
        if cond {
            self.pc = self.pc.wrapping_add(off as u16);
            self.cyc += 2;
        }
    }

    /// BBRi / BBSi: test bit `bit` of a zero-page byte; two more cycles when taken (SS-20).
    fn bb(&mut self, bus: &mut impl CpuBus, bit: u8, set: bool) {
        let zz = self.fetch(bus);
        let a = self.zp_addr(zz);
        let m = self.rd(bus, a);
        let off = self.fetch(bus) as i8;
        if (m >> bit & 1 != 0) == set {
            self.pc = self.pc.wrapping_add(off as u16);
            self.cyc += 2;
        }
    }

    /// TII, TDD, TIN, TIA, TAI (SS-88 to SS-99, HB-6): A, X and Y are pushed (Y, A, X) and
    /// pulled back; one byte moves per 6 cycles after 17. A length of 0 moves 65,536 bytes. The
    /// bus is ticked byte by byte so the rest of the machine (the VDC's data port above all)
    /// sees each write at its time. Interrupts wait for the end.
    fn block(&mut self, bus: &mut impl CpuBus, src_step: Step, dst_step: Step) {
        let mut src = self.fetch16(bus);
        let mut dst = self.fetch16(bus);
        let len = self.fetch16(bus);
        self.push(bus, self.y);
        self.push(bus, self.a);
        self.push(bus, self.x);
        self.end(bus);
        let mut n: u32 = if len == 0 { 0x10000 } else { len as u32 };
        let (mut s_alt, mut d_alt) = (false, false);
        while n > 0 {
            // 6 cycles a byte, plus one for each VDC or VCE access (pcetech.txt 3.)
            self.cyc = 6;
            // A block transfer reads the PSG, timer, pad and interrupt registers ($0800-$17FF of
            // the I/O page) as zero, without touching the I/O buffer (pcetech.txt 2.).
            let p = self.phys(src);
            let v = if (0x1FE800..0x1FF800).contains(&p) { 0 } else { self.rd(bus, src) };
            self.wr(bus, dst, v);
            src = step(src, src_step, &mut s_alt);
            dst = step(dst, dst_step, &mut d_alt);
            n -= 1;
            self.end(bus);
        }
        self.x = self.pull(bus);
        self.a = self.pull(bus);
        self.y = self.pull(bus);
    }

    pub(crate) fn execute(&mut self, op: u8, bus: &mut impl CpuBus) {
        use Mode::*;
        match op {
            // ---- the 8-mode ALU group (op & 0x1F selects the mode; $x2 is (ZZ)) ----
            0x01 | 0x05 | 0x09 | 0x0D | 0x11 | 0x12 | 0x15 | 0x19 | 0x1D => self.alu(bus, alu_mode(op), Cpu::ora),
            0x21 | 0x25 | 0x29 | 0x2D | 0x31 | 0x32 | 0x35 | 0x39 | 0x3D => self.alu(bus, alu_mode(op), Cpu::and),
            0x41 | 0x45 | 0x49 | 0x4D | 0x51 | 0x52 | 0x55 | 0x59 | 0x5D => self.alu(bus, alu_mode(op), Cpu::eor),
            0x61 | 0x65 | 0x69 | 0x6D | 0x71 | 0x72 | 0x75 | 0x79 | 0x7D => self.alu(bus, alu_mode(op), Cpu::adc),
            0x81 | 0x85 | 0x8D | 0x91 | 0x92 | 0x95 | 0x99 | 0x9D => self.write_op(bus, alu_mode(op), self.a),
            0xA1 | 0xA5 | 0xA9 | 0xAD | 0xB1 | 0xB2 | 0xB5 | 0xB9 | 0xBD => {
                self.a = self.read_op(bus, alu_mode(op));
                self.set_nz(self.a);
            }
            0xC1 | 0xC5 | 0xC9 | 0xCD | 0xD1 | 0xD2 | 0xD5 | 0xD9 | 0xDD => {
                let v = self.read_op(bus, alu_mode(op));
                self.cmp(self.a, v)
            }
            0xE1 | 0xE5 | 0xE9 | 0xED | 0xF1 | 0xF2 | 0xF5 | 0xF9 | 0xFD => {
                let v = self.read_op(bus, alu_mode(op));
                self.sbc(v)
            }

            // ---- X / Y loads, stores, compares ----
            0xA2 | 0xA6 | 0xB6 | 0xAE | 0xBE => {
                let m = match op {
                    0xA2 => Imm,
                    0xA6 => Zp,
                    0xB6 => Zpy,
                    0xAE => Abs,
                    _ => Absy,
                };
                self.x = self.read_op(bus, m);
                self.set_nz(self.x)
            }
            0xA0 | 0xA4 | 0xB4 | 0xAC | 0xBC => {
                let m = match op {
                    0xA0 => Imm,
                    0xA4 => Zp,
                    0xB4 => Zpx,
                    0xAC => Abs,
                    _ => Absx,
                };
                self.y = self.read_op(bus, m);
                self.set_nz(self.y)
            }
            0x86 => self.write_op(bus, Zp, self.x),
            0x96 => self.write_op(bus, Zpy, self.x),
            0x8E => self.write_op(bus, Abs, self.x),
            0x84 => self.write_op(bus, Zp, self.y),
            0x94 => self.write_op(bus, Zpx, self.y),
            0x8C => self.write_op(bus, Abs, self.y),
            0x64 => self.write_op(bus, Zp, 0),
            0x74 => self.write_op(bus, Zpx, 0),
            0x9C => self.write_op(bus, Abs, 0),
            0x9E => self.write_op(bus, Absx, 0),
            0xE0 | 0xE4 | 0xEC => {
                let v = self.read_op(bus, cpxy_mode(op));
                self.cmp(self.x, v)
            }
            0xC0 | 0xC4 | 0xCC => {
                let v = self.read_op(bus, cpxy_mode(op));
                self.cmp(self.y, v)
            }

            // ---- bit tests ----
            0x89 | 0x24 | 0x34 | 0x2C | 0x3C => {
                let m = match op {
                    0x89 => Imm,
                    0x24 => Zp,
                    0x34 => Zpx,
                    0x2C => Abs,
                    _ => Absx,
                };
                let v = self.read_op(bus, m);
                self.test_flags(v, self.a & v)
            }
            0x04 | 0x0C | 0x14 | 0x1C => {
                let a = self.ea(bus, if op & 0x08 != 0 { Abs } else { Zp });
                let m = self.rd(bus, a);
                self.test_flags(m, self.a & m);
                let r = if op & 0x10 != 0 { m & !self.a } else { m | self.a };
                self.wr(bus, a, r);
            }
            // TST #nn, ZZ / ZZ,X / hhll / hhll,X (SS-104)
            0x83 | 0xA3 | 0x93 | 0xB3 => {
                let imm = self.fetch(bus);
                let m = self.read_op(
                    bus,
                    match op {
                        0x83 => Zp,
                        0xA3 => Zpx,
                        0x93 => Abs,
                        _ => Absx,
                    },
                );
                self.test_flags(m, imm & m)
            }
            // RMBi / SMBi
            0x07 | 0x17 | 0x27 | 0x37 | 0x47 | 0x57 | 0x67 | 0x77 | 0x87 | 0x97 | 0xA7 | 0xB7 | 0xC7 | 0xD7 | 0xE7 | 0xF7 => {
                let bit = 1u8 << (op >> 4 & 7);
                let a = self.ea(bus, Zp);
                let m = self.rd(bus, a);
                self.wr(bus, a, if op & 0x80 != 0 { m | bit } else { m & !bit });
            }
            // BBRi / BBSi
            0x0F | 0x1F | 0x2F | 0x3F | 0x4F | 0x5F | 0x6F | 0x7F | 0x8F | 0x9F | 0xAF | 0xBF | 0xCF | 0xDF | 0xEF | 0xFF => {
                self.bb(bus, op >> 4 & 7, op & 0x80 != 0)
            }

            // ---- shifts / inc / dec ----
            0x0A => self.a = self.asl(self.a),
            0x4A => self.a = self.lsr(self.a),
            0x2A => self.a = self.rol(self.a),
            0x6A => self.a = self.ror(self.a),
            0x1A => self.a = self.inc(self.a),
            0x3A => self.a = self.dec(self.a),
            0x06 | 0x16 | 0x0E | 0x1E => self.rmw(bus, rmw_mode(op), Cpu::asl),
            0x46 | 0x56 | 0x4E | 0x5E => self.rmw(bus, rmw_mode(op), Cpu::lsr),
            0x26 | 0x36 | 0x2E | 0x3E => self.rmw(bus, rmw_mode(op), Cpu::rol),
            0x66 | 0x76 | 0x6E | 0x7E => self.rmw(bus, rmw_mode(op), Cpu::ror),
            0xE6 | 0xF6 | 0xEE | 0xFE => self.rmw(bus, rmw_mode(op), Cpu::inc),
            0xC6 | 0xD6 | 0xCE | 0xDE => self.rmw(bus, rmw_mode(op), Cpu::dec),

            // ---- register ops ----
            0xAA => {
                self.x = self.a;
                self.set_nz(self.x)
            }
            0xA8 => {
                self.y = self.a;
                self.set_nz(self.y)
            }
            0x8A => {
                self.a = self.x;
                self.set_nz(self.a)
            }
            0x98 => {
                self.a = self.y;
                self.set_nz(self.a)
            }
            0xBA => {
                self.x = self.s;
                self.set_nz(self.x)
            }
            0x9A => self.s = self.x,
            0xE8 => {
                self.x = self.x.wrapping_add(1);
                self.set_nz(self.x)
            }
            0xC8 => {
                self.y = self.y.wrapping_add(1);
                self.set_nz(self.y)
            }
            0xCA => {
                self.x = self.x.wrapping_sub(1);
                self.set_nz(self.x)
            }
            0x88 => {
                self.y = self.y.wrapping_sub(1);
                self.set_nz(self.y)
            }
            // SAX, SAY, SXY, CLA, CLX, CLY: no flags (SS-34, SS-72, SS-73, SS-87)
            0x22 => std::mem::swap(&mut self.a, &mut self.x),
            0x42 => std::mem::swap(&mut self.a, &mut self.y),
            0x02 => std::mem::swap(&mut self.x, &mut self.y),
            0x62 => self.a = 0,
            0x82 => self.x = 0,
            0xC2 => self.y = 0,

            // ---- flags and speed ----
            0x18 => self.p &= !C,
            0x38 => self.p |= C,
            0x58 => self.p &= !I,
            0x78 => self.p |= I,
            0xB8 => self.p &= !V,
            0xD8 => self.p &= !D,
            0xF8 => self.p |= D,
            0xF4 => self.p |= T,
            0x54 | 0xD4 => {
                self.fast = op == 0xD4;
                bus.set_fast(self.fast);
            }

            // ---- MMU and the VDC's immediate stores ----
            // TAMi: every MPR whose bit is set takes A (HB-8); #$00 writes none and leaves the
            // latch TMA #$00 reads (pcetech.txt 2.).
            0x53 => {
                let sel = self.fetch(bus);
                for i in 0..8 {
                    if sel >> i & 1 != 0 {
                        self.mpr[i] = self.a;
                    }
                }
                if sel != 0 {
                    self.mpr_latch = self.a;
                }
            }
            // TMAi: the lowest selected MPR (several bits set: unverified, docs/COMPAT.md "CPU");
            // #$00 reads the latch: the last value TAM wrote or TMA read (pcetech.txt 2.).
            0x43 => {
                let sel = self.fetch(bus);
                self.a = if sel != 0 { self.mpr[sel.trailing_zeros() as usize] } else { self.mpr_latch };
                self.mpr_latch = self.a;
            }
            // ST0 / ST1 / ST2: immediate data to the HuC6270 at physical $1FE000 / 2 / 3 (HB-8).
            0x03 | 0x13 | 0x23 => {
                let v = self.fetch(bus);
                let port = match op {
                    0x03 => 0,
                    0x13 => 2,
                    _ => 3,
                };
                // pcetech.txt's extra cycle for VDC accesses is not applied here: it names reads,
                // writes and fetches through the address bus, and Hudson's count for ST0-2 (4)
                // is kept (unverified, docs/COMPAT.md "CPU").
                bus.write(0x1FE000 | port, v);
            }

            // ---- stack ----
            0x48 => self.push(bus, self.a),
            0xDA => self.push(bus, self.x),
            0x5A => self.push(bus, self.y),
            // PHP: B reads as 1 and T as 0 (HB-4, HB-5; T was cleared by this fetch).
            0x08 => self.push(bus, self.p | B),
            0x68 => {
                self.a = self.pull(bus);
                self.set_nz(self.a)
            }
            0xFA => {
                self.x = self.pull(bus);
                self.set_nz(self.x)
            }
            0x7A => {
                self.y = self.pull(bus);
                self.set_nz(self.y)
            }
            // PLP and RTI restore every bit, T included (HB-5: an interrupt between SET and the ALU
            // instruction keeps the memory operation).
            0x28 => self.p = self.pull(bus),

            // ---- jumps / calls ----
            0x4C => self.pc = self.fetch16(bus),
            0x6C => {
                let ptr = self.fetch16(bus);
                let lo = self.rd(bus, ptr) as u16;
                let hi = self.rd(bus, ptr.wrapping_add(1)) as u16;
                self.pc = hi << 8 | lo;
            }
            0x7C => {
                let ptr = self.fetch16(bus).wrapping_add(self.x as u16);
                let lo = self.rd(bus, ptr) as u16;
                let hi = self.rd(bus, ptr.wrapping_add(1)) as u16;
                self.pc = hi << 8 | lo;
            }
            // JSR: pushes the address of its last byte (SS-52).
            0x20 => {
                let lo = self.fetch(bus) as u16;
                self.push(bus, (self.pc >> 8) as u8);
                self.push(bus, self.pc as u8);
                let hi = self.fetch(bus) as u16;
                self.pc = hi << 8 | lo;
            }
            // BSR: pushes the address of its last byte too (SS-31).
            0x44 => {
                let off = self.fetch(bus) as i8;
                let ret = self.pc.wrapping_sub(1);
                self.push(bus, (ret >> 8) as u8);
                self.push(bus, ret as u8);
                self.pc = self.pc.wrapping_add(off as u16);
            }
            0x60 => {
                let lo = self.pull(bus) as u16;
                let hi = self.pull(bus) as u16;
                self.pc = (hi << 8 | lo).wrapping_add(1);
            }
            0x40 => {
                self.p = self.pull(bus);
                let lo = self.pull(bus) as u16;
                let hi = self.pull(bus) as u16;
                self.pc = hi << 8 | lo;
            }
            // BRK: pushes BRK + 2, B set; IRQ2's vector (HB-17).
            0x00 => {
                self.pc = self.pc.wrapping_add(1);
                self.interrupt(bus, IRQ2_VECTOR, true)
            }

            // ---- branches ----
            0x10 => self.branch(bus, self.p & N == 0),
            0x30 => self.branch(bus, self.p & N != 0),
            0x50 => self.branch(bus, self.p & V == 0),
            0x70 => self.branch(bus, self.p & V != 0),
            0x90 => self.branch(bus, self.p & C == 0),
            0xB0 => self.branch(bus, self.p & C != 0),
            0xD0 => self.branch(bus, self.p & Z == 0),
            0xF0 => self.branch(bus, self.p & Z != 0),
            // BRA: four cycles in the table, taken always (SS-29).
            0x80 => {
                let off = self.fetch(bus) as i8;
                self.pc = self.pc.wrapping_add(off as u16);
            }

            // ---- block transfers ----
            0x73 => self.block(bus, Step::Inc, Step::Inc),   // TII
            0xC3 => self.block(bus, Step::Dec, Step::Dec),   // TDD
            0xD3 => self.block(bus, Step::Inc, Step::Fixed), // TIN
            0xE3 => self.block(bus, Step::Inc, Step::Alt),   // TIA
            0xF3 => self.block(bus, Step::Alt, Step::Inc),   // TAI

            // NOP, and the blank cells of the instruction map.
            0xEA | 0x0B | 0x1B | 0x2B | 0x33 | 0x3B | 0x4B | 0x5B | 0x5C | 0x63 | 0x6B | 0x7B | 0x8B | 0x9B | 0xAB | 0xBB | 0xCB | 0xDB
            | 0xDC | 0xE2 | 0xEB | 0xFB | 0xFC => {}
        }
    }
}

fn step(a: u16, s: Step, alt: &mut bool) -> u16 {
    match s {
        Step::Inc => a.wrapping_add(1),
        Step::Dec => a.wrapping_sub(1),
        Step::Fixed => a,
        Step::Alt => {
            *alt = !*alt;
            if *alt { a.wrapping_add(1) } else { a.wrapping_sub(1) }
        }
    }
}

/// The mode of the ALU / LDA / STA / CMP / SBC group, by the low five bits of the opcode.
fn alu_mode(op: u8) -> Mode {
    match op & 0x1F {
        0x09 => Mode::Imm,
        0x05 => Mode::Zp,
        0x15 => Mode::Zpx,
        0x12 => Mode::Ind,
        0x01 => Mode::Indx,
        0x11 => Mode::Indy,
        0x0D => Mode::Abs,
        0x1D => Mode::Absx,
        0x19 => Mode::Absy,
        _ => unreachable!("alu_mode({op:02X})"),
    }
}

fn rmw_mode(op: u8) -> Mode {
    match op & 0x1F {
        0x06 => Mode::Zp,
        0x16 => Mode::Zpx,
        0x0E => Mode::Abs,
        0x1E => Mode::Absx,
        _ => unreachable!("rmw_mode({op:02X})"),
    }
}

fn cpxy_mode(op: u8) -> Mode {
    match op & 0x0F {
        0x00 => Mode::Imm,
        0x04 => Mode::Zp,
        _ => Mode::Abs,
    }
}
