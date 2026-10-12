//! The exit titles (tests/compat.toml) from `KIWI_ROMS`: each file's sha1 against the folder's
//! MANIFEST and the pin, what the loader finds, then the frame checkpoints: after an optional
//! input script (tests/inputs/*.toml), the picture's xxh3 at each `[[title.shot]]` frame. Skips
//! when `KIWI_ROMS` is unset (the cards are your own; never required). `KIWI_COMPAT_ONLY=name`
//! runs one title.
//!
//! A checkpoint is pinned only after its PNG has been reviewed; until then it has
//! `pending` and is recorded, not compared. `KIWI_COMPAT_RECORD=<dir>` writes every shot's PNG
//! there (never beside the cards) and prints the hashes.

use serde::Deserialize;

#[derive(Deserialize)]
struct Compat {
    title: Vec<Title>,
}

#[derive(Deserialize)]
struct Title {
    name: String,
    file: String,
    sha1: String,
    size: usize,
    reset: u16,
    /// An input script under tests/inputs.
    input: Option<String>,
    #[serde(default)]
    shot: Vec<Shot>,
}

#[derive(Deserialize)]
struct Shot {
    frame: u32,
    #[serde(default)]
    hash: String,
    pending: Option<String>,
}

fn compat() -> Compat {
    let text = std::fs::read_to_string(kiwi_test::workspace().join("tests/compat.toml")).unwrap();
    toml::from_str(&text).unwrap()
}

#[test]
fn exit_titles() {
    let Some(dir) = kiwi_test::roms_dir() else {
        eprintln!("KIWI_ROMS unset: skipped");
        return;
    };
    let manifest = std::fs::read_to_string(dir.join("MANIFEST")).expect("KIWI_ROMS/MANIFEST");
    let only = std::env::var("KIWI_COMPAT_ONLY").ok();
    let record = std::env::var_os("KIWI_COMPAT_RECORD").map(std::path::PathBuf::from);
    let mut bad = Vec::new();
    for t in compat().title {
        if only.as_deref().is_some_and(|o| o != t.name) {
            continue;
        }
        assert!(
            manifest.lines().any(|l| l.starts_with(&t.sha1) && l.contains(&t.file)),
            "{}: {} / {} not in the MANIFEST",
            t.name,
            t.file,
            t.sha1
        );
        let path = dir.join(&t.file);
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(sha1_smol::Sha1::from(&bytes).digest().to_string(), t.sha1, "{}: sha1", t.name);
        let mut pce = kiwi_test::open(&path).unwrap();
        let card = pce.bus.card.as_ref().unwrap();
        assert_eq!(card.rom.len(), t.size, "{}: size", t.name);
        assert_eq!(card.reset_vector(), t.reset, "{}: reset vector", t.name);
        assert!(!card.info.bit_reversed && !card.info.header, "{}: {:?}", t.name, card.info);
        let script = match &t.input {
            Some(f) => kiwi_test::InputScript::load(&kiwi_test::workspace().join("tests/inputs").join(f)).unwrap(),
            None => kiwi_test::InputScript::default(),
        };
        let last = t.shot.iter().map(|s| s.frame).max().unwrap_or(1);
        kiwi_test::run_with_input(&mut pce, &script, last, |f, p| {
            for s in t.shot.iter().filter(|s| s.frame == f) {
                let hash = format!("{:016x}", kiwi_test::frame_hash(p));
                if let Some(dir) = &record {
                    std::fs::create_dir_all(dir).unwrap();
                    kiwi_test::write_png(p, &dir.join(format!("{}-{f}.png", t.name))).unwrap();
                    eprintln!("{} @{f}: {hash}", t.name);
                } else if s.pending.is_some() {
                    eprintln!("{} @{f}: pending ({hash})", t.name);
                } else if hash != s.hash {
                    bad.push(format!("{} @{f}: {hash}, pinned {}", t.name, s.hash));
                }
            }
        })
        .unwrap();
        eprintln!("{}: loads, reset {:04x}, {} shots", t.name, t.reset, t.shot.len());
    }
    assert!(bad.is_empty(), "checkpoints differ:\n{}", bad.join("\n"));
}

