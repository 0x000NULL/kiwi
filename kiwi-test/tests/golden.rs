//! Test-ROM screen goldens (tests/golden.toml): each ROM runs `frames` frames and its picture's
//! xxh3 must match. A golden is pinned only after its PNG has been reviewed; until
//! then it carries `pending = "..."` and is recorded but not compared.
//!
//! `KIWI_GOLDEN_RECORD=<dir>` writes every golden's PNG and prints its hash instead of comparing
//! (for the contact sheet; never into the repository's ROM folders).

use serde::Deserialize;

#[derive(Deserialize)]
struct Goldens {
    #[serde(default)]
    golden: Vec<Golden>,
}

#[derive(Deserialize)]
struct Golden {
    /// An own ROM's name (tests/roms/bin/<rom>.pce).
    rom: String,
    frames: u32,
    #[serde(default)]
    hash: String,
    /// Not reviewed yet: recorded, not compared.
    pending: Option<String>,
}

#[test]
fn goldens_match() {
    let text = std::fs::read_to_string(kiwi_test::workspace().join("tests/golden.toml")).unwrap();
    let g: Goldens = toml::from_str(&text).unwrap();
    let record = std::env::var_os("KIWI_GOLDEN_RECORD").map(std::path::PathBuf::from);
    let mut bad = Vec::new();
    for e in &g.golden {
        let pce = kiwi_test::run(&kiwi_test::own_rom(&e.rom), e.frames).unwrap();
        let hash = format!("{:016x}", kiwi_test::frame_hash(&pce));
        if let Some(dir) = &record {
            std::fs::create_dir_all(dir).unwrap();
            kiwi_test::write_png(&pce, &dir.join(format!("{}-{}.png", e.rom, e.frames))).unwrap();
            eprintln!("{} @{}: {hash}", e.rom, e.frames);
        } else if e.pending.is_some() {
            eprintln!("{} @{}: pending ({hash})", e.rom, e.frames);
        } else if hash != e.hash {
            bad.push(format!("{} @{}: {hash}, golden {}", e.rom, e.frames, e.hash));
        }
    }
    assert!(bad.is_empty(), "goldens differ:\n{}", bad.join("\n"));
}
