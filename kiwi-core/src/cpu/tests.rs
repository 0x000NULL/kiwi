//! CPU unit tests on a flat 2 MB bus. The 65C02 opcodes are checked exhaustively against the
//! SingleStepTests (kiwi-test/tests/singlestep.rs); the Hudson additions have their own
//! hand-derived tests in kiwi-test/tests/hudson.rs. These cover the plumbing.

use super::*;

pub(crate) struct FlatBus {
    pub mem: Vec<u8>,
    pub ticks: u64,
    pub irq: u8,
    pub fast: bool,
}

impl FlatBus {
    pub fn new() -> Self {
        FlatBus { mem: vec![0; 0x200000], ticks: 0, irq: 0, fast: false }
    }
}

impl CpuBus for FlatBus {
    fn read(&mut self, addr: u32) -> u8 {
        self.mem[addr as usize]
    }
    fn write(&mut self, addr: u32, v: u8) {
        self.mem[addr as usize] = v;
    }
    fn peek(&self, addr: u32) -> u8 {
        self.mem[addr as usize]
    }
    fn tick(&mut self, cycles: u32) {
        self.ticks += cycles as u64;
    }
    fn irq(&self) -> u8 {
        self.irq
    }
    fn set_fast(&mut self, fast: bool) {
        self.fast = fast;
    }
}

/// A machine with the PC Engine's usual map: MPR0 = $FF (I/O), MPR1 = $F8 (RAM), MPR7 = $00
/// (the program at $E000, bank 0). Returns after the reset sequence.
fn boot(prog: &[u8]) -> (Cpu, FlatBus) {
    let mut bus = FlatBus::new();
    bus.mem[..prog.len()].copy_from_slice(prog);
    bus.mem[0x1FFE] = 0x00;
    bus.mem[0x1FFF] = 0xE0;
    let mut cpu = Cpu::new();
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xE000);
    cpu.mpr[0] = 0xFF;
    cpu.mpr[1] = 0xF8;
    cpu.s = 0xFF;
    bus.ticks = 0;
    (cpu, bus)
}

/// Physical address of logical `$2000 + off` with MPR1 = $F8.
fn ram(off: u32) -> usize {
    (0x1F0000 + off) as usize
}

#[test]
fn reset_reads_the_vector_through_mpr7_at_low_speed() {
    let (cpu, bus) = boot(&[0xEA]);
    assert_eq!(cpu.mpr[7], 0);
    assert!(!cpu.fast && !bus.fast);
    assert_ne!(cpu.p & I, 0);
}

#[test]
fn zero_page_and_stack_are_at_2000_and_2100() {
    // LDA #$5A; STA $10; PHA
    let (mut cpu, mut bus) = boot(&[0xA9, 0x5A, 0x85, 0x10, 0x48]);
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!(bus.mem[ram(0x10)], 0x5A);
    assert_eq!(bus.mem[ram(0x1FF)], 0x5A);
    assert_eq!(cpu.s, 0xFE);
    assert_eq!(bus.ticks, 2 + 4 + 3);
}

#[test]
fn set_makes_the_next_alu_instruction_work_on_zp_x() {
    // LDX #$20; LDA #$0F; SET; ORA #$F0; ORA #$01 (T already cleared: back on A)
    let (mut cpu, mut bus) = boot(&[0xA2, 0x20, 0xA9, 0x0F, 0xF4, 0x09, 0xF0, 0x09, 0x01]);
    bus.mem[ram(0x20)] = 0x03;
    for _ in 0..4 {
        cpu.step(&mut bus);
    }
    assert_eq!(bus.mem[ram(0x20)], 0xF3);
    assert_eq!(cpu.a, 0x0F, "A untouched by the memory operation");
    assert_eq!(cpu.p & N, N);
    assert_eq!(cpu.p & T, 0);
    assert_eq!(bus.ticks, 2 + 2 + 2 + (2 + 3));
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 0x0F);
}

#[test]
fn tam_tma_and_the_mapping() {
    // LDA #$03; TAM #$40 (MPR6); CLA; TMA #$40; LDA $C001
    let (mut cpu, mut bus) = boot(&[0xA9, 0x03, 0x53, 0x40, 0x62, 0x43, 0x40, 0xAD, 0x01, 0xC0]);
    bus.mem[3 * 0x2000 + 1] = 0x77;
    for _ in 0..4 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.mpr[6], 3);
    assert_eq!(cpu.a, 3);
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 0x77);
    assert_eq!(bus.ticks, 2 + 5 + 2 + 4 + 5);
}

#[test]
fn st0_st1_st2_write_the_vdc_ports_without_the_mmu() {
    let (mut cpu, mut bus) = boot(&[0x03, 0x05, 0x13, 0x34, 0x23, 0x12]);
    cpu.mpr[0] = 0x00; // even with MPR0 elsewhere
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!(bus.mem[0x1FE000..0x1FE004], [0x05, 0, 0x34, 0x12]);
    assert_eq!(bus.ticks, 3 * 5, "4 cycles each plus the VDC access cycle");
}

