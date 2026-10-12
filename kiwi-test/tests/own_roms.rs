//! Kiwi's own test ROMs (tests/roms, MIT, committed built in tests/roms/bin): each reaches its
//! main loop and reports through its result block (tests/roms/common/kiwi.inc).

use kiwi_core::card::reverse_bits;
use kiwi_test::{RomResult, own_rom, workspace};

fn rom(name: &str) -> Vec<u8> {
    std::fs::read(own_rom(name)).unwrap_or_else(|e| panic!("{name}.pce: {e} (scripts/build-test-roms.ps1)"))
}

fn run(bytes: &[u8], frames: u32) -> (kiwi_core::Pce, RomResult) {
    let mut pce = kiwi_core::Pce::from_rom(bytes).unwrap();
    for _ in 0..frames {
        pce.run_frame();
    }
    let r = RomResult::read(&pce);
    (pce, r)
}

/// The four hex digits hello.pce's main loop writes into the BAT after "FRAME " (row 14,
/// column 17; tile $100 + ASCII - $20).
fn shown_count(pce: &kiwi_core::Pce) -> u16 {
    let bat = &pce.bus.vdc.vram[14 * 32 + 17..14 * 32 + 21];
    bat.iter().fold(0, |n, &e| {
        let ch = ((e & 0x0FFF) - 0x100 + 0x20) as u8 as char;
        n << 4 | ch.to_digit(16).unwrap_or_else(|| panic!("BAT {e:04x} is not a hex digit")) as u16
    })
}

/// M0 exit: hello.pce reaches its main loop, its VBlank interrupt counts the frames, and the main
/// loop keeps the count on screen.
#[test]
fn hello_reaches_its_main_loop() {
    let (pce, r) = run(&rom("hello"), 120);
    assert!(r.ok(), "{r:?}");
    assert!((117..=120).contains(&r.frames), "VBlank count {} after 120 frames", r.frames);
    let shown = shown_count(&pce);
    assert!(r.frames - shown <= 1, "the main loop shows {shown}, the count is {}", r.frames);
}

/// The same ROM as a raw TurboGrafx-16 dump (every byte bit-reversed) and with a copier header.
#[test]
fn hello_as_a_us_dump_and_with_a_header() {
    let plain = rom("hello");
    let reversed: Vec<u8> = plain.iter().map(|&b| reverse_bits(b)).collect();
    let (pce, r) = run(&reversed, 30);
    assert!(pce.bus.card.as_ref().unwrap().info.bit_reversed);
    assert!(pce.bus.us_region, "a raw TurboGrafx dump defaults to the US region");
    assert!(r.ok(), "{r:?}");

    let mut headed = vec![0u8; 512];
    headed.extend_from_slice(&plain);
    let (pce, r) = run(&headed, 30);
    assert!(pce.bus.card.as_ref().unwrap().info.header);
    assert!(r.ok(), "{r:?}");
}

/// tests/roms/bin/MANIFEST matches the sources and the committed ROMs (rebuild with
/// scripts/build-test-roms.ps1 and commit bin/ after editing tests/roms).
#[test]
fn own_roms_are_current() {
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, root, out);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let root = workspace().join("tests").join("roms");
    let mut all = Vec::new();
    walk(&root, &root, &mut all);
    let in_build = |p: &String| p.starts_with("build/") || p.contains("/build/");
    let mut src: Vec<&String> = all.iter().filter(|p| !p.starts_with("bin/") && !in_build(p)).collect();
    let mut out: Vec<&String> = all.iter().filter(|p| p.starts_with("bin/") && p.ends_with(".pce")).collect();
    src.sort();
    out.sort();
    let line = |p: &String| format!("{}  {p}", sha1_smol::Sha1::from(std::fs::read(root.join(p)).unwrap()).digest());
    let want: Vec<String> = src.into_iter().chain(out).map(line).collect();
    let manifest = std::fs::read_to_string(root.join("bin/MANIFEST")).unwrap();
    let got: Vec<&str> = manifest.lines().collect();
    assert_eq!(got, want, "tests/roms/bin is stale: rebuild with `pwsh -File scripts/build-test-roms.ps1` and commit bin/");
}

/// M1 exit: timer.pce's eight checks of the timer against HB-14 and HB-20 to HB-22 (the period at
/// both speeds, the reload, TIQ and its acknowledge, stop, the interrupt through $FFFA).
#[test]
fn timer_rom_passes() {
    let (pce, r) = run(&rom("timer"), 30);
    let polls = u16::from_le_bytes([pce.ram()[0x20], pce.ram()[0x21]]);
    eprintln!("timer.pce: {r:?}; check 8 took {polls} polls (499 expected)");
    assert!(r.ok(), "{r:?}");
    assert_eq!(r.passed, 8);
}

/// M2: vdc_sprites.pce, five checks of the sprite status bits (H7-4, H7-19).
#[test]
fn vdc_sprites_rom_passes() {
    let (_, r) = run(&rom("vdc_sprites"), 30);
    assert!(r.ok(), "{r:?}");
    assert_eq!(r.passed, 5);
}

/// M2: vdc_bg.pce, seven checks of VRAM access, DMA and the raster interrupt (H7-4 to H7-12).
#[test]
fn vdc_bg_rom_passes() {
    let (_, r) = run(&rom("vdc_bg"), 30);
    assert!(r.ok(), "{r:?}");
    assert_eq!(r.passed, 7);
}
