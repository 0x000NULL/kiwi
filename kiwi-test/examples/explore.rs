//! Step through a game from a save state, for scripting long walks: loads `<state>` (or powers on
//! when it is missing), runs `frames` frames holding the buttons given for each span, writes the
//! state back and a PNG at the end (and every `--every` frames).
//!
//!   cargo run --release -p kiwi-test --example explore -- <card> <state> <out.png> <frames> \
//!       [BUTTONS:frames ...] [--every N] [--bram <file>]
//!
//! A span is `UP+I:30` (hold UP and I for 30 frames) or `-:20` (nothing). Spans repeat until
//! `frames` run out. The BRAM file is loaded first and written back at the end.

use std::path::Path;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let (card, state, png) = (Path::new(&a[1]), Path::new(&a[2]), Path::new(&a[3]));
    let frames: u32 = a[4].parse()?;
    let mut spans: Vec<(u16, u32)> = Vec::new();
    let (mut every, mut bram) = (0u32, None);
    let mut i = 5;
    while i < a.len() {
        match a[i].as_str() {
            "--every" => {
                every = a[i + 1].parse()?;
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
    if let Some(b) = &bram
        && let Ok(d) = std::fs::read(b)
    {
        pce.load_bram(&d);
    }
    if let Ok(s) = std::fs::read(state) {
        let keep = pce.bram().to_vec();
        pce.load_state(&s).map_err(|e| anyhow::anyhow!(e))?;
        if bram.is_some() {
            pce.load_bram(&keep);
        }
    }
    let (mut span, mut left) = (0usize, spans[0].1);
    for f in 1..=frames {
        while left == 0 {
            span = (span + 1) % spans.len();
            left = spans[span].1;
        }
        pce.set_buttons(spans[span].0);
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
    println!("frame {} ram[$c0..$d0] {:02x?}", pce.frame, &pce.ram()[0xC0..0xD0]);
    Ok(())
}
