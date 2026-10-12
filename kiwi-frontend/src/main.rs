//! Kiwi, the desktop player for kiwi-core. The window, the library, save slots, settings and
//! couch mode arrive in M3 (on the fruit-basket crates); until then the binary runs headless.
//!
//! `--headless --frames N [--dump out.png] <rom.pce|rom.zip>` runs without a window and prints
//! the frame hash (`kiwi-test`'s); `--bench N` measures the core's speed.

use anyhow::{Result, bail};
use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

#[derive(Parser)]
#[command(name = "kiwi", version, about = "Kiwi, a PC Engine emulator")]
struct Cli {
    /// A HuCard image (.pce, or a .zip holding one).
    image: Option<PathBuf>,
    /// Run without a window.
    #[arg(long)]
    headless: bool,
    /// Frames to run headless.
    #[arg(long, default_value_t = 60)]
    frames: u32,
    /// Write the picture of the last frame as a PNG (headless).
    #[arg(long)]
    dump: Option<PathBuf>,
    /// Run N frames as fast as possible and print the speed.
    #[arg(long)]
    bench: Option<u32>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = if cli.headless {
        headless(&cli)
    } else if let Some(n) = cli.bench {
        bench(&cli, n)
    } else {
        Err(anyhow::anyhow!("the window arrives in M3; use --headless or --bench"))
    };
    match result {
        Ok(()) => ExitCode::from(0),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// `--headless`: run the card for `--frames`, print the frame hash, optionally dump the picture.
fn headless(cli: &Cli) -> Result<()> {
    let Some(image) = &cli.image else { bail!("--headless needs a HuCard image") };
    let pce = kiwi_test::run(image, cli.frames)?;
    if let Some(p) = &cli.dump {
        kiwi_test::write_png(&pce, p)?;
    }
    println!("{:016x}", kiwi_test::frame_hash(&pce));
    Ok(())
}

/// Headless speed measurement; the output format is consumed by performance tracking.
fn bench(cli: &Cli, frames: u32) -> Result<()> {
    let Some(image) = &cli.image else { bail!("--bench needs a HuCard image") };
    let mut pce = kiwi_test::open(image)?;
    let t0 = Instant::now();
    for _ in 0..frames {
        pce.run_frame();
    }
    let dt = t0.elapsed().as_secs_f64();
    println!("{frames} frames in {dt:.2}s = {:.1} fps (hash {:016x})", frames as f64 / dt, kiwi_test::frame_hash(&pce));
    Ok(())
}
