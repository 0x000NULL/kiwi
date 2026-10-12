//! The HuC6280's own instructions and behaviours, each checked against values derived by hand
//! from Hudson's manuals (SS = HuC6280 Software Manual, HB = Hardware Manual; page numbers as
//! printed). The opcodes shared with the 65C02 are covered by singlestep.rs.

use kiwi_core::cpu::{B, C, Cpu, CpuBus, D, I, IRQ1, IRQ2, N, T, TIQ, V, Z};

/// A 2 MB flat physical space with the PC Engine's usual mapping set up by `machine`.
struct Bus {
    mem: Vec<u8>,
    ticks: u64,
    irq: u8,
    fast: bool,
    writes: u64,
}

impl CpuBus for Bus {
    fn read(&mut self, addr: u32) -> u8 {
        self.mem[addr as usize]
    }
    fn write(&mut self, addr: u32, v: u8) {
        self.writes += 1;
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

/// Physical work RAM (bank $F8) offset `off`, which is logical $2000 + off with MPR1 = $F8.
const RAM: usize = 0x1F0000;

/// `prog` at logical $E000 (bank 0), MPR0 = $FF, MPR1 = $F8, S = $FF, I set, after the reset.
fn machine(prog: &[u8]) -> (Cpu, Bus) {
    let mut bus = Bus { mem: vec![0; 0x200000], ticks: 0, irq: 0, fast: false, writes: 0 };
    bus.mem[..prog.len()].copy_from_slice(prog);
    bus.mem[0x1FFE] = 0x00;
    bus.mem[0x1FFF] = 0xE0;
    let mut cpu = Cpu::new();
    cpu.step(&mut bus);
    cpu.mpr[0] = 0xFF;
    cpu.mpr[1] = 0xF8;
    cpu.s = 0xFF;
    bus.ticks = 0;
    bus.writes = 0;
    (cpu, bus)
}

/// Runs one instruction and returns its cycles.
fn step(cpu: &mut Cpu, bus: &mut Bus) -> u64 {
    let t = bus.ticks;
    cpu.step(bus);
    bus.ticks - t
}

#[test]
fn sxy_sax_say_swap_without_flags() {
    // SS-87 SXY, SS-72 SAX, SS-73 SAY: X<->Y, A<->X, A<->Y; flags unchanged; 3 cycles each.
    let (mut cpu, mut bus) = machine(&[0x02, 0x22, 0x42]);
    (cpu.a, cpu.x, cpu.y) = (0x11, 0x00, 0x80);
    let p = cpu.p;
    assert_eq!(step(&mut cpu, &mut bus), 3);
    assert_eq!((cpu.a, cpu.x, cpu.y), (0x11, 0x80, 0x00));
    assert_eq!(step(&mut cpu, &mut bus), 3);
    assert_eq!((cpu.a, cpu.x, cpu.y), (0x80, 0x11, 0x00));
    assert_eq!(step(&mut cpu, &mut bus), 3);
    assert_eq!((cpu.a, cpu.x, cpu.y), (0x00, 0x11, 0x80));
    assert_eq!(cpu.p, p, "no flag changes");
}

#[test]
fn cla_clx_cly_clear_without_flags() {
    // SS-34, SS-39, SS-40: A/X/Y <- 00h; flags unchanged (Z is not set); 2 cycles.
    let (mut cpu, mut bus) = machine(&[0x62, 0x82, 0xC2]);
    (cpu.a, cpu.x, cpu.y) = (0x80, 0x01, 0xFF);
    cpu.p = N | I;
    for _ in 0..3 {
        assert_eq!(step(&mut cpu, &mut bus), 2);
    }
    assert_eq!((cpu.a, cpu.x, cpu.y), (0, 0, 0));
    assert_eq!(cpu.p, N | I);
}

#[test]
fn tam_tma_map_logical_pages() {
    // HB-7/HB-8: TAMi's second byte has one bit per MPR; every MPR selected takes A (5 cycles,
    // SS-90); TMAi reads one (4 cycles, SS-101). With MPR3 = $12, logical $6000 + n is physical
    // $12 * $2000 + n = $024000 + n.
    let (mut cpu, mut bus) = machine(&[0xA9, 0x12, 0x53, 0x48, 0x62, 0x43, 0x40, 0xAD, 0x05, 0x60]);
    bus.mem[0x24005] = 0x5A;
    step(&mut cpu, &mut bus);
    assert_eq!(step(&mut cpu, &mut bus), 5);
    assert_eq!((cpu.mpr[3], cpu.mpr[6]), (0x12, 0x12));
    step(&mut cpu, &mut bus);
    assert_eq!(step(&mut cpu, &mut bus), 4);
    assert_eq!(cpu.a, 0x12);
    step(&mut cpu, &mut bus);
    assert_eq!(cpu.a, 0x5A);
}

#[test]
fn st0_st1_st2_reach_the_vdc_through_the_real_bus() {
    // SS-80 to SS-82, HB-8: ST0/ST1/ST2 write their operand to the HuC6270 with (A1, A0) = 00, 10,
    // 11, at physical $1FE000 whatever the MPRs hold; 4 cycles, plus the VDC access cycle
    // (pcetech.txt 3.; Covell's CPU timing test: 5 on hardware). Select MAWR (R00) = $0040, then
    // VWR (R02) <- $BEEF: VRAM word $0040 = $BEEF.
    let prog = [0x03, 0x00, 0x13, 0x40, 0x23, 0x00, 0x03, 0x02, 0x13, 0xEF, 0x23, 0xBE];
    let mut rom = vec![0u8; 0x2000];
    rom[..prog.len()].copy_from_slice(&prog);
    rom[0x1FFF] = 0xE0;
    let mut pce = kiwi_core::Pce::from_rom(&rom).unwrap();
    pce.cpu.step(&mut pce.bus); // reset
    pce.cpu.mpr[0] = 0x00; // the MMU plays no part
    let before = pce.cpu.cycles;
    for _ in 0..6 {
        pce.cpu.step(&mut pce.bus);
    }
    assert_eq!(pce.cpu.cycles - before, 6 * 5);
    assert_eq!(pce.bus.vdc.vram[0x40], 0xBEEF);
    assert_eq!(pce.bus.vdc.mawr, 0x41, "MAWR advanced by the CR increment (1)");
}

#[test]
fn csl_csh_switch_the_clock() {
    // HB-18: low speed after reset. CSH: 7.16 MHz = master / 3; CSL: 1.79 MHz = master / 12
    // (the system's clocks; HB-1 gives the chip's range). 3 cycles each (HB-25). On the real bus, 10 NOPs
    // (2 cycles) are 20 cycles: 60 master clocks fast, 240 slow.
    let mut rom = vec![0xEAu8; 0x2000];
    rom[0] = 0xD4; // CSH
    rom[11] = 0x54; // CSL
    rom[0x1FFE] = 0x00;
    rom[0x1FFF] = 0xE0;
    let mut pce = kiwi_core::Pce::from_rom(&rom).unwrap();
    pce.cpu.step(&mut pce.bus);
    assert!(!pce.cpu.fast);
    pce.cpu.step(&mut pce.bus);
    assert!(pce.cpu.fast && pce.bus.fast);
    let m = pce.bus.master;
    for _ in 0..10 {
        pce.cpu.step(&mut pce.bus);
    }
    assert_eq!(pce.bus.master - m, 60);
    pce.cpu.step(&mut pce.bus); // CSL (its 3 cycles at the new speed)
    let m = pce.bus.master;
    for _ in 0..10 {
        pce.cpu.step(&mut pce.bus);
    }
    assert_eq!(pce.bus.master - m, 240);
}

#[test]
fn bsr_pushes_its_last_byte() {
    // SS-31: BSR pushes PCH then PCL of its own last byte, branches to PC + 2 + rr; 8 cycles.
    // RTS (SS-71) pulls it and adds 1: back to the byte after BSR. BSR at $E000 with rr = $10:
    // pushes $E001, goes to $E012.
    let mut prog = vec![0x44, 0x10];
    prog.resize(0x12, 0xEA);
    prog.push(0x60);
    let (mut cpu, mut bus) = machine(&prog);
    assert_eq!(step(&mut cpu, &mut bus), 8);
    assert_eq!(cpu.pc, 0xE012);
    assert_eq!((bus.mem[RAM + 0x1FF], bus.mem[RAM + 0x1FE]), (0xE0, 0x01));
    assert_eq!(step(&mut cpu, &mut bus), 7);
    assert_eq!(cpu.pc, 0xE002);
}

#[test]
fn tst_all_four_modes() {
    // SS-104: TST #nn with ZP (83h, 7 cycles), ZP,X (A3h, 7), ABS (93h, 8), ABS,X (B3h, 8).
    // N <- M7, V <- M6, Z <- (nn AND M) == 0. The result is not stored.
    let prog = [
        0x83, 0x0F, 0x10, // TST #$0F, $10      M = $C0: N V Z
        0xA3, 0x40, 0x10, // TST #$40, $10,X    X = 1, M = $41: Z clear, N clear, V set
        0x93, 0x01, 0x00, 0x30, // TST #$01, $3000   M = $81: N, Z clear
        0xB3, 0x80, 0x00, 0x30, // TST #$80, $3000,X M = $00: Z
    ];
    let (mut cpu, mut bus) = machine(&prog);
    bus.mem[RAM + 0x10] = 0xC0;
    bus.mem[RAM + 0x11] = 0x41;
    bus.mem[RAM + 0x1000] = 0x81;
    bus.mem[RAM + 0x1001] = 0x00;
    cpu.x = 1;
    cpu.p = C;
    assert_eq!(step(&mut cpu, &mut bus), 7);
    assert_eq!(cpu.p, N | V | Z | C);
    assert_eq!(step(&mut cpu, &mut bus), 7);
    assert_eq!(cpu.p, V | C);
    assert_eq!(step(&mut cpu, &mut bus), 8);
    assert_eq!(cpu.p, N | C);
    assert_eq!(step(&mut cpu, &mut bus), 8);
    assert_eq!(cpu.p, Z | C);
    assert_eq!(bus.writes, 0, "TST stores nothing");
}

#[test]
fn set_turns_the_next_alu_instruction_onto_zp_x() {
    // HB-5, SS-17, SS-18, SS-47, SS-58: after SET, ADC/AND/EOR/ORA operate on M(X), the zero-page
    // byte at X, instead of A; 3 more cycles. T is cleared by the next fetch, so the instruction
    // after that is back on A. SET: 2 cycles (SS-78).
    let prog = [
        0xF4, 0x69, 0x05, // SET; ADC #$05   M(X) = $FD + 5 + C(1) = $03, C set
        0xF4, 0x25, 0x20, // SET; AND $20    M(X) = $03 AND $06 = $02
        0xF4, 0x4D, 0x00, 0x30, // SET; EOR $3000 M(X) = $02 EOR $FF = $FD, N
        0xF4, 0x01, 0x21, // SET; ORA ($21,X) -> X = $10, pointer at $31: $3001: $02 -> $FF
        0x09, 0x01, // ORA #$01 on A again
        0xF4, 0xA9, 0x77, // SET; LDA #$77: not an ALU op, a plain load
    ];
    let (mut cpu, mut bus) = machine(&prog);
    cpu.x = 0x10;
    cpu.a = 0x40;
    cpu.p = C;
    bus.mem[RAM + 0x10] = 0xFD;
    bus.mem[RAM + 0x20] = 0x06;
    bus.mem[RAM + 0x1000] = 0xFF;
    bus.mem[RAM + 0x31] = 0x01;
    bus.mem[RAM + 0x32] = 0x30;
    bus.mem[RAM + 0x1001] = 0x02;
    assert_eq!(step(&mut cpu, &mut bus), 2);
    assert_ne!(cpu.p & T, 0);
    assert_eq!(step(&mut cpu, &mut bus), 2 + 3);
    assert_eq!((bus.mem[RAM + 0x10], cpu.a, cpu.p & (C | Z | N)), (0x03, 0x40, C));
    step(&mut cpu, &mut bus);
    assert_eq!(step(&mut cpu, &mut bus), 4 + 3);
    assert_eq!(bus.mem[RAM + 0x10], 0x02);
    step(&mut cpu, &mut bus);
    assert_eq!(step(&mut cpu, &mut bus), 5 + 3);
    assert_eq!((bus.mem[RAM + 0x10], cpu.p & N), (0xFD, N));
    step(&mut cpu, &mut bus);
    assert_eq!(step(&mut cpu, &mut bus), 7 + 3);
    assert_eq!(bus.mem[RAM + 0x10], 0xFF);
    assert_eq!(cpu.a, 0x40, "A untouched by every memory operation");
    assert_eq!(step(&mut cpu, &mut bus), 2);
    assert_eq!(cpu.a, 0x41);
    step(&mut cpu, &mut bus);
    step(&mut cpu, &mut bus);
    assert_eq!((cpu.a, bus.mem[RAM + 0x10]), (0x77, 0xFF));
    assert_eq!(cpu.p & T, 0);
}

/// Block transfer: the instruction bytes for `op` src, dst, len.
fn block(op: u8, src: u16, dst: u16, len: u16) -> Vec<u8> {
    let [s0, s1] = src.to_le_bytes();
    let [d0, d1] = dst.to_le_bytes();
    let [l0, l1] = len.to_le_bytes();
    vec![op, s0, s1, d0, d1, l0, l1]
}

#[test]
fn block_transfers_follow_hudsons_address_table() {
    // HB-6 Table 2-1-1: TII src+ dst+; TDD src- dst-; TIN src+ dst fixed; TIA src+ dst alternating
    // (+ first); TAI src alternating, dst+. 17 + 6n cycles (SS-88 to SS-99). Source: $3000.. =
    // 1, 2, 3, 4.
    let cases: [(u8, u16, u16, [u8; 4], u16); 5] = [
        (0x73, 0x3000, 0x3100, [1, 2, 3, 4], 0x3100),
        (0xC3, 0x3003, 0x3103, [1, 2, 3, 4], 0x3100),
        (0xD3, 0x3000, 0x3100, [4, 0, 0, 0], 0x3100),
        (0xE3, 0x3000, 0x3100, [3, 4, 0, 0], 0x3100),
        (0xF3, 0x3000, 0x3100, [1, 2, 1, 2], 0x3100),
    ];
    for (op, src, dst, want, at) in cases {
        let (mut cpu, mut bus) = machine(&block(op, src, dst, 4));
        bus.mem[RAM + 0x1000..RAM + 0x1004].copy_from_slice(&[1, 2, 3, 4]);
        assert_eq!(step(&mut cpu, &mut bus), 17 + 6 * 4, "{op:02x}");
        let o = RAM + (at as usize - 0x2000);
        assert_eq!(bus.mem[o..o + 4], want, "{op:02x}");
    }
}

#[test]
fn block_transfer_saves_registers_on_the_stack() {
    // HB-6, SS-88: "uses three levels of stack": Y, A, X pushed in that order and pulled back; A, X
    // and Y come out unchanged, S too.
    let (mut cpu, mut bus) = machine(&block(0x73, 0x3000, 0x3100, 1));
    (cpu.a, cpu.x, cpu.y) = (0xAA, 0xBB, 0xCC);
    step(&mut cpu, &mut bus);
    assert_eq!((cpu.a, cpu.x, cpu.y, cpu.s), (0xAA, 0xBB, 0xCC, 0xFF));
    assert_eq!(bus.mem[RAM + 0x1FD..RAM + 0x200], [0xBB, 0xAA, 0xCC], "X at $21FD, A at $21FE, Y at $21FF");
}

#[test]
fn block_length_zero_moves_64k() {
    // HB-6: "If length = 0000h, 65536 bytes of data are transferred." TIN from $4000 to a fixed
    // byte: 65,536 byte writes after the three pushes (Y, A, X), 17 + 6 * 65,536 cycles, plus one
    // for each of the 2,048 source bytes read from the VDC and VCE on the way round ($0000-$07FF
    // with MPR0 = $FF; pcetech.txt 3., note 3).
    let (mut cpu, mut bus) = machine(&block(0xD3, 0x4000, 0x3000, 0));
    let w = bus.writes;
    assert_eq!(step(&mut cpu, &mut bus), 17 + 6 * 65536 + 2048);
    assert_eq!(bus.writes - w, 3 + 65536, "three pushes, then the bytes");
}

#[test]
fn brk_vectors_through_fff6_with_b_set() {
    // HB-17, SS-30: BRK pushes BRK + 2 (PCH, PCL), then P with B = 1; sets I, clears D; reads the
    // vector at $FFF6/$FFF7 (IRQ2's); 8 cycles.
    let (mut cpu, mut bus) = machine(&[0x00]);
    bus.mem[0x1FF6] = 0x40;
    bus.mem[0x1FF7] = 0xE1;
    cpu.p = D | C;
    assert_eq!(step(&mut cpu, &mut bus), 8);
    assert_eq!(cpu.pc, 0xE140);
    assert_eq!(bus.mem[RAM + 0x1FF..RAM + 0x200], [0xE0]);
    assert_eq!(bus.mem[RAM + 0x1FE], 0x02);
    assert_eq!(bus.mem[RAM + 0x1FD], D | C | B);
    assert_eq!(cpu.p & (I | D), I);
}

#[test]
fn interrupts_by_priority_with_b_clear() {
    // HB-12/HB-13: priority TIMER > IRQ1 > IRQ2; vectors $FFFA, $FFF8, $FFF6. The pushed P has B =
    // 0; I is set and D cleared (HB-13, HB-14).
    let (mut cpu, mut bus) = machine(&[0xEA; 16]);
    for (v, target) in [(0x1FF6usize, 0xE600u16), (0x1FF8, 0xE800), (0x1FFA, 0xEA00)] {
        bus.mem[v..v + 2].copy_from_slice(&target.to_le_bytes());
    }
    for (lines, want) in [(IRQ2 | IRQ1 | TIQ, 0xEA00), (IRQ2 | IRQ1, 0xE800), (IRQ2, 0xE600)] {
        cpu.pc = 0xE000;
        cpu.s = 0xFF;
        cpu.p = D;
        bus.irq = lines;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, want);
        assert_eq!(bus.mem[RAM + 0x1FD] & B, 0);
        assert_eq!(cpu.p & (I | D), I);
    }
    // Masked by I.
    cpu.pc = 0xE000;
    cpu.p = I;
    bus.irq = TIQ;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0xE001);
}

