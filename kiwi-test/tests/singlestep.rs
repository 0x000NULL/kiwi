//! The 65C02 SingleStepTests (SingleStepTests/65x02 `rockwell65c02/v1`, pinned in
//! scripts/sst-pin.txt) on the opcodes the HuC6280 shares with the Rockwell 65C02: 1000 cases per
//! opcode, every case with `KIWI_SST_FULL=1`; `KIWI_SST_ONLY=69` runs one opcode.
//!
//! The CPU runs on a flat 64 KB bus (`Cpu::flat`: MPRi = i, zero page and stack at $0000/$0100,
//! as the vectors assume). Registers, P and RAM are compared after one instruction; bus cycles
//! are not (the HuC6280's counts are its own, checked by kiwi-test/tests/hudson.rs). The
//! exclusions and masks below are listed in docs/COMPAT.md "65C02 SingleStepTests".

use kiwi_core::cpu::{B, Cpu, CpuBus, D, N, T, V};
use serde::Deserialize;

/// Opcodes left out, with the reason.
const EXCLUDED: &[(u8, &str)] = &[
    (0x00, "BRK: the HuC6280 vectors through $FFF6 (HB-17)"),
    (0x02, "SXY (Hudson)"),
    (0x03, "ST0 (Hudson)"),
    (0x13, "ST1 (Hudson)"),
    (0x23, "ST2 (Hudson)"),
    (0x22, "SAX (Hudson)"),
    (0x42, "SAY (Hudson)"),
    (0x43, "TMA (Hudson)"),
    (0x53, "TAM (Hudson)"),
    (0x54, "CSL (Hudson)"),
    (0xD4, "CSH (Hudson)"),
    (0x44, "BSR (Hudson)"),
    (0x62, "CLA (Hudson)"),
    (0x82, "CLX (Hudson)"),
    (0xC2, "CLY (Hudson)"),
    (0x73, "TII (Hudson)"),
    (0xC3, "TDD (Hudson)"),
    (0xD3, "TIN (Hudson)"),
    (0xE3, "TIA (Hudson)"),
    (0xF3, "TAI (Hudson)"),
    (0x83, "TST (Hudson)"),
    (0x93, "TST (Hudson)"),
    (0xA3, "TST (Hudson)"),
    (0xB3, "TST (Hudson)"),
    (0xF4, "SET (Hudson)"),
    // Blank on the HuC6280's map (HB-25), undocumented NOPs of several lengths on the 65C02.
    (0x0B, "undefined"),
    (0x1B, "undefined"),
    (0x2B, "undefined"),
    (0x33, "undefined"),
    (0x3B, "undefined"),
    (0x4B, "undefined"),
    (0x5B, "undefined"),
    (0x5C, "undefined"),
    (0x63, "undefined"),
    (0x6B, "undefined"),
    (0x7B, "undefined"),
    (0x8B, "undefined"),
    (0x9B, "undefined"),
    (0xAB, "undefined"),
    (0xBB, "undefined"),
    (0xCB, "undefined"),
    (0xDB, "undefined"),
    (0xDC, "undefined"),
    (0xE2, "undefined"),
    (0xEB, "undefined"),
    (0xFB, "undefined"),
    (0xFC, "undefined"),
];

/// Bits of P never compared: B (no flag on either chip; only its pushed copy means anything) and
/// bit 5 (always 1 on the 65C02, the T flag on the HuC6280).
const P_MASK: u8 = !(B | T);

#[derive(Deserialize)]
struct Case {
    name: String,
    initial: State,
    #[serde(rename = "final")]
    fin: State,
}

#[derive(Deserialize)]
struct State {
    pc: u16,
    s: u8,
    a: u8,
    x: u8,
    y: u8,
    p: u8,
    ram: Vec<(u16, u8)>,
}

struct Flat {
    mem: Vec<u8>,
}

impl CpuBus for Flat {
    fn read(&mut self, addr: u32) -> u8 {
        self.mem[addr as usize & 0xFFFF]
    }
    fn write(&mut self, addr: u32, v: u8) {
        self.mem[addr as usize & 0xFFFF] = v;
    }
    fn peek(&self, addr: u32) -> u8 {
        self.mem[addr as usize & 0xFFFF]
    }
    fn tick(&mut self, _cycles: u32) {}
}

