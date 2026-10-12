//! A small fighting bot for scripting walks: from a state, it walks toward the nearest enemy
//! sprite and swings (button I) until no enemy sprite is left on screen, recording every input as
//! an input-script fragment, so the walk replays as a fixed script.
//!
//!   cargo run --release -p kiwi-test --example neubot -- <card> <state> <out.png> <max frames> \
//!       <hero x addr> <hero y addr> [--bram file] [--log script.toml]
//!
//! The hero's screen position is its RAM position plus Neutopia's overworld offset (x - 30,
//! y - 73, measured against the sprite table). Enemies are the other sprites below the HUD
//! (screen y >= 48). Prints the recorded steps (frame offsets from the start); `--log` appends them
//! to an input script with `at` counted from power-on.

use kiwi_core::bus::pad;

#[derive(Clone, Copy, Debug)]
struct Spr {
    x: i32,
    y: i32,
}

fn sprites(pce: &kiwi_core::Pce) -> Vec<Spr> {
    let s = &pce.bus.vdc.satb;
    (0..64)
        .filter_map(|i| {
            let (y, x) = ((s[i * 4] & 0x3FF) as i32 - 64, (s[i * 4 + 1] & 0x3FF) as i32 - 32);
            ((0..240).contains(&y) && (0..256).contains(&x)).then_some(Spr { x, y })
        })
        .collect()
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let card = std::path::Path::new(&a[1]);
    let state = std::path::Path::new(&a[2]);
    let png = std::path::Path::new(&a[3]);
    let max: u32 = a[4].parse()?;
    let hx = usize::from_str_radix(a[5].trim_start_matches('$'), 16)?;
    let hy = usize::from_str_radix(a[6].trim_start_matches('$'), 16)?;
    let bram = a.iter().position(|s| s == "--bram").map(|i| std::path::PathBuf::from(&a[i + 1]));
    let log = a.iter().position(|s| s == "--log").map(|i| std::path::PathBuf::from(&a[i + 1]));
    let mut pce = kiwi_test::open(card)?;
    if let Some(b) = &bram
        && let Ok(d) = std::fs::read(b)
    {
        pce.load_bram(&d);
    }
    let keep = pce.bram().to_vec();
    pce.load_state(&std::fs::read(state)?).map_err(|e| anyhow::anyhow!(e))?;
    if bram.is_some() {
        pce.load_bram(&keep);
    }
    let start = pce.frame;
    let mut steps: Vec<(u16, u32)> = Vec::new();
    // KIWI_BOT_QUIET: frames without an enemy that end the fight (90; slimes burrow)
    let patience: u32 = std::env::var("KIWI_BOT_QUIET").ok().and_then(|v| v.parse().ok()).unwrap_or(90);
    let mut quiet = 0;
    let mut last_pos = (0i32, 0i32);
    let mut stuck = 0;
    let mut detour: u32 = 0;
    for f in 0..max {
        let ram = pce.ram();
        let (rx, ry) = (ram[hx] as i32, ram[hy] as i32);
        let spr = sprites(&pce);
        if f == 0 && std::env::var_os("KIWI_BOTDBG").is_some() {
            println!("# ram ({rx}, {ry}) sprites {spr:?}");
        }
        // the hero on screen: the RAM position plus the offset measured for the game (Neutopia's
        // overworld: x - 30, y - 73, the middle of its sprites)
        let hero = Some(Spr { x: rx - 30, y: ry - 73 });
        let enemies: Vec<Spr> =
            spr.iter().filter(|s| s.y >= 48).filter(|s| hero.is_none_or(|h| (s.x - h.x).abs() + (s.y - h.y).abs() > 24)).copied().collect();
        let mut held = 0u16;
        if let (Some(h), Some(e)) = (hero, enemies.iter().min_by_key(|e| hero.map_or(0, |h| (e.x - h.x).abs() + (e.y - h.y).abs()))) {
            quiet = 0;
            let (dx, dy) = (e.x - h.x, e.y - h.y);
            let dir = if dx.abs() > dy.abs() {
                if dx > 0 { pad::RIGHT } else { pad::LEFT }
            } else if dy > 0 {
                pad::DOWN
            } else {
                pad::UP
            };
            if (rx, ry) == last_pos {
                stuck += 1;
            } else {
                stuck = 0;
            }
            if stuck > 20 {
                detour = 24;
                stuck = 0;
            }
            held = if detour > 0 {
                detour -= 1;
                // sidestep on the other axis
                if dx.abs() > dy.abs() {
                    if f / 48 % 2 == 0 { pad::UP } else { pad::DOWN }
                } else if f / 48 % 2 == 0 {
                    pad::LEFT
                } else {
                    pad::RIGHT
                }
            } else if dx.abs() < 24 && dy.abs() < 24 {
                // face it, then swing every other 6 frames
                if f % 12 < 2 {
                    dir
                } else if f % 12 < 6 {
                    dir | pad::I
                } else {
                    0
                }
            } else {
                dir
            };
        } else {
            quiet += 1;
            if quiet > patience {
                println!("# no enemy for {patience} frames at frame offset {f}");
                break;
            }
        }
        last_pos = (rx, ry);
        match steps.last_mut() {
            Some((m, n)) if *m == held => *n += 1,
            _ => steps.push((held, 1)),
        }
        pce.set_buttons(held);
        pce.run_frame();
    }
    pce.set_buttons(0);
    std::fs::write(state, pce.save_state())?;
    kiwi_test::write_png(&pce, png)?;
    let mut at = 0;
    let mut logged = String::new();
    for (m, n) in &steps {
        if *m != 0 {
            let names: Vec<&str> = ["I", "II", "SELECT", "RUN", "RIGHT", "LEFT", "UP", "DOWN"]
                .iter()
                .enumerate()
                .filter(|(i, _)| m & (1 << i) != 0)
                .map(|(_, s)| *s)
                .collect();
            println!("{at} {} {n}", names.join("+"));
            let quoted: Vec<String> = names.iter().map(|s| format!("{s:?}")).collect();
            logged += &format!("[[step]]\nat = {}\nbuttons = [{}]\nframes = {n}\n", start + at as u64, quoted.join(", "));
        }
        at += n;
    }
    if let Some(l) = &log {
        use std::io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(l)?.write_all(logged.as_bytes())?;
    }
    println!("# frames {at}, hero ram ({:02x}, {:02x})", pce.ram()[hx], pce.ram()[hy]);
    Ok(())
}