#[test]
fn php_pushes_b_set_and_t_clear() {
    // HB-4: B "is set to 1 if read with the PHP"; HB-5: T reads 0 through PHP (it is cleared by
    // PHP's own fetch). SET; PHP: the pushed byte has T = 0, B = 1. 3 cycles (SS-60).
    let (mut cpu, mut bus) = machine(&[0xF4, 0x08]);
    cpu.p = N | C;
    step(&mut cpu, &mut bus);
    assert_eq!(step(&mut cpu, &mut bus), 3);
    assert_eq!(bus.mem[RAM + 0x1FF], N | C | B);
}

#[test]
fn bit_tsb_trb_take_n_and_v_from_memory() {
    // HB-5: "When a BIT, TRB, TSB or TST instruction is executed, the data in bit 6 (7) of memory is
    // set in the Overflow (Negative) flag", for every mode, BIT #nn (89h) too. SS-25: BIT #nn 2
    // cycles. TSB zp (SS-105): M <- A OR M, 6 cycles; TRB abs (SS-104): M <- NOT A AND M, 7 cycles.
    let (mut cpu, mut bus) = machine(&[0x89, 0xC0, 0x04, 0x10, 0x1C, 0x00, 0x30]);
    cpu.a = 0x01;
    assert_eq!(step(&mut cpu, &mut bus), 2);
    assert_eq!(cpu.p & (N | V | Z), N | V | Z);
    bus.mem[RAM + 0x10] = 0x40;
    assert_eq!(step(&mut cpu, &mut bus), 6);
    assert_eq!((bus.mem[RAM + 0x10], cpu.p & (N | V | Z)), (0x41, V | Z));
    bus.mem[RAM + 0x1000] = 0x81;
    assert_eq!(step(&mut cpu, &mut bus), 7);
    assert_eq!((bus.mem[RAM + 0x1000], cpu.p & (N | V | Z)), (0x80, N));
}

