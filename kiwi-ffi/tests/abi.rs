//! CORE-ABI tests for `fb_kiwi_*` (fruit-basket-ios docs/CORE-ABI.md "Tests each FFI crate
//! ships", v1.0 and v1.1, and Kiwi's extras; docs/ffi-v1.3.md). Only Kiwi's own test ROMs.

use std::ptr::{null, null_mut};

use kiwi_ffi::*;

fn own(name: &str) -> Vec<u8> {
    std::fs::read(kiwi_test::own_rom(name)).unwrap()
}

fn core_of(rom: &[u8]) -> *mut FbCore {
    let mut st = FbStatus::ErrPanic;
    let core = unsafe { fb_kiwi_create(rom.as_ptr(), rom.len(), null(), 0, &mut st) };
    assert_eq!(st, FbStatus::Ok);
    assert!(!core.is_null());
    core
}

fn run(core: *mut FbCore, frames: u32) {
    for _ in 0..frames {
        assert_eq!(unsafe { fb_kiwi_run_frame(core) }, FbStatus::Ok);
    }
}

fn frame(core: *const FbCore) -> (u32, u32, Vec<u8>) {
    let (mut w, mut h) = (0, 0);
    unsafe { fb_kiwi_frame_size(core, &mut w, &mut h) };
    let p = unsafe { fb_kiwi_framebuffer(core) };
    (w, h, unsafe { std::slice::from_raw_parts(p, (w * h * 4) as usize) }.to_vec())
}

fn frame_hash(core: *const FbCore) -> u64 {
    fnv1a(&frame(core).2)
}

fn save(core: *mut FbCore) -> Vec<u8> {
    let (mut p, mut n) = (null_mut(), 0usize);
    assert_eq!(unsafe { fb_kiwi_state_save(core, &mut p, &mut n) }, FbStatus::Ok);
    let v = unsafe { std::slice::from_raw_parts(p, n) }.to_vec();
    unsafe { fb_kiwi_buffer_free(p, n) };
    v
}

fn load(core: *mut FbCore, s: &[u8]) -> FbStatus {
    unsafe { fb_kiwi_state_load(core, s.as_ptr(), s.len()) }
}

fn machine(core: *const FbCore) -> &'static kiwi_core::Pce {
    kiwi_ffi::machine(unsafe { &*core })
}

fn machine_mut(core: *mut FbCore) -> &'static mut kiwi_core::Pce {
    kiwi_ffi::machine_mut(unsafe { &mut *core })
}

fn sram(core: *const FbCore) -> Vec<u8> {
    let mut buf = vec![0u8; 4096];
    let n = unsafe { fb_kiwi_sram_read(core, buf.as_mut_ptr(), buf.len()) };
    buf.truncate(n);
    buf
}

