//! The headless runner end to end: `kiwi --headless --frames N --dump out.png hello.pce` exits 0,
//! prints a 16-digit frame hash (kiwi-test's, the golden's) and writes the picture at its own
//! size; `--bench` prints its one line; a broken image exits 2.

use std::process::Command;

const HELLO: &[u8] = include_bytes!("../../tests/roms/bin/hello.pce");

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("kiwi-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn headless_dumps_the_picture_and_prints_the_golden_hash() {
    let dir = scratch("headless");
    let card = dir.join("hello.pce");
    std::fs::write(&card, HELLO).unwrap();
    let png = dir.join("out.png");
    let out =
        Command::new(env!("CARGO_BIN_EXE_kiwi")).args(["--headless", "--frames", "60", "--dump"]).arg(&png).arg(&card).output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.trim(), "e86667c9393c4550", "hello @60, tests/golden.toml");
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&png).unwrap()));
    let info = dec.read_info().unwrap();
    assert_eq!((info.info().width, info.info().height), (256, 240));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn bench_prints_one_line() {
    let dir = scratch("bench");
    let card = dir.join("hello.pce");
    std::fs::write(&card, HELLO).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kiwi")).args(["--bench", "90", "--no-audio"]).arg(&card).output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let line = String::from_utf8(out.stdout).unwrap();
    assert!(line.starts_with("bench \"hello\" frames=90 fps=") && line.contains(" p99=") && line.contains(" hash="), "{line}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn bad_image_exits_2() {
    let dir = scratch("badrom");
    let bad = dir.join("short.pce");
    std::fs::write(&bad, [0u8; 16]).unwrap();
    let st = Command::new(env!("CARGO_BIN_EXE_kiwi")).arg("--headless").arg(&bad).status().unwrap();
    assert_eq!(st.code(), Some(2));
    std::fs::remove_dir_all(&dir).ok();
}