#[test]
fn decimal_mode_adds_a_cycle_and_leaves_v() {
    // SS-17 / SS-74: with D = 1, ADC and SBC work in decimal, take one more cycle, and leave V
    // unaffected. $58 + $46 + 1 = $105: A = $05, C = 1. $10 - $01 = $09.
    let (mut cpu, mut bus) = machine(&[0x69, 0x46, 0xE9, 0x01]);
    cpu.a = 0x58;
    cpu.p = D | C | V;
    assert_eq!(step(&mut cpu, &mut bus), 3);
    assert_eq!((cpu.a, cpu.p & (C | V)), (0x05, C | V));
    cpu.a = 0x10;
    cpu.p = D | C;
    assert_eq!(step(&mut cpu, &mut bus), 3);
    assert_eq!((cpu.a, cpu.p & (C | V)), (0x09, C));
}

#[test]
fn zero_page_and_stack_are_logical_2000_and_2100() {
    // SS-11: the zero page's high byte "always contains the logical address 20h"; HB-3: the stack
    // is at $2100-$21FF. With MPR1 = $F8 both are in work RAM.
    let (mut cpu, mut bus) = machine(&[0xA9, 0x99, 0x85, 0x42, 0x48]);
    for _ in 0..3 {
        step(&mut cpu, &mut bus);
    }
    assert_eq!(bus.mem[RAM + 0x42], 0x99);
    assert_eq!(bus.mem[RAM + 0x1FF], 0x99);
}