/// The flags compared for `op` in a case starting with P = `p0`.
fn flag_mask(op: u8, p0: u8) -> u8 {
    match op {
        // BIT #nn, TSB, TRB: N and V from memory on the HuC6280 (HB-5); Z alone on the 65C02.
        0x89 | 0x04 | 0x0C | 0x14 | 0x1C => P_MASK & !(N | V),
        // Decimal ADC/SBC: V is unaffected on the HuC6280 (SS-17, SS-74).
        0x61 | 0x65 | 0x69 | 0x6D | 0x71 | 0x72 | 0x75 | 0x79 | 0x7D | 0xE1 | 0xE5 | 0xE9 | 0xED | 0xF1 | 0xF2 | 0xF5 | 0xF9 | 0xFD
            if p0 & D != 0 =>
        {
            P_MASK & !V
        }
        _ => P_MASK,
    }
}

/// Runs one case; `None` on a pass, else a description of the first difference.
fn run_case(c: &Case, mem: &mut Vec<u8>) -> Option<String> {
    mem.fill(0);
    for &(a, v) in &c.initial.ram {
        mem[a as usize] = v;
    }
    let op = mem[c.initial.pc as usize];
    let mut cpu = Cpu::flat(c.initial.pc);
    cpu.a = c.initial.a;
    cpu.x = c.initial.x;
    cpu.y = c.initial.y;
    cpu.s = c.initial.s;
    cpu.p = c.initial.p & !T;
    let mut bus = Flat { mem: std::mem::take(mem) };
    cpu.step(&mut bus);
    *mem = bus.mem;
    let f = &c.fin;
    let pm = flag_mask(op, c.initial.p);
    let mut errs = Vec::new();
    if cpu.pc != f.pc {
        errs.push(format!("pc {:04x} want {:04x}", cpu.pc, f.pc));
    }
    for (n, got, want) in [("a", cpu.a, f.a), ("x", cpu.x, f.x), ("y", cpu.y, f.y), ("s", cpu.s, f.s)] {
        if got != want {
            errs.push(format!("{n} {got:02x} want {want:02x}"));
        }
    }
    if cpu.p & pm != f.p & pm {
        errs.push(format!("p {:02x} want {:02x} (mask {pm:02x})", cpu.p, f.p));
    }
    // PHP pushes T (0) where the 65C02 pushes bit 5 set.
    let pushed_p = if op == 0x08 { Some(0x100 + c.initial.s as usize) } else { None };
    for &(a, want) in &f.ram {
        let got = mem[a as usize];
        let m = if Some(a as usize) == pushed_p { !T } else { 0xFF };
        if got & m != want & m {
            errs.push(format!("ram[{a:04x}] {got:02x} want {want:02x}"));
        }
    }
    if errs.is_empty() { None } else { Some(format!("{}: {}", c.name, errs.join(", "))) }
}

/// The first `limit` cases of one opcode's file (one case per line).
fn cases(path: &std::path::Path, limit: usize) -> Vec<Case> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with('{'))
        .take(limit)
        .map(|l| serde_json::from_str(l.trim_end_matches([',', ']'])).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
        .collect()
}

#[test]
fn rockwell_65c02_shared_subset() {
    let Some(dir) = kiwi_test::tests_dir() else {
        eprintln!("KIWI_TESTS_DIR unset: skipped");
        return;
    };
    let dir = dir.join("65x02").join("rockwell65c02").join("v1");
    assert!(dir.is_dir(), "{}: run scripts/fetch-tests.ps1", dir.display());
    let full = std::env::var("KIWI_SST_FULL").as_deref() == Ok("1");
    let only = std::env::var("KIWI_SST_ONLY").ok().map(|s| u8::from_str_radix(&s, 16).expect("KIWI_SST_ONLY=hex opcode"));
    let limit = if full { usize::MAX } else { 1000 };
    let mut mem = vec![0u8; 0x10000];
    let (mut ran, mut failed_ops) = (0usize, Vec::new());
    for op in 0..=255u8 {
        if EXCLUDED.iter().any(|&(x, _)| x == op) || only.is_some_and(|o| o != op) {
            continue;
        }
        let cs = cases(&dir.join(format!("{op:02x}.json")), limit);
        let mut fails = cs.iter().filter_map(|c| run_case(c, &mut mem));
        ran += cs.len();
        if let Some(first) = fails.next() {
            let more = fails.count();
            failed_ops.push(format!("{op:02x}: {first} (+{more} more)"));
        }
    }
    assert!(failed_ops.is_empty(), "{} opcodes fail:\n{}", failed_ops.len(), failed_ops.join("\n"));
    eprintln!("65C02 SST: {ran} cases pass");
}