#[test]
fn tii_moves_bytes_and_keeps_registers() {
    // LDA #$AA; LDX #$BB; LDY #$CC; TII $E100,$2000,$0004
    let (mut cpu, mut bus) = boot(&[0xA9, 0xAA, 0xA2, 0xBB, 0xA0, 0xCC, 0x73, 0x00, 0xE1, 0x00, 0x20, 0x04, 0x00]);
    bus.mem[0x100..0x104].copy_from_slice(&[1, 2, 3, 4]);
    for _ in 0..4 {
        cpu.step(&mut bus);
    }
    assert_eq!(bus.mem[ram(0)..ram(4)], [1, 2, 3, 4]);
    assert_eq!((cpu.a, cpu.x, cpu.y, cpu.s), (0xAA, 0xBB, 0xCC, 0xFF));
    assert_eq!(bus.ticks, 6 + 17 + 6 * 4);
}

#[test]
fn tia_alternates_the_destination_and_tai_the_source() {
    // TIA $E100,$2010,$0004 ; TAI $E100,$2020,$0004
    let (mut cpu, mut bus) = boot(&[0xE3, 0x00, 0xE1, 0x10, 0x20, 0x04, 0x00, 0xF3, 0x00, 0xE1, 0x20, 0x20, 0x04, 0x00]);
    bus.mem[0x100..0x104].copy_from_slice(&[1, 2, 3, 4]);
    cpu.step(&mut bus);
    // dst: $2010, $2011, $2010, $2011
    assert_eq!(bus.mem[ram(0x10)..ram(0x12)], [3, 4]);
    cpu.step(&mut bus);
    // src: $E100, $E101, $E100, $E101
    assert_eq!(bus.mem[ram(0x20)..ram(0x24)], [1, 2, 1, 2]);
}

#[test]
fn bsr_and_rts() {
    // BSR +2; NOP; NOP; (sub:) RTS
    let (mut cpu, mut bus) = boot(&[0x44, 0x02, 0xEA, 0xEA, 0x60]);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xE004);
    assert_eq!((bus.mem[ram(0x1FF)], bus.mem[ram(0x1FE)]), (0xE0, 0x01), "the address of BSR's last byte");
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xE002);
    assert_eq!(bus.ticks, 8 + 7);
}

#[test]
fn brk_uses_the_irq2_vector_and_pushes_b() {
    let (mut cpu, mut bus) = boot(&[0x00, 0xFF, 0xEA]);
    bus.mem[0x1FF6] = 0x34;
    bus.mem[0x1FF7] = 0xF2;
    cpu.p |= D;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xF234);
    assert_eq!((bus.mem[ram(0x1FF)], bus.mem[ram(0x1FE)]), (0xE0, 0x02), "BRK + 2");
    assert_ne!(bus.mem[ram(0x1FD)] & B, 0);
    assert_eq!(cpu.p & (I | D), I);
    assert_eq!(bus.ticks, 8);
}

#[test]
fn interrupt_priority_and_masking() {
    let (mut cpu, mut bus) = boot(&[0x58, 0xEA, 0xEA]);
    for (v, hi) in [(0x1FF6usize, 0xF6u8), (0x1FF8, 0xF8), (0x1FFA, 0xFA)] {
        bus.mem[v] = 0;
        bus.mem[v + 1] = hi;
    }
    bus.irq = IRQ2 | IRQ1 | TIQ;
    cpu.step(&mut bus); // SEI still set at reset: CLI runs
    assert_eq!(cpu.pc, 0xE001);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xFA00, "timer first");
    assert_eq!(bus.mem[ram(0x1FD)] & B, 0);
    cpu.p &= !I;
    bus.irq = IRQ2 | IRQ1;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xF800, "then IRQ1");
    cpu.p &= !I;
    bus.irq = IRQ2;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xF600);
}

#[test]
fn interrupt_between_set_and_alu_keeps_the_memory_operation() {
    // SET; (IRQ1: RTI) ; ORA #$80 on zp X
    let (mut cpu, mut bus) = boot(&[0xF4, 0x09, 0x80]);
    bus.mem[0x1FF8] = 0x00;
    bus.mem[0x1FF9] = 0xF0;
    bus.mem[0x1000] = 0x40; // RTI at $F000
    cpu.p &= !I;
    cpu.step(&mut bus); // SET
    bus.irq = IRQ1;
    cpu.step(&mut bus); // interrupt: P pushed with T
    assert_ne!(bus.mem[ram(0x1FD)] & T, 0);
    bus.irq = 0;
    cpu.step(&mut bus); // RTI restores T
    cpu.step(&mut bus); // ORA on ($2000 + X)
    assert_eq!(bus.mem[ram(0)], 0x80);
    assert_eq!(cpu.a, 0);
}

#[test]
fn csh_csl_and_branch_cycles() {
    // CSH; BNE +0 (Z clear: taken); BEQ +0 (not taken); CSL
    let (mut cpu, mut bus) = boot(&[0xD4, 0xD0, 0x00, 0xF0, 0x00, 0x54]);
    cpu.p &= !Z;
    cpu.step(&mut bus);
    assert!(cpu.fast && bus.fast);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert!(!cpu.fast && !bus.fast);
    assert_eq!(bus.ticks, 3 + 4 + 2 + 3);
}

#[test]
fn decimal_adc_and_sbc() {
    // SED; CLC; LDA #$19; ADC #$28 (= $47); SEC; SBC #$48 (= $99, borrow)
    let (mut cpu, mut bus) = boot(&[0xF8, 0x18, 0xA9, 0x19, 0x69, 0x28, 0x38, 0xE9, 0x48]);
    for _ in 0..4 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.a, 0x47);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 0x99);
    assert_eq!(cpu.p & C, 0);
    assert_eq!(bus.ticks, 2 + 2 + 2 + 3 + 2 + 3);
}
