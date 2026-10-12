//! The exit titles (tests/compat.toml) from `KIWI_ROMS`: each file's sha1 against the folder's
//! MANIFEST and the pin, then what the loader finds. Skips when `KIWI_ROMS` is unset (the cards
//! are your own; never required). `KIWI_COMPAT_ONLY=name` runs one title.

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
}

fn compat() -> Compat {
    let text = std::fs::read_to_string(kiwi_test::workspace().join("tests/compat.toml")).unwrap();
    toml::from_str(&text).unwrap()
}

#[test]
fn exit_titles_load() {
    let Some(dir) = kiwi_test::roms_dir() else {
        eprintln!("KIWI_ROMS unset: skipped");
        return;
    };
    let manifest = std::fs::read_to_string(dir.join("MANIFEST")).expect("KIWI_ROMS/MANIFEST");
    let only = std::env::var("KIWI_COMPAT_ONLY").ok();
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
        pce.run_frame();
        eprintln!("{}: loads, reset {:04x}", t.name, t.reset);
    }
}