#[test]
fn versions_info_and_display() {
    assert_eq!((fb_kiwi_abi_version(), fb_kiwi_abi_minor()), (1, 3));
    let core = core_of(&own("hello"));
    let i = unsafe { fb_kiwi_info(core) };
    assert_eq!((i.width, i.height, i.fps_num, i.fps_den, i.sample_rate, i.ports), (256, 240, 715_909, 11_921, 48_000, 1));
    let d = unsafe { fb_kiwi_display(core) };
    assert_eq!(
        (d.base_width, d.base_height, d.max_width, d.max_height, d.tv_par_num, d.tv_par_den, d.flags),
        (256, 240, 512, 263, 8, 7, FbDisplayFlags::DisplayVariableSize as u32)
    );
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn garbage_and_null_images_are_refused() {
    let mut st = FbStatus::Ok;
    let junk = [0x5Au8; 100];
    assert!(unsafe { fb_kiwi_create(junk.as_ptr(), junk.len(), null(), 0, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrRom);
    let huge = vec![0u8; 0x300000];
    assert!(unsafe { fb_kiwi_create(huge.as_ptr(), huge.len(), null(), 0, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrRom);
    assert!(unsafe { fb_kiwi_create(null(), 0, null(), 0, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrArg);
    assert!(unsafe { fb_kiwi_create(junk.as_ptr(), junk.len(), null(), 0, null_mut()) }.is_null());
}

/// The ABI golden (docs/ffi-v1.3.md): hello.pce after 60 frames with no input, 256 x 240,
/// FNV-1a 64 of the framebuffer bytes. The same picture as the reviewed screen golden hello @60
/// in tests/golden.toml (xxh3 e86667c9393c4550), checked below.
const GOLDEN: u64 = 0xd43d_374f_f677_d59d;

#[test]
fn hello_runs_to_the_golden() {
    let core = core_of(&own("hello"));
    run(core, 60);
    let (w, h, px) = frame(core);
    assert_eq!((w, h), machine(core).display_size());
    assert_eq!((w, h), (256, 240));
    assert!(px.chunks(4).all(|p| p[3] == 255), "A = 255");
    assert!(px.chunks(4).any(|p| p[..3] != px[..3]), "not one colour");
    assert_eq!(fnv1a(&px), GOLDEN, "hello.pce after 60 frames: {:016x}", fnv1a(&px));
    assert_eq!(kiwi_test::frame_hash(machine(core)), 0xe866_67c9_393c_4550, "the reviewed hello @60");
    // The pointer never moves.
    let p = unsafe { fb_kiwi_framebuffer(core) };
    run(core, 1);
    assert_eq!(unsafe { fb_kiwi_framebuffer(core) }, p);
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn audio_is_48_khz_paced_by_the_master_clock() {
    let core = core_of(&own("psg"));
    let mut buf = vec![0i16; 2 * 9600];
    let mut made = 0;
    let mut loud = false;
    for _ in 0..120 {
        run(core, 1);
        let n = unsafe { fb_kiwi_audio_read(core, buf.as_mut_ptr(), 9600) };
        loud |= buf[..2 * n].iter().any(|&s| s != 0);
        made += n;
    }
    let master = machine(core).bus.master;
    assert_eq!(made as u64, master * 48_000 / kiwi_core::bus::MASTER_HZ as u64);
    let want = 48_000.0 * 120.0 * 11_921.0 / 715_909.0;
    assert!((made as f64 - want).abs() / want < 0.02, "{made} vs {want}: 48000 a second within 2%");
    assert!(loud, "psg.pce makes sound");
    // The ring keeps 200 ms.
    run(core, 60);
    assert_eq!(unsafe { fb_kiwi_audio_read(core, buf.as_mut_ptr(), 9600) }, 9600);
    assert_eq!(unsafe { fb_kiwi_audio_read(core, buf.as_mut_ptr(), 9600) }, 0, "older frames were dropped");
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn frame_size_follows_the_dot_clock() {
    let core = core_of(&own("hello"));
    run(core, 10);
    let p = unsafe { fb_kiwi_framebuffer(core) };
    assert_eq!((frame(core).0, frame(core).1), (256, 240));
    for (cr, w) in [(1u8, 341u32), (2, 512), (0, 256)] {
        machine_mut(core).bus.vce.cr = cr;
        let (mut fw, mut fh) = (0, 0);
        unsafe { fb_kiwi_frame_size(core, &mut fw, &mut fh) };
        assert_ne!(fw, w, "changes only on run_frame");
        run(core, 1);
        unsafe { fb_kiwi_frame_size(core, &mut fw, &mut fh) };
        assert_eq!((fw, fh), (w, 240), "CR {cr}");
        assert_eq!(unsafe { fb_kiwi_framebuffer(core) }, p);
    }
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn buttons_region_and_pad_reach_the_machine() {
    let core = core_of(&own("hello"));
    assert!(machine(core).bus.us_region, "a TurboGrafx-16 by default");
    assert!(!machine(core).bus.six_button, "the 2-button pad by default");
    unsafe { fb_kiwi_set_input(core, 0, 0xFFFF_F0F1) };
    assert_eq!(machine(core).bus.buttons, 0x0F1, "bits 0-11 only");
    unsafe { fb_kiwi_set_input(core, 1, 0x3) };
    assert_eq!(machine(core).bus.buttons, 0x0F1, "port 1 is ignored");
    unsafe { fb_kiwi_set_region(core, false) };
    assert!(!machine(core).bus.us_region);
    unsafe { fb_kiwi_set_six_button(core, true) };
    assert!(machine(core).bus.six_button);
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn host_inputs_survive_reset_and_state_load() {
    let core = core_of(&own("hello"));
    run(core, 5);
    let s = save(core);
    unsafe {
        fb_kiwi_set_input(core, 0, 0x401);
        fb_kiwi_set_region(core, false);
        fb_kiwi_set_six_button(core, true);
    }
    let check = |what: &str| {
        let b = &machine(core).bus;
        assert_eq!((b.buttons, b.us_region, b.six_button), (0x401, false, true), "{what}");
    };
    assert_eq!(load(core, &s), FbStatus::Ok);
    check("after a state load");
    assert_eq!(unsafe { fb_kiwi_reset(core) }, FbStatus::Ok);
    assert_eq!(machine(core).frame, 0, "a power cycle");
    check("after a reset");
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn reset_boots_the_card_again() {
    let core = core_of(&own("hello"));
    run(core, 60);
    let want = frame_hash(core);
    assert_eq!(unsafe { fb_kiwi_reset(core) }, FbStatus::Ok);
    run(core, 60);
    assert_eq!(frame_hash(core), want, "the same boot again");
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn state_round_trip() {
    let core = core_of(&own("hello"));
    run(core, 60);
    let s = save(core);
    assert_eq!(&s[..4], b"KIWI");
    run(core, 60);
    let want = frame_hash(core);
    assert_eq!(load(core, &s), FbStatus::Ok);
    run(core, 60);
    assert_eq!(frame_hash(core), want);
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn foreign_and_garbage_states_change_nothing() {
    let core = core_of(&own("hello"));
    run(core, 30);
    let mine = save(core);
    let hash = frame_hash(core);
    let other = core_of(&own("timer"));
    run(other, 30);
    assert_eq!(load(core, &save(other)), FbStatus::ErrState, "another card's state");
    let mut v2 = mine.clone();
    v2[4] ^= 0xFF;
    assert_eq!(load(core, &v2), FbStatus::ErrState, "another version");
    assert_eq!(load(core, &[0x42; 4096]), FbStatus::ErrState);
    assert_eq!(load(core, &mine[..mine.len() / 2]), FbStatus::ErrState, "truncated");
    assert_eq!(unsafe { fb_kiwi_state_load(core, null(), 0) }, FbStatus::ErrArg);
    assert_eq!(frame_hash(core), hash, "nothing changed");
    assert_eq!(machine(core).frame, 30);
    unsafe { fb_kiwi_destroy(core) };
    unsafe { fb_kiwi_destroy(other) };
}

#[test]
fn the_backup_ram_is_the_battery_save() {
    let core = core_of(&own("hello"));
    assert_eq!(unsafe { fb_kiwi_sram_size(core) }, 2048);
    let img: Vec<u8> = (0..2048).map(|i| (i * 7) as u8).collect();
    assert_eq!(unsafe { fb_kiwi_sram_write(core, img.as_ptr(), 2047) }, FbStatus::ErrSave);
    assert_eq!(unsafe { fb_kiwi_sram_write(core, null(), 2048) }, FbStatus::ErrArg);
    assert_eq!(unsafe { fb_kiwi_sram_write(core, img.as_ptr(), img.len()) }, FbStatus::Ok);
    assert!(!unsafe { fb_kiwi_sram_dirty(core) });
    run(core, 2);
    assert!(!unsafe { fb_kiwi_sram_dirty(core) }, "hello never writes it");
    assert_eq!(sram(core), img);
    // A game write (as through the $1807 unlock) shows as dirty until the app reads it.
    let m = machine_mut(core);
    m.bus.bram[9] ^= 0xFF;
    m.bus.bram_dirty = true;
    run(core, 1);
    assert!(unsafe { fb_kiwi_sram_dirty(core) });
    let now = sram(core);
    assert_eq!(now[9], img[9] ^ 0xFF);
    assert!(!unsafe { fb_kiwi_sram_dirty(core) });
    // States never roll it back, and a reset keeps it.
    let s = save(core);
    machine_mut(core).bus.bram[10] ^= 0xFF;
    assert_eq!(load(core, &s), FbStatus::Ok);
    assert_eq!(sram(core)[10], img[10] ^ 0xFF, "the save made after the state survives");
    assert_eq!(unsafe { fb_kiwi_reset(core) }, FbStatus::Ok);
    assert_eq!(sram(core)[10], img[10] ^ 0xFF, "and a reset keeps it");
    unsafe { fb_kiwi_destroy(core) };
}

#[test]
fn null_cores_are_safe() {
    let n = null_mut::<FbCore>();
    let mut buf = [0u8; 16];
    let mut ibuf = [0i16; 4];
    let (mut w, mut h) = (7, 7);
    let (mut p, mut l) = (null_mut(), 0usize);
    unsafe {
        assert_eq!(fb_kiwi_info(n), FbInfo::default());
        assert_eq!(fb_kiwi_display(n), FbDisplay::default());
        fb_kiwi_frame_size(n, &mut w, &mut h);
        assert_eq!((w, h), (0, 0));
        fb_kiwi_frame_size(n, null_mut(), null_mut());
        assert_eq!(fb_kiwi_reset(n), FbStatus::ErrArg);
        assert_eq!(fb_kiwi_run_frame(n), FbStatus::ErrArg);
        assert!(fb_kiwi_framebuffer(n).is_null());
        assert_eq!(fb_kiwi_audio_read(n, ibuf.as_mut_ptr(), 2), 0);
        fb_kiwi_set_input(n, 0, 1);
        fb_kiwi_set_region(n, false);
        fb_kiwi_set_six_button(n, true);
        assert_eq!(fb_kiwi_sram_size(n), 0);
        assert_eq!(fb_kiwi_sram_read(n, buf.as_mut_ptr(), buf.len()), 0);
        assert_eq!(fb_kiwi_sram_write(n, buf.as_ptr(), buf.len()), FbStatus::ErrArg);
        assert!(!fb_kiwi_sram_dirty(n));
        assert_eq!(fb_kiwi_state_save(n, &mut p, &mut l), FbStatus::ErrArg);
        assert_eq!(fb_kiwi_state_load(n, buf.as_ptr(), buf.len()), FbStatus::ErrArg);
        fb_kiwi_buffer_free(null_mut(), 0);
        fb_kiwi_destroy(n);
    }
    // A live core with NULL buffers.
    let core = core_of(&own("hello"));
    unsafe {
        assert_eq!(fb_kiwi_audio_read(core, null_mut(), 10), 0);
        assert_eq!(fb_kiwi_sram_read(core, null_mut(), 10), 0);
        assert_eq!(fb_kiwi_state_save(core, null_mut(), &mut l), FbStatus::ErrArg);
        assert_eq!(fb_kiwi_state_load(core, null(), 3), FbStatus::ErrArg);
        fb_kiwi_destroy(core);
    }
}
