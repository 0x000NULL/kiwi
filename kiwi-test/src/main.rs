//! `kiwi-test`: load a HuCard headless, print what loaded, hash or dump the picture.
//! Exit status: 0 pass, 1 a check failed (`--expect`, `--rom-result`), 2 error (bad image, I/O).

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Kiwi's headless test harness")]
struct Args {
    /// A HuCard image (.pce, or a .zip holding one).
    image: PathBuf,
    /// Print the load line and exit.
    #[arg(long)]
    boot: bool,
    /// Frames to run.
    #[arg(long, default_value_t = 60)]
    frames: u32,
    /// Write the final picture as a PNG.
    #[arg(long)]
    png: Option<PathBuf>,
    /// Input script (TOML, see `kiwi_test::InputScript`).
    #[arg(long)]
    input: Option<PathBuf>,
    /// Also write `<png stem>-<frame>.png` at these frames.
    #[arg(long, value_delimiter = ',')]
    shots: Vec<u32>,
    /// Expected frame hash (16 hex digits); a mismatch exits 1.
    #[arg(long)]
    expect: Option<String>,
    /// Check Kiwi's own test-ROM result block (tests/roms/common/kiwi.inc); a failure exits 1.
    #[arg(long)]
    rom_result: bool,
    /// Port $1000 bit 6: us or jp (default: from the file name, else the image).
    #[arg(long)]
    region: Option<String>,
    /// Load the backup RAM from this file first (a battery save).
    #[arg(long)]
    bram_in: Option<PathBuf>,
    /// Write the backup RAM to this file at the end.
    #[arg(long)]
    bram_out: Option<PathBuf>,
    /// Write the sound of the whole run as a 16-bit stereo WAV at the PSG's rate.
    #[arg(long)]
    wav: Option<PathBuf>,
    /// Plug in the Avenue Pad 6 (III-VI in input scripts).
    #[arg(long)]
    six_button: bool,
}

fn run(args: &Args) -> anyhow::Result<bool> {
    let mut pce = kiwi_test::open(&args.image)?;
    match args.region.as_deref() {
        Some("us") => pce.set_us_region(true),
        Some("jp") => pce.set_us_region(false),
        Some(r) => anyhow::bail!("--region {r}: us or jp"),
        None => {}
    }
    pce.bus.six_button = args.six_button;
    if let Some(p) = &args.bram_in {
        pce.load_bram(&std::fs::read(p)?);
    }
    println!("{}", kiwi_test::boot_line(&args.image, &pce));
    if args.boot {
        return Ok(true);
    }
    let script = match &args.input {
        Some(p) => kiwi_test::InputScript::load(p)?,
        None => kiwi_test::InputScript::default(),
    };
    let start = std::time::Instant::now();
    let mut shot_err = None;
    let mut sound = Vec::new();
    kiwi_test::run_with_input(&mut pce, &script, args.frames, |f, p| {
        p.drain_audio(&mut sound);
        if args.shots.contains(&f) {
            if let Some(base) = &args.png {
                let stem = base.file_stem().unwrap_or_default().to_string_lossy();
                let path = base.with_file_name(format!("{stem}-{f}.png"));
                if let Err(e) = kiwi_test::write_png(p, &path) {
                    shot_err.get_or_insert(e);
                }
            }
            println!("shot {f}: {:016x}", kiwi_test::frame_hash(p));
        }
    })?;
    if let Some(e) = shot_err {
        return Err(e);
    }
    let dt = start.elapsed().as_secs_f64();
    if let Some(p) = &args.png {
        kiwi_test::write_png(&pce, p)?;
    }
    if let Some(p) = &args.wav {
        kiwi_test::write_wav(&sound, p)?;
    }
    if let Some(p) = &args.bram_out {
        std::fs::write(p, pce.bram())?;
    }
    let hash = format!("{:016x}", kiwi_test::frame_hash(&pce));
    println!("frames={} hash={hash} pc={:04x} ({:.1} fps)", args.frames, pce.cpu.pc, args.frames as f64 / dt.max(1e-9));
    let mut ok = true;
    if args.rom_result {
        let r = kiwi_test::RomResult::read(&pce);
        println!("rom: done={} status={:#04x} failed={} passed={} frames={}", r.done, r.status, r.failed, r.passed, r.frames);
        if !r.ok() {
            println!("FAIL: the ROM's result block");
            ok = false;
        }
    }
    if let Some(want) = &args.expect
        && !want.eq_ignore_ascii_case(&hash)
    {
        println!("FAIL: expected {want}");
        ok = false;
    }
    Ok(ok)
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args) {
        Ok(true) => ExitCode::from(0),
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}