/// The cycle count of every opcode, transcribed a second time from the Software Manual's
/// instruction pages by instruction class (the CPU's table is the instruction map, HB-25).
fn manual_cycles(op: u8) -> u64 {
    let lo = op & 0x1F;
    let hi = op >> 5;
    match op {
        // SS-30, SS-31, SS-51, SS-52, SS-70, SS-71
        0x00 | 0x44 => 8,
        0x20 | 0x60 | 0x40 | 0x6C | 0x7C => 7,
        0x4C => 4,
        // SS-29: BRA
        0x80 => 4,
        // branches not taken (SS-22 and on): 2
        0x10 | 0x30 | 0x50 | 0x70 | 0x90 | 0xB0 | 0xD0 | 0xF0 => 2,
        // BBRi/BBSi not taken (SS-20, SS-21): 6; RMBi/SMBi (SS-66, SS-79): 7
        _ if lo == 0x0F || lo == 0x1F => 6,
        _ if lo == 0x07 || lo == 0x17 => 7,
        // Hudson: SXY SAX SAY 3; ST0-2 4; TMA 4; TAM 5; CSL CSH 3; CLA CLX CLY SET 2; TST 7/8
        0x02 | 0x22 | 0x42 | 0x54 | 0xD4 => 3,
        0x03 | 0x13 | 0x23 | 0x43 => 4,
        0x53 => 5,
        0x62 | 0x82 | 0xC2 | 0xF4 => 2,
        0x83 | 0xA3 => 7,
        0x93 | 0xB3 => 8,
        // block transfers with length 1: 17 + 6
        0x73 | 0xC3 | 0xD3 | 0xE3 | 0xF3 => 23,
        // stack: pushes 3, pulls 4 (SS-59 to SS-65)
        0x08 | 0x48 | 0x5A | 0xDA => 3,
        0x28 | 0x68 | 0x7A | 0xFA => 4,
        // TSB/TRB zp 6, abs 7 (SS-104, SS-105)
        0x04 | 0x14 => 6,
        0x0C | 0x1C => 7,
        // BIT: #nn 2, zp 4, zp,x 4, abs 5, abs,x 5 (SS-25)
        0x89 => 2,
        0x24 | 0x34 => 4,
        0x2C | 0x3C => 5,
        // STZ zp 4, zp,x 4, abs 5, abs,x 5 (SS-86)
        0x64 | 0x74 => 4,
        0x9C | 0x9E => 5,
        // the ALU group (SS-17 ADC and its siblings): #nn 2, zp 4, zp,x 4, (zp) 7, (zp,x) 7,
        // (zp),y 7, abs 5, abs,x 5, abs,y 5. STA has no #nn (89h is BIT).
        _ if matches!(lo, 0x01 | 0x11 | 0x12) => 7,
        _ if lo == 0x09 => 2,
        _ if matches!(lo, 0x05 | 0x15) => 4,
        _ if matches!(lo, 0x0D | 0x1D | 0x19) => 5,
        // shifts and INC/DEC: zp 6, zp,x 6, abs 7, abs,x 7, A 2 (SS-19 and the others)
        _ if matches!(lo, 0x06 | 0x16) && hi < 4 => 6,
        _ if matches!(lo, 0x0E | 0x1E) && hi < 4 => 7,
        0xC6 | 0xD6 | 0xE6 | 0xF6 => 6,
        0xCE | 0xDE | 0xEE | 0xFE => 7,
        0x0A | 0x2A | 0x4A | 0x6A | 0x1A | 0x3A => 2,
        // LDX/LDY/STX/STY/CPX/CPY: #nn 2, zp 4, zp,x|y 4, abs 5, abs,x|y 5 (SS-42, SS-43, SS-54,
        // SS-55, SS-84, SS-85)
        0xA0 | 0xA2 | 0xC0 | 0xE0 => 2,
        0x84 | 0x86 | 0x94 | 0x96 | 0xA4 | 0xA6 | 0xB4 | 0xB6 | 0xC4 | 0xE4 => 4,
        0x8C | 0x8E | 0xAC | 0xAE | 0xBC | 0xBE | 0xCC | 0xEC => 5,
        // every other implied instruction: 2 (flags, transfers, INX/DEX..., NOP)
        _ => 2,
    }
}

