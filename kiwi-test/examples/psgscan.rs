//! Which PSG features a card uses, frame by frame: channels in DDA mode and channels playing noise
//! (the unverified LFSR). For the listening notes.
//!
//!   cargo run --release -p kiwi-test --example psgscan -- <card> <frames> [input.toml]
//!
//! Prints the frame ranges with DDA or noise on, per channel, as seconds.

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::PathBuf::from(&args[1]);
    let frames: u32 = args.get(2).map(|s| s.parse()).transpose()?.unwrap_or(1800);
    let script = match args.get(3) {
        Some(p) => kiwi_test::InputScript::load(std::path::Path::new(p))?,
        None => kiwi_test::InputScript::default(),
    };
    let mut pce = kiwi_test::open(&path)?;
    // per channel: the frame a run of DDA / noise started, and the runs
    let mut dda: [Option<u32>; 6] = [None; 6];
    let mut noise: [Option<u32>; 6] = [None; 6];
    let mut runs: Vec<(String, usize, u32, u32)> = Vec::new();
    let audible = |c: &kiwi_core::psg::Channel| c.on && c.al != 0 && c.bal != 0;
    kiwi_test::run_with_input(&mut pce, &script, frames, |f, p| {
        let mal = p.bus.psg.mal != 0;
        for (i, c) in p.bus.psg.ch.iter().enumerate() {
            let d = mal && audible(c) && c.dda;
            let n = mal && audible(c) && !c.dda && i >= 4 && c.noise;
            for (state, on, kind) in [(&mut dda[i], d, "DDA"), (&mut noise[i], n, "noise")] {
                match (*state, on) {
                    (None, true) => *state = Some(f),
                    (Some(s), false) => {
                        runs.push((kind.into(), i + 1, s, f));
                        *state = None;
                    }
                    _ => {}
                }
            }
        }
    })?;
    for i in 0..6 {
        if let Some(s) = dda[i] {
            runs.push(("DDA".into(), i + 1, s, frames));
        }
        if let Some(s) = noise[i] {
            runs.push(("noise".into(), i + 1, s, frames));
        }
    }
    runs.sort_by_key(|r| (r.0.clone(), r.2));
    let fps = 60.05;
    for (kind, ch, s, e) in &runs {
        println!("{kind:5} ch{ch} {:7.2}s - {:7.2}s ({} frames)", *s as f64 / fps, *e as f64 / fps, e - s);
    }
    let total = |k: &str| runs.iter().filter(|r| r.0 == k).map(|r| r.3 - r.2).sum::<u32>();
    println!("total: DDA {} channel-frames, noise {} channel-frames", total("DDA"), total("noise"));
    Ok(())
}
