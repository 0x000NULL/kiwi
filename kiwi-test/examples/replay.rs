//! Replays an input script from power-on to a frame and saves the state there (and a PNG), so a
//! scripted walk can be picked up again with `explore` from any point:
//!
//!   cargo run --release -p kiwi-test --example replay -- <card> <script.toml> <frames> <out.state> <out.png>
//!
//! Prints the hero-style RAM dump of `KIWI_DUMP=start,len` (hex) like `explore`.

use std::path::Path;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let script = kiwi_test::InputScript::load(Path::new(&a[2]))?;
    let frames: u32 = a[3].parse()?;
    let mut pce = kiwi_test::open(Path::new(&a[1]))?;
    kiwi_test::run_with_input(&mut pce, &script, frames, |_, _| {})?;
    std::fs::write(&a[4], pce.save_state())?;
    kiwi_test::write_png(&pce, Path::new(&a[5]))?;
    println!("frame {}", pce.frame);
    if let Ok(d) = std::env::var("KIWI_DUMP")
        && let Some((st, n)) = d.split_once(',')
    {
        let (st, n) = (usize::from_str_radix(st, 16)?, usize::from_str_radix(n, 16)?);
        for row in (st..st + n).step_by(16) {
            println!("{row:04x}: {:02x?}", &pce.ram()[row..(row + 16).min(0x2000)]);
        }
    }
    Ok(())
}