#[test]
fn every_opcode_takes_the_manuals_cycles() {
    for op in 0..=255u8 {
        // operands: zero page $10 (pointer to $3000), abs $3000, length 1 for block transfers
        let mut prog = vec![op];
        prog.extend(if matches!(op, 0x73 | 0xC3 | 0xD3 | 0xE3 | 0xF3) {
            vec![0x00, 0x30, 0x00, 0x31, 0x01, 0x00]
        } else if matches!(op, 0x93 | 0xB3) {
            vec![0x01, 0x00, 0x30]
        } else {
            vec![0x10, 0x00, 0x30]
        });
        let (mut cpu, mut bus) = machine(&prog);
        // absolute operands ($0010) in RAM, not the I/O page's VDC (which adds a cycle per access)
        cpu.mpr[0] = 0xF8;
        bus.mem[RAM + 0x10] = 0x00;
        bus.mem[RAM + 0x11] = 0x30;
        // Flags so that no conditional branch is taken: N V Z C set means BPL BVC BNE BCC fall
        // through; BMI BVS BEQ BCS are checked with them clear below.
        let taken_if_set = matches!(op, 0x30 | 0x70 | 0xF0 | 0xB0);
        cpu.p = if taken_if_set { I } else { N | V | Z | C | I };
        // BBRi falls through with the bit set, BBSi with it clear.
        bus.mem[RAM + 0x10] = if op & 0x0F == 0x0F && op < 0x80 { 0xFF } else { 0x00 };
        let got = step(&mut cpu, &mut bus);
        // ST0, ST1, ST2 store to the VDC: Hudson's count plus the VDC access cycle (pcetech.txt
        // 3.; Chris Covell's CPU timing test has them among the 5-cycle instructions on hardware)
        let vdc = matches!(op, 0x03 | 0x13 | 0x23) as u64;
        assert_eq!(got, manual_cycles(op) + vdc, "opcode {op:02x}");
    }
}

