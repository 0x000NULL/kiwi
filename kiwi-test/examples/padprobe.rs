//! Which work-RAM bytes a game changes when one pad button is held: runs the card twice to frame
//! `at` (with an Avenue Pad 6 plugged in), holding `button` from `from` in the second run, and
//! prints the bytes that differ. Finds where a game keeps its decoded pad.
//!
//!   cargo run --release -p kiwi-test --example padprobe -- <card> <from> <at>

use kiwi_core::bus::pad;

fn run(path: &std::path::Path, from: u32, at: u32, held: u16) -> anyhow::Result<Vec<u8>> {
    let mut pce = kiwi_test::open(path)?;
    pce.bus.six_button = true;
    for f in 0..at {
        pce.set_buttons(if f >= from { held } else { 0 });
        pce.run_frame();
    }
    Ok(pce.ram().to_vec())
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let path = std::path::PathBuf::from(&a[1]);
    let (from, at): (u32, u32) = (a[2].parse()?, a[3].parse()?);
    let base = run(&path, from, at, 0)?;
    for (name, b) in [("I", pad::I), ("II", pad::II), ("III", pad::III), ("IV", pad::IV), ("V", pad::V), ("VI", pad::VI), ("RUN", pad::RUN)]
    {
        let r = run(&path, from, at, b)?;
        let diff: Vec<String> =
            (0..base.len()).filter(|&i| base[i] != r[i]).take(12).map(|i| format!("{:04x}:{:02x}>{:02x}", i, base[i], r[i])).collect();
        println!("{name:4} {}", diff.join(" "));
    }
    Ok(())
}
