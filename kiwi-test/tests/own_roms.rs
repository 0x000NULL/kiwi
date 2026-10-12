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

/// M4: psg.pce plays a sequence of segments (its header lists them) and marks each in SEG ($20).
/// The sound of each, by segment, against the PSG manual.
#[test]
fn psg_rom_sounds_like_the_manual() {
    let mut pce = kiwi_core::Pce::from_rom(&rom("psg")).unwrap();
    let mut segs: Vec<Vec<[i16; 2]>> = vec![Vec::new(); 9];
    let mut buf = Vec::new();
    let mut last = 0usize;
    for _ in 0..400 {
        pce.run_frame();
        buf.clear();
        pce.drain_audio(&mut buf);
        let seg = pce.ram()[0x20] as usize;
        // a frame whose segment changed holds both: count it for neither
        if seg == last && seg < segs.len() {
            segs[seg].extend_from_slice(&buf);
        }
        last = seg;
    }
    let r = RomResult::read(&pce);
    assert!(r.ok(), "{r:?}");
    let rate = kiwi_core::psg::SAMPLE_RATE as f64;
    let left = |s: &[[i16; 2]]| s.iter().map(|x| x[0]).collect::<Vec<_>>();
    let right = |s: &[[i16; 2]]| s.iter().map(|x| x[1]).collect::<Vec<_>>();
    // cycles per second from rising zero crossings
    let freq = |v: &[i16]| v.windows(2).filter(|w| w[0] <= 0 && w[1] > 0).count() as f64 * rate / v.len() as f64;
    for (n, s) in segs.iter().enumerate().skip(1).take(7) {
        assert!(s.len() > 20_000, "segment {n}: {} samples", s.len());
    }

    let f1 = freq(&left(&segs[1]));
    assert!((f1 - 440.45).abs() < 4.0, "1: {f1} Hz, A4 is 440.45");
    assert_eq!(left(&segs[1]), right(&segs[1]), "1: full balance, both sides alike");
    assert!(segs[1].iter().map(|x| x[0].abs()).max().unwrap() > 4000);
    assert!(segs[2].iter().all(|x| *x == [0, 0]), "2: R1 = 0 is silence");
    let f3 = freq(&left(&segs[3]));
    assert!((f3 - 220.2).abs() < 3.0, "3: {f3} Hz, A3");
    assert!(right(&segs[3]).iter().all(|&v| v == 0), "3: RAL 0, the right side silent");
    assert!(segs[4].iter().all(|x| x[0] > 0) && segs[5].iter().all(|x| x[0] < 0), "4, 5: DDA holds $1F, then $00");
    let distinct: std::collections::HashSet<i16> = left(&segs[6]).into_iter().collect();
    assert!(distinct.len() > 2 && freq(&left(&segs[6])) > 50.0, "6: noise");
    // 7: the LFO bends channel 1: its pitch over 20 ms windows spreads around A4
    let l7 = left(&segs[7]);
    let pitches: Vec<f64> = l7.chunks(882).filter(|c| c.len() == 882).map(freq).collect();
    let (lo, hi) = pitches.iter().fold((f64::MAX, 0f64), |(a, b), &p| (a.min(p), b.max(p)));
    assert!(hi - lo > 60.0 && lo < 440.0 && hi > 440.0, "7: {lo}..{hi} Hz");
    let l1 = left(&segs[1]);
    let p1: Vec<f64> = l1.chunks(882).filter(|c| c.len() == 882).map(freq).collect();
    let spread1 = p1.iter().fold(0f64, |m, &p| m.max(p)) - p1.iter().fold(f64::MAX, |m, &p| m.min(p));
    assert!(spread1 < 60.0, "1 is steady: {spread1}");
}