#[test]
fn vdc_and_vce_accesses_take_one_more_cycle() {
    // pcetech.txt 3., note 3: every read or write of the VDC ($0000-$03FF of the I/O page) or the
    // VCE ($0400-$07FF), whatever the addressing mode, takes one more cycle; the PSG and the rest
    // do not. With MPR0 = $FF: LDA $0002 (VDC) 5 + 1, STA $0404 (VCE) 5 + 1, LDA $0800 (PSG) 5,
    // TSB $0003 (VDC: a read and a write) 7 + 2; TIA $3000 -> $0002, two bytes: 17 + 2 * (6 + 1).
    let (mut cpu, mut bus) =
        machine(&[0xAD, 0x02, 0x00, 0x8D, 0x04, 0x04, 0xAD, 0x00, 0x08, 0x0C, 0x03, 0x00, 0xE3, 0x00, 0x30, 0x02, 0x00, 0x02, 0x00]);
    assert_eq!(step(&mut cpu, &mut bus), 6, "LDA $0002");
    assert_eq!(step(&mut cpu, &mut bus), 6, "STA $0404");
    assert_eq!(step(&mut cpu, &mut bus), 5, "LDA $0800");
    assert_eq!(step(&mut cpu, &mut bus), 9, "TSB $0003");
    assert_eq!(step(&mut cpu, &mut bus), 17 + 2 * 7, "TIA to the VDC's data port");
}

