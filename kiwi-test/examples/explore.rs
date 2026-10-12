//! Step through a game from a save state, for scripting long walks: loads `<state>` (or powers on
//! when it is missing), runs `frames` frames holding the buttons given for each span, writes the
//! state back and a PNG at the end (and every `--every` frames).
//!
//!   cargo run --release -p kiwi-test --example explore -- <card> <state> <out.png> <frames> \
//!       [BUTTONS:frames ...] [--every N] [--bram <file>] [--log <script.toml>]
//!
//! A span is `UP+I:30` (hold UP and I for 30 frames) or `-:20` (nothing). Spans repeat until
//! `frames` run out. The BRAM file (when it exists) replaces the state's, and is written back at
//! the end. `--log` appends every span that holds a button to an input script, `at` counted from
//! power-on, so a walk built in pieces replays as one script.

use std::path::Path;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let (card, state, png) = (Path::new(&a[1]), Path::new(&a[2]), Path::new(&a[3]));
    let frames: u32 = a[4].parse()?;
    let mut spans: Vec<(u16, u32)> = Vec::new();
    let (mut every, mut bram, mut log) = (0u32, None, None);
    let mut i = 5;
    while i < a.len() {
        match a[i].as_str() {
            "--every" => {
                every = a[i + 1].parse()?;
                i += 2;
            }
            "--log" => {
                log = Some(Path::new(&a[i + 1]).to_path_buf());
                i += 2;
            }
            "--bram" => {
                bram = Some(Path::new(&a[i + 1]).to_path_buf());
                i += 2;
            }
            s => {
                let (b, n) = s.split_once(':').ok_or_else(|| anyhow::anyhow!("{s}: BUTTONS:frames"))?;
                let mut mask = 0;
                if b != "-" {
                    for name in b.split('+') {
                        mask |= kiwi_test::button_bit(name).ok_or_else(|| anyhow::anyhow!("{name}?"))?;
                    }
                }
                spans.push((mask, n.parse()?));
                i += 1;
            }
        }
    }
    if spans.is_empty() {
        spans.push((0, frames));
    }
    let mut pce = kiwi_test::open(card)?;
    // a BRAM file that exists replaces the state's; a missing one is written from it
    let given = bram.as_ref().and_then(|b| std::fs::read(b).ok());
    if let Ok(s) = std::fs::read(state) {
        pce.load_state(&s).map_err(|e| anyhow::anyhow!(e))?;
    }
    if let Some(d) = &given {
        pce.load_bram(d);
    }
    let (mut span, mut left) = (0usize, spans[0].1);
    let mut logged = String::new();
    for f in 1..=frames {
        while left == 0 {
            span = (span + 1) % spans.len();
            left = spans[span].1;
        }
        let (mask, n) = spans[span];
        if mask != 0 && left == n {
            logged += &script_step(pce.frame, mask, n.min(frames - f + 1));
        }
        pce.set_buttons(mask);
        pce.run_frame();
        left -= 1;
        if every > 0 && f % every == 0 && f != frames {
            let stem = png.file_stem().unwrap().to_string_lossy();
            kiwi_test::write_png(&pce, &png.with_file_name(format!("{stem}-{f}.png")))?;
        }
    }
    pce.set_buttons(0);
    std::fs::write(state, pce.save_state())?;
    kiwi_test::write_png(&pce, png)?;
    if let Some(b) = &bram {
        std::fs::write(b, pce.bram())?;
    }
    if let Some(l) = &log {
        use std::io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(l)?.write_all(logged.as_bytes())?;
    }
    println!("frame {}", pce.frame);
    // KIWI_DUMP=start,len (hex): print that span of work RAM, 16 bytes a row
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

/// One `[[step]]` of an input script.
pub fn script_step(at: u64, mask: u16, frames: u32) -> String {
    let names: Vec<String> = ["I", "II", "SELECT", "RUN", "RIGHT", "LEFT", "UP", "DOWN", "VI", "V", "III", "IV"]
        .iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, s)| format!("\"{s}\""))
        .collect();
    format!("[[step]]\nat = {at}\nbuttons = [{}]\nframes = {frames}\n", names.join(", "))
}
