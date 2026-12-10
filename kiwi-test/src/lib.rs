//! Kiwi's test harness library: loading HuCards (`.pce`, or the `.pce` inside a `.zip`), running,
//! hashing and dumping the picture, reading the own test ROMs' result block, for the headless
//! runner, the `kiwi-test` CLI and the integration tests.

use kiwi_core::{Pce, pad};
use std::io::Read;
use std::path::{Path, PathBuf};

/// A directory from env var `var`, relative paths taken from the workspace root. `None` when
/// unset (tests skip), unless `required` and `KIWI_TESTS_REQUIRED=1`, which makes a missing test
/// directory a failure (CI sets it). `KIWI_ROMS` (commercial HuCards) is never required.
fn env_dir(var: &str, required: bool) -> Option<PathBuf> {
    match std::env::var_os(var) {
        Some(d) => {
            let p = PathBuf::from(d);
            Some(if p.is_relative() { workspace().join(p) } else { p })
        }
        None => {
            if required && tests_required() {
                panic!("{var} is unset and KIWI_TESTS_REQUIRED=1");
            }
            None
        }
    }
}

/// `KIWI_TESTS_REQUIRED=1`: a skip is a failure.
pub fn tests_required() -> bool {
    std::env::var("KIWI_TESTS_REQUIRED").as_deref() == Ok("1")
}

/// The workspace root.
pub fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The downloaded test-ROM directory (`KIWI_TESTS_DIR`, filled by `scripts/fetch-tests.ps1`).
pub fn tests_dir() -> Option<PathBuf> {
    env_dir("KIWI_TESTS_DIR", true)
}

/// The commercial HuCard directory (`KIWI_ROMS`). Read only: never write files beside the cards.
pub fn roms_dir() -> Option<PathBuf> {
    env_dir("KIWI_ROMS", false)
}

/// Kiwi's own test ROMs, built into `tests/roms/bin` (committed).
pub fn own_rom(name: &str) -> PathBuf {
    workspace().join("tests").join("roms").join("bin").join(format!("{name}.pce"))
}

/// The bytes of a HuCard image: a `.pce` file, or the first `.pce` (by name) inside a `.zip`.
pub fn read_card(path: &Path) -> anyhow::Result<Vec<u8>> {
    let ctx = |e: &dyn std::fmt::Display| anyhow::anyhow!("{}: {e}", path.display());
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if ext == "zip" {
        let file = std::fs::File::open(path).map_err(|e| ctx(&e))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| ctx(&e))?;
        let mut names: Vec<String> = zip.file_names().flatten().filter(|n| n.to_ascii_lowercase().ends_with(".pce")).map(String::from).collect();
        names.sort();
        let Some(name) = names.first() else { anyhow::bail!("{}: no .pce inside the zip", path.display()) };
        let mut f = zip.by_name(name).map_err(|e| ctx(&e))?;
        let mut bytes = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut bytes).map_err(|e| ctx(&e))?;
        Ok(bytes)
    } else {
        std::fs::read(path).map_err(|e| ctx(&e))
    }
}

/// The region a file name implies: `Some(true)` for "(USA)" / "(U)", `Some(false)` for "(Japan)" /
/// "(J)", `None` otherwise.
pub fn region_from_name(path: &Path) -> Option<bool> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name.contains("(usa") || name.contains("(u)") {
        Some(true)
    } else if name.contains("(japan") || name.contains("(j)") {
        Some(false)
    } else {
        None
    }
}

/// Loads and powers on a HuCard; the region follows the file name when it names one.
pub fn open(path: &Path) -> anyhow::Result<Pce> {
    let bytes = read_card(path)?;
    let mut pce = Pce::from_rom(&bytes).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    if let Some(us) = region_from_name(path) {
        pce.set_us_region(us);
    }
    Ok(pce)
}

/// Opens a HuCard and runs it for `frames` frames with no input.
pub fn run(path: &Path, frames: u32) -> anyhow::Result<Pce> {
    let mut pce = open(path)?;
    for _ in 0..frames {
        pce.run_frame();
    }
    Ok(pce)
}

/// The displayed picture: width, height, RGBA8.
pub fn picture(pce: &Pce) -> (u32, u32, Vec<u8>) {
    let (w, h) = pce.display_size();
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    pce.display_rgba(&mut px);
    (w, h, px)
}

/// xxh3-64 of the displayed picture (width and height as u32 LE, then RGBA8 rows), the
/// golden-file hash.
pub fn frame_hash(pce: &Pce) -> u64 {
    let (w, h, px) = picture(pce);
    let mut bytes = Vec::with_capacity(8 + px.len());
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    bytes.extend_from_slice(&px);
    xxhash_rust::xxh3::xxh3_64(&bytes)
}

/// Writes the displayed picture as an RGB PNG at its native size.
pub fn write_png(pce: &Pce, path: &Path) -> anyhow::Result<()> {
    let (w, h, px) = picture(pce);
    let rgb: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&rgb)?;
    Ok(())
}

/// The line `kiwi-test` prints about what it loaded.
pub fn boot_line(path: &Path, pce: &Pce) -> String {
    let Some(card) = &pce.bus.card else { return format!("{}\tno card", path.display()) };
    format!(
        "{}\tsize={}\treset={:04x}\theader={}\tbit_reversed={}\tregion={}",
        path.display(),
        card.rom.len(),
        card.reset_vector(),
        card.info.header,
        card.info.bit_reversed,
        if pce.bus.us_region { "us" } else { "jp" }
    )
}

