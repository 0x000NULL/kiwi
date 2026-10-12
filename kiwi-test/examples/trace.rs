//! Debug: trace the first N instructions of a card.
use kiwi_core::cpu::CpuBus;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pce = kiwi_test::open(std::path::Path::new(&a[1])).unwrap();
    let n: u64 = a.get(2).map(|s| s.parse().unwrap()).unwrap_or(100);
    pce.cpu.step(&mut pce.bus);
    for _ in 0..n {
        let pc = pce.cpu.pc;
        let ph = pce.cpu.phys(pc);
        let b: Vec<u8> = (0..3).map(|i| pce.bus.peek(pce.cpu.phys(pc.wrapping_add(i)))).collect();
        println!(
            "{pc:04x} [{ph:06x}] {:02x} {:02x} {:02x}  a={:02x} x={:02x} y={:02x} s={:02x} p={:02x} mpr={:02x?}",
            b[0], b[1], b[2], pce.cpu.a, pce.cpu.x, pce.cpu.y, pce.cpu.s, pce.cpu.p, pce.cpu.mpr
        );
        pce.cpu.step(&mut pce.bus);
    }
}
