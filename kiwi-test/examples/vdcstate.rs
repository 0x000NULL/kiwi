//! Debug: run a card N frames and print the CPU and VDC/VCE state.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pce = kiwi_test::open(std::path::Path::new(&a[1])).unwrap();
    let n: u32 = a.get(2).map(|s| s.parse().unwrap()).unwrap_or(300);
    for f in 0..n {
        pce.run_frame();
        if f < 8 || f % 60 == 0 || f + 1 == n {
            let v = &pce.bus.vdc;
            println!(
                "f{f} pc={:04x} mpr={:02x?} p={:02x} cr={:04x} mwr={:04x} hsr={:04x} hdr={:04x} vpr={:04x} vdw={:04x} vcr={:04x} bxr={} byr={} vce_cr={:02x} lines={} irqd={:x} st={:02x}",
                pce.cpu.pc,
                pce.cpu.mpr,
                pce.cpu.p,
                v.cr,
                v.mwr,
                v.hsr,
                v.hdr,
                v.vpr,
                v.vdw,
                v.vcr,
                v.bxr,
                v.byr,
                pce.bus.vce.cr,
                pce.bus.last_lines,
                pce.bus.irq_disable,
                v.status
            );
        }
    }
}