/// The result block Kiwi's own test ROMs keep at the start of work RAM (tests/roms/common/kiwi.inc).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RomResult {
    /// "KIWI" is written: the ROM ran its checks and reached its main loop.
    pub done: bool,
    /// 0 running, 1 passed, $FF failed.
    pub status: u8,
    /// The first failed check (0 when none).
    pub failed: u8,
    pub frames: u16,
    pub passed: u8,
}

impl RomResult {
    pub fn read(pce: &Pce) -> RomResult {
        let r = pce.ram();
        RomResult { done: &r[0..4] == b"KIWI", status: r[4], failed: r[5], frames: u16::from_le_bytes([r[6], r[7]]), passed: r[8] }
    }

    pub fn ok(&self) -> bool {
        self.done && self.status == 1
    }
}

/// An input script: buttons held from frame `at` (0-based, the frame they are held during) for
/// `frames` frames. With `every = N` the step repeats every N frames until frame `until`
/// (exclusive), e.g. a tap that keeps advancing dialogue.
///
/// ```toml
/// [[step]]
/// at = 300
/// buttons = ["RUN"]
/// frames = 4
/// ```
#[derive(serde::Deserialize, Default, Clone)]
pub struct InputScript {
    #[serde(default)]
    pub step: Vec<Step>,
}

#[derive(serde::Deserialize, Clone)]
pub struct Step {
    pub at: u32,
    #[serde(default)]
    pub buttons: Vec<String>,
    #[serde(default = "one")]
    pub frames: u32,
    /// Repeat every this many frames ...
    pub every: Option<u32>,
    /// ... up to this frame (exclusive; required with `every`).
    pub until: Option<u32>,
}

impl Step {
    /// The step is held during `frame`.
    pub fn covers(&self, frame: u32) -> bool {
        match (self.every, self.until) {
            (Some(n), Some(end)) if n > 0 => frame >= self.at && frame < end && (frame - self.at) % n < self.frames,
            _ => frame >= self.at && frame < self.at + self.frames,
        }
    }
}

fn one() -> u32 {
    1
}

impl InputScript {
    pub fn load(path: &Path) -> anyhow::Result<InputScript> {
        let text = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        Ok(toml::from_str(&text)?)
    }

    /// The buttons held during `frame` (see [`button_bit`]).
    pub fn buttons(&self, frame: u32) -> anyhow::Result<u16> {
        let mut held = 0;
        for s in &self.step {
            if s.covers(frame) {
                for b in &s.buttons {
                    held |= button_bit(b).ok_or_else(|| anyhow::anyhow!("unknown button {b}"))?;
                }
            }
        }
        Ok(held)
    }
}

/// The pad's buttons by name: I, II, SELECT, RUN, UP, DOWN, LEFT, RIGHT, and the Avenue Pad 6's
/// III, IV, V, VI (kiwi_core::pad).
pub fn button_bit(name: &str) -> Option<u16> {
    const NAMES: [(&str, u16); 12] = [
        ("I", pad::I),
        ("II", pad::II),
        ("SELECT", pad::SELECT),
        ("RUN", pad::RUN),
        ("UP", pad::UP),
        ("DOWN", pad::DOWN),
        ("LEFT", pad::LEFT),
        ("RIGHT", pad::RIGHT),
        ("III", pad::III),
        ("IV", pad::IV),
        ("V", pad::V),
        ("VI", pad::VI),
    ];
    NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, b)| b)
}

/// Runs `frames` frames with an input script, calling `each(frame_number, pce)` after each one
/// (frame numbers start at 1).
pub fn run_with_input(pce: &mut Pce, script: &InputScript, frames: u32, mut each: impl FnMut(u32, &mut Pce)) -> anyhow::Result<()> {
    for f in 0..frames {
        pce.set_buttons(script.buttons(f)?);
        pce.run_frame();
        each(f + 1, pce);
    }
    Ok(())
}

/// Writes stereo 16-bit samples at the PSG's rate as a WAV file.
pub fn write_wav(samples: &[[i16; 2]], path: &Path) -> anyhow::Result<()> {
    let rate = kiwi_core::psg::SAMPLE_RATE;
    let data = (samples.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s[0].to_le_bytes());
        b.extend_from_slice(&s[1].to_le_bytes());
    }
    std::fs::write(path, b)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeating_steps() {
        let s: InputScript = toml::from_str(
            "[[step]]\nat = 10\nbuttons = [\"i\"]\nframes = 2\nevery = 5\nuntil = 21\n\
             [[step]]\nat = 3\nbuttons = [\"RUN\", \"LEFT\"]\nframes = 2\n",
        )
        .unwrap();
        let held: Vec<u32> = (0..30).filter(|&f| s.buttons(f).unwrap() != 0).collect();
        assert_eq!(held, [3, 4, 10, 11, 15, 16, 20]);
        assert_eq!(s.buttons(3).unwrap(), pad::RUN | pad::LEFT);
        assert_eq!(s.buttons(10).unwrap(), pad::I);
    }

    #[test]
    fn regions_from_names() {
        assert_eq!(region_from_name(Path::new("Bonk's Adventure (USA).pce")), Some(true));
        assert_eq!(region_from_name(Path::new("x/Street Fighter II' (Japan).pce")), Some(false));
        assert_eq!(region_from_name(Path::new("hello.pce")), None);
    }
}