/// Neutopia's File Cabinet in the backup RAM (COMPAT "Backup RAM"): on blank BRAM the game
/// initializes it (the `HUBM` header); after a reboot with that BRAM, opening the cabinet reads it
/// without initializing again.
#[test]
fn neutopia_bram_survives_reboot() {
    let Some(dir) = kiwi_test::roms_dir() else {
        eprintln!("KIWI_ROMS unset: skipped");
        return;
    };
    let path = dir.join("Neutopia (USA).pce");
    let inputs = kiwi_test::workspace().join("tests/inputs");
    let init = kiwi_test::InputScript::load(&inputs.join("neutopia-bram-init.toml")).unwrap();
    let open_cabinet = kiwi_test::InputScript::load(&inputs.join("neutopia-file-cabinet.toml")).unwrap();

    let mut pce = kiwi_test::open(&path).unwrap();
    kiwi_test::run_with_input(&mut pce, &init, 1300, |_, _| {}).unwrap();
    assert!(pce.take_bram_dirty(), "the game wrote the BRAM");
    let bram = pce.bram().to_vec();
    assert_eq!(&bram[..4], b"HUBM", "the File Cabinet's header");

    let mut pce = kiwi_test::open(&path).unwrap();
    pce.load_bram(&bram);
    kiwi_test::run_with_input(&mut pce, &open_cabinet, 1300, |_, _| {}).unwrap();
    // The game's presence probe writes $AA to the first byte and restores it, so the dirty flag
    // is set; the content is what must survive.
    assert_eq!(pce.bram(), &bram[..], "after the reboot the cabinet is read, not initialized again");
}

/// Neutopia's slot save across a reboot (the M5 gate): the scripted walk from power-on on blank
/// BRAM takes the Book of Revival ($0E51 = 1) and saves NEUTOPIA 1 through the sage's File
/// Cabinet; a reboot with that BRAM continues from the slot with the Book still held and the
/// slot's 24-byte record in work RAM at $15E7, where a new game starts without it.
#[test]
fn neutopia_slot_save_continues_after_reboot() {
    let Some(dir) = kiwi_test::roms_dir() else {
        eprintln!("KIWI_ROMS unset: skipped");
        return;
    };
    const BOOK: usize = 0x0E51;
    const RECORD: usize = 0x15E7;
    let path = dir.join("Neutopia (USA).pce");
    let inputs = kiwi_test::workspace().join("tests/inputs");
    let walk = kiwi_test::InputScript::load(&inputs.join("neutopia-slot-save.toml")).unwrap();
    let cont = kiwi_test::InputScript::load(&inputs.join("neutopia-continue.toml")).unwrap();

    let mut pce = kiwi_test::open(&path).unwrap();
    let mut book_at_start = None;
    kiwi_test::run_with_input(&mut pce, &walk, 11000, |f, p| {
        if f == 5400 {
            book_at_start = Some(p.ram()[BOOK]);
        }
    })
    .unwrap();
    assert_eq!(book_at_start, Some(0), "a new game starts without the Book of Revival");
    assert_eq!(pce.ram()[BOOK], 1, "the walk took the Book of Revival");
    let bram = pce.bram().to_vec();
    assert_eq!(&bram[..4], b"HUBM", "the game initialized the File Cabinet");
    let at = bram.windows(9).position(|w| w == b"NEUTOPIA1").expect("the NEUTOPIA 1 slot");
    let record = &bram[at + 10..at + 34];

    let mut pce = kiwi_test::open(&path).unwrap();
    pce.load_bram(&bram);
    kiwi_test::run_with_input(&mut pce, &cont, 2000, |_, _| {}).unwrap();
    assert_eq!(pce.ram()[BOOK], 1, "continued from the slot: the Book of Revival is held");
    assert_eq!(&pce.ram()[RECORD..RECORD + 24], record, "the slot's record was read back");
}