#[test]
fn block_transfers_read_the_io_registers_as_zero() {
    // pcetech.txt 2.: a block transfer reading $0800-$17FF of the I/O page gets zero (the pad
    // port, the timer, the interrupt registers), whatever is there; other addresses read as usual.
    let (mut cpu, mut bus) = machine(&block(0x73, 0x1000, 0x3000, 2));
    bus.mem[0x1FF000] = 0x55;
    bus.mem[0x1FF001] = 0x66;
    step(&mut cpu, &mut bus);
    assert_eq!(bus.mem[RAM + 0x1000..RAM + 0x1002], [0, 0]);
    let (mut cpu, mut bus) = machine(&block(0x73, 0x4100, 0x3000, 1));
    bus.mem[0x100] = 0x77; // MPR2 = 0: logical $4100 is physical $0100
    step(&mut cpu, &mut bus);
    assert_eq!(bus.mem[RAM + 0x1000], 0x77);
}

#[test]
fn tma_zero_reads_the_last_mpr_value() {
    // pcetech.txt 2.: TMA #$00 returns the last value TAM wrote (with a bit set) or TMA read; TAM
    // #$00 writes no MPR and leaves that value.
    let (mut cpu, mut bus) = machine(&[0xA9, 0x42, 0x53, 0x08, 0xA9, 0x99, 0x53, 0x00, 0xA9, 0x00, 0x43, 0x00]);
    for _ in 0..5 {
        step(&mut cpu, &mut bus);
    }
    assert_eq!(cpu.mpr[3], 0x42);
    assert!(cpu.mpr.iter().all(|&m| m != 0x99), "TAM #$00 writes nothing");
    step(&mut cpu, &mut bus);
    assert_eq!(cpu.a, 0x42, "TMA #$00: the last TAM value");
}

#[test]
fn taken_branches_add_two() {
    // SS-22 and on: "The number of cycles given in the table below is increased by 2" when taken;
    // BBRi/BBSi likewise (SS-20).
    let (mut cpu, mut bus) = machine(&[0xD0, 0x00, 0x0F, 0x10, 0x00]);
    cpu.p = 0;
    assert_eq!(step(&mut cpu, &mut bus), 4);
    assert_eq!(step(&mut cpu, &mut bus), 8);
    assert_eq!(cpu.pc, 0xE005);
}
