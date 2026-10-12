//! Debug: run a card N frames, then log the VDC register writes (with the frame line) during one
//! more frame.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pce = kiwi_test::open(std::path::Path::new(&a[1])).unwrap();
    let n: u32 = a[2].parse().unwrap();
    for _ in 0..n {
        pce.run_frame();
    }
    let mut last = (pce.bus.vdc.bxr, pce.bus.vdc.byr, pce.bus.vdc.cr, pce.bus.vdc.rcr);
    pce.bus.frame_done = false;
    while !pce.bus.frame_done {
        pce.cpu.step(&mut pce.bus);
        let v = &pce.bus.vdc;
        let now = (v.bxr, v.byr, v.cr, v.rcr);
        if now != last {
            println!("line {:3} raster {:3}: bxr={} byr={} cr={:04x} rcr={}", pce.bus.line, v.raster, now.0, now.1, now.2, now.3);
            last = now;
        }
    }
}
