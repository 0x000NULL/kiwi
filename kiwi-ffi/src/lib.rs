//! Kiwi's C ABI for the Fruit Basket mobile apps: `fb_kiwi_*`, as specified by fruit-basket-ios
//! `docs/CORE-ABI.md`: all of v1.0 and v1.1, nothing of v1.2 (one screen, no touch, no lid) and
//! none of v1.3's PlayStation calls, plus two Kiwi extras (the region and the Avenue Pad 6).
//! The mapping is `docs/ffi-v1.3.md`. This crate is an rlib; each app's one native library links
//! it. Never add frontend dependencies here: it must build for aarch64-apple-ios(-sim) and
//! aarch64-linux-android.
//!
//! Every function accepts a NULL core and returns an error or zero. No panic crosses the
//! boundary: each body runs under `catch_unwind`, and a panic poisons the core, so every later
//! call returns `FB_ERR_PANIC` or zero until `fb_kiwi_destroy`.
//!
//! The frame is the VCE's picture: the dot clock's width (256, 341 or 512) by the display lines
//! of the last frame, converted here once per frame into a 512 x 263 RGBA buffer whose pointer
//! never moves, tightly packed at its current size. Every dot clock spans the same TV picture, so
//! the app draws every frame into the base 256 x 240 rectangle (v1.1's rule) and the TV option's
//! pixel aspect is 8/7.
//!
//! Sound: the PSG's 44.1 kHz output, resampled to 48 kHz (Catmull-Rom; the PSG is synced to the
//! end of every frame, so two input samples of latency suffice) and paced by the master clock:
//! 48000 stereo frames per emulated second.
//!
//! # Safety
//!
//! The functions are `unsafe` because they take raw pointers. Every pointer must be NULL or valid
//! for the documented length for the duration of the call; a core must come from `fb_kiwi_create`,
//! not yet destroyed, and be used from one thread at a time. A state buffer goes back through
//! `fb_kiwi_buffer_free` with the length it was returned with.

#![allow(clippy::missing_safety_doc)] // the shared contract above covers every function

use std::cell::Cell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};

use kiwi_core::Pce;
use kiwi_core::bus::{BRAM_SIZE, LINE_CLOCKS, MASTER_HZ, MAX_LINES};
use kiwi_core::psg;

pub const ABI_VERSION: u32 = 1;
/// The minor CORE-ABI version (the revision Kiwi was mapped against; see the crate docs).
pub const ABI_MINOR: u32 = 3;
/// The core's version string, for the apps' about screens.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What `fb_kiwi_audio_read` produces.
pub const SAMPLE_RATE: u32 = 48_000;
/// Input samples the resampler lags the PSG by: Catmull-Rom's two ahead.
const RESAMPLE_DELAY: u64 = 2;
/// The audio ring keeps at most this many stereo frames (200 ms); older ones are dropped.
pub const AUDIO_CAP: usize = SAMPLE_RATE as usize / 5;
/// The largest frame: the 512-dot clock by a whole frame's lines.
pub const MAX_WIDTH: u32 = kiwi_core::bus::MAX_WIDTH as u32;
pub const MAX_HEIGHT: u32 = MAX_LINES as u32;
/// The largest picture the core can hand over: 512 x 263 RGBA.
pub const MAX_FRAME_BYTES: usize = (MAX_WIDTH * MAX_HEIGHT * 4) as usize;
/// The base picture the app scales: 256 dots by 240 lines.
pub const BASE_WIDTH: u32 = 256;
pub const BASE_HEIGHT: u32 = kiwi_core::DEFAULT_LINES;
/// The TV option's pixel aspect at the base dot clock (5.37 MHz: 8/7; COMPAT "Picture shape").
pub const TV_PAR: (u32, u32) = (8, 7);
/// The master clock over 262 lines of 1365 clocks, reduced (about 60.054 Hz).
pub const FPS: (u32, u32) = (715_909, 11_921);
/// The backup RAM: 2 KB, always present.
pub const SRAM_BYTES: usize = BRAM_SIZE;
/// Kiwi's state format: magic, version, the card's identity, then the machine.
pub const STATE_MAGIC: [u8; 4] = *b"KIWI";
/// Raise whenever the machine's serialized layout changes (kiwi-core states carry no version).
pub const STATE_VERSION: u32 = 1;
/// The CORE-ABI mask bits Kiwi reads: I II SELECT RUN, the D-pad, and VI V III IV on R L X Y.
pub const MASK_BITS: u32 = 0xFFF;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FbStatus {
    Ok = 0,
    ErrArg = 1,
    ErrRom = 2,
    ErrBios = 3,
    ErrState = 4,
    ErrSave = 5,
    ErrPanic = 6,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FbInfo {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub sample_rate: u32,
    pub ports: u32,
}

/// CORE-ABI v1.1 `FbDisplayFlags`, unchanged (fbcore's `assert_v1_1_types!`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FbDisplayFlags {
    DisplayVariableSize = 1 << 0,
}

/// CORE-ABI v1.1 `FbDisplay`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FbDisplay {
    pub base_width: u32,
    pub base_height: u32,
    pub max_width: u32,
    pub max_height: u32,
    pub tv_par_num: u32,
    pub tv_par_den: u32,
    pub flags: u32,
}

/// FNV-1a 64: the card's identity in a state, and the ABI golden's hash.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// One emulated PC Engine behind an opaque `FbCore*`.
pub struct FbCore {
    pce: Pce,
    poisoned: Cell<bool>,
    /// The card's identity: FNV-1a of the image as loaded (header stripped, bit order fixed).
    card_id: u64,
    /// RGBA8888, allocated once at 512 x 263; the frame at `frame` size, tightly packed.
    rgba: Vec<u8>,
    scratch: Vec<u8>,
    frame: (u32, u32),
    audio: VecDeque<[i16; 2]>,
    /// 48 kHz frames made since power-on.
    made: u64,
    /// The PSG's 44.1 kHz frames still needed by the resampler; `in_base` is the index of the
    /// first (PSG samples since power-on).
    input: VecDeque<[i16; 2]>,
    in_base: u64,
    chunk: Vec<[i16; 2]>,
    /// The game wrote the backup RAM since the app last read it.
    sram_dirty: Cell<bool>,
    // Host inputs, re-applied after reset and state load.
    mask: u32,
    us_region: bool,
    six_button: bool,
}

impl FbCore {
    fn new(pce: Pce) -> FbCore {
        let card_id = pce.bus.card.as_ref().map_or(0, |c| fnv1a(&c.rom));
        let mut core = FbCore {
            pce,
            poisoned: Cell::new(false),
            card_id,
            rgba: vec![0; MAX_FRAME_BYTES],
            scratch: Vec::with_capacity(MAX_FRAME_BYTES),
            frame: (0, 0),
            audio: VecDeque::with_capacity(AUDIO_CAP),
            made: 0,
            input: VecDeque::with_capacity(4096),
            in_base: 0,
            chunk: Vec::with_capacity(2048),
            sram_dirty: Cell::new(false),
            mask: 0,
            us_region: true,
            six_button: false,
        };
        core.apply_host_inputs();
        core.convert_frame();
        core
    }

    /// Hands the app's buttons, region and pad to the machine.
    fn apply_host_inputs(&mut self) {
        self.pce.set_buttons((self.mask & MASK_BITS) as u16);
        self.pce.set_us_region(self.us_region);
        self.pce.bus.six_button = self.six_button;
    }

    /// Power cycle: a fresh machine with the same card, keeping the backup RAM and the host inputs.
    fn reset(&mut self) {
        let Some(card) = self.pce.bus.card.clone() else { return };
        let bram = self.pce.bram().to_vec();
        self.pce = Pce::new(card);
        self.pce.load_bram(&bram);
        self.restart_audio();
        self.apply_host_inputs();
        self.convert_frame();
    }

    /// Audio queued so far belongs to the old timeline: start again from the machine's clock.
    fn restart_audio(&mut self) {
        self.audio.clear();
        self.made = self.pce.bus.master * SAMPLE_RATE as u64 / MASTER_HZ as u64;
        self.input.clear();
        self.in_base = self.pce.bus.psg.samples();
    }

    fn state_save(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(96 << 10);
        out.extend_from_slice(&STATE_MAGIC);
        out.extend_from_slice(&STATE_VERSION.to_le_bytes());
        out.extend_from_slice(&self.card_id.to_le_bytes());
        out.extend_from_slice(&self.pce.save_state());
        out
    }

    /// A state holds the machine. The live backup RAM stays (loading a state never rolls a save
    /// back), and so do the host inputs.
    fn load_state(&mut self, data: &[u8]) -> FbStatus {
        let Some(machine) = parse_state(data, self.card_id) else { return FbStatus::ErrState };
        let bram = self.pce.bram().to_vec();
        if self.pce.load_state(machine).is_err() {
            return FbStatus::ErrState;
        }
        self.pce.load_bram(&bram);
        self.restart_audio();
        self.apply_host_inputs();
        self.convert_frame();
        FbStatus::Ok
    }

    fn convert_frame(&mut self) {
        let (w, h) = self.pce.display_size();
        let (w, h) = (w.min(MAX_WIDTH), h.min(MAX_HEIGHT));
        self.pce.display_rgba(&mut self.scratch);
        let n = (w * h * 4) as usize;
        self.rgba[..n].copy_from_slice(&self.scratch[..n]);
        self.frame = (w, h);
    }

    fn run_frame(&mut self) {
        self.pce.run_frame();
        if self.pce.take_bram_dirty() {
            self.sram_dirty.set(true);
        }
        self.pce.drain_audio(&mut self.chunk);
        self.input.extend(self.chunk.drain(..));
        let target = self.pce.bus.master * SAMPLE_RATE as u64 / MASTER_HZ as u64;
        while self.made < target {
            let f = self.resample(self.made);
            self.audio.push_back(f);
            self.made += 1;
        }
        // Keep the four inputs the next output can use.
        let keep_from = (self.made * 147 / 160).saturating_sub(RESAMPLE_DELAY + 1);
        while self.in_base < keep_from && !self.input.is_empty() {
            self.input.pop_front();
            self.in_base += 1;
        }
        let excess = self.audio.len().saturating_sub(AUDIO_CAP);
        self.audio.drain(..excess);
        self.convert_frame();
    }

    /// 48 kHz frame `k`: at input time k * 147/160 (44100/48000), `RESAMPLE_DELAY` samples late
    /// so its four neighbours have all been made.
    fn resample(&self, k: u64) -> [i16; 2] {
        const T: i64 = 160;
        let pos = k * 147;
        let p = (pos / 160) as i64;
        let t = (pos % 160) as i64;
        let at = |i: i64| -> [i16; 2] {
            let j = i - self.in_base as i64;
            if j < 0 { [0, 0] } else { self.input.get(j as usize).copied().unwrap_or([0, 0]) }
        };
        let d = RESAMPLE_DELAY as i64;
        let (x0, x1, x2, x3) = (at(p - d - 1), at(p - d), at(p - d + 1), at(p - d + 2));
        let mut out = [0i16; 2];
        for c in 0..2 {
            let (a, b, d, e) = (x0[c] as i64, x1[c] as i64, x2[c] as i64, x3[c] as i64);
            let poly = (d - a) * T * T + t * ((2 * a - 5 * b + 4 * d - e) * T + t * (3 * (b - d) + e - a));
            out[c] = (b + t * poly / (2 * T * T * T)).clamp(-0x8000, 0x7FFF) as i16;
        }
        out
    }
}

const _: () = assert!(psg::SAMPLE_RATE == 44_100, "the resampler's 147/160 is 44100/48000");
const _: () = assert!(LINE_CLOCKS * 262 == 357_630 && MASTER_HZ as u64 * 11_921 == 715_909 * 357_630);

/// Splits a state into its machine bytes, if its magic, version and card match.
fn parse_state(data: &[u8], card_id: u64) -> Option<&[u8]> {
    fn take(d: &[u8], n: usize) -> Option<(&[u8], &[u8])> {
        (d.len() >= n).then(|| d.split_at(n))
    }
    let (magic, rest) = take(data, 4)?;
    let (version, rest) = take(rest, 4)?;
    let (id, machine) = take(rest, 8)?;
    let ok = magic == STATE_MAGIC
        && u32::from_le_bytes(version.try_into().ok()?) == STATE_VERSION
        && u64::from_le_bytes(id.try_into().ok()?) == card_id;
    ok.then_some(machine)
}

/// The machine behind a core, for this crate's tests (not part of the C ABI).
#[doc(hidden)]
pub fn machine(core: &FbCore) -> &Pce {
    &core.pce
}

/// The machine behind a core, mutable, for this crate's tests (not part of the C ABI).
#[doc(hidden)]
pub fn machine_mut(core: &mut FbCore) -> &mut Pce {
    &mut core.pce
}

/// Run `f` on a live core: `dead` for NULL or a poisoned core, and on a panic (which poisons it).
unsafe fn with_ref<T>(core: *const FbCore, dead: T, f: impl FnOnce(&FbCore) -> T) -> T {
    let Some(c) = (unsafe { core.as_ref() }) else { return dead };
    if c.poisoned.get() {
        return dead;
    }
    match catch_unwind(AssertUnwindSafe(|| f(c))) {
        Ok(v) => v,
        Err(_) => {
            c.poisoned.set(true);
            dead
        }
    }
}

unsafe fn with_mut<T>(core: *mut FbCore, dead: T, f: impl FnOnce(&mut FbCore) -> T) -> T {
    let Some(c) = (unsafe { core.as_mut() }) else { return dead };
    if c.poisoned.get() {
        return dead;
    }
    match catch_unwind(AssertUnwindSafe(|| f(&mut *c))) {
        Ok(v) => v,
        Err(_) => {
            c.poisoned.set(true);
            dead
        }
    }
}

/// The status for a call on `core` that cannot run: NULL is a bad argument, poisoned a panic.
unsafe fn dead_status(core: *const FbCore) -> FbStatus {
    if core.is_null() { FbStatus::ErrArg } else { FbStatus::ErrPanic }
}

/// The status for a bad argument: `FB_ERR_ARG`, or `FB_ERR_PANIC` if the core is poisoned.
unsafe fn bad_arg(core: *const FbCore) -> FbStatus {
    match unsafe { core.as_ref() } {
        Some(c) if c.poisoned.get() => FbStatus::ErrPanic,
        _ => FbStatus::ErrArg,
    }
}

unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> Option<&'a [u8]> {
    if ptr.is_null() || len == 0 { None } else { Some(unsafe { std::slice::from_raw_parts(ptr, len) }) }
}

fn give(core: Option<FbCore>, status: FbStatus, out: *mut FbStatus) -> *mut FbCore {
    let (ptr, status) = match core {
        Some(c) => (Box::into_raw(Box::new(c)), FbStatus::Ok),
        None => (std::ptr::null_mut(), status),
    };
    if let Some(out) = unsafe { out.as_mut() } {
        *out = status;
    }
    ptr
}

#[unsafe(no_mangle)]
pub extern "C" fn fb_kiwi_abi_version() -> u32 {
    ABI_VERSION
}

/// v1.1+: 3.
#[unsafe(no_mangle)]
pub extern "C" fn fb_kiwi_abi_minor() -> u32 {
    ABI_MINOR
}

/// Create a core from a HuCard image in memory (`.pce`: a 512-byte copier header is stripped, a
/// raw TurboGrafx dump is turned around). `bios` is ignored (HuCards need none); pass NULL/0. An
/// empty image, one over 2.5 MB or one that is not whole 8 KB banks is `FB_ERR_ROM`. The core
/// starts as a TurboGrafx-16 (US) with the 2-button pad; see `fb_kiwi_set_region` and
/// `fb_kiwi_set_six_button`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_create(
    rom: *const u8,
    rom_len: usize,
    _bios: *const u8,
    _bios_len: usize,
    out: *mut FbStatus,
) -> *mut FbCore {
    let Some(rom) = (unsafe { bytes(rom, rom_len) }) else { return give(None, FbStatus::ErrArg, out) };
    let core = catch_unwind(|| Pce::from_rom(rom).ok().map(FbCore::new));
    give(core.ok().flatten(), FbStatus::ErrRom, out)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_destroy(core: *mut FbCore) {
    if !core.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(core) })));
    }
}

/// 256 x 240 (the base picture), 715909/11921 fps (about 60.054 Hz), 48 kHz, one port.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_info(core: *const FbCore) -> FbInfo {
    unsafe {
        with_ref(core, FbInfo::default(), |_| FbInfo {
            width: BASE_WIDTH,
            height: BASE_HEIGHT,
            fps_num: FPS.0,
            fps_den: FPS.1,
            sample_rate: SAMPLE_RATE,
            ports: 1,
        })
    }
}

/// v1.1. Constant: base 256 x 240, max 512 x 263, TV pixel aspect 8/7, variable size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_display(core: *const FbCore) -> FbDisplay {
    unsafe {
        with_ref(core, FbDisplay::default(), |_| FbDisplay {
            base_width: BASE_WIDTH,
            base_height: BASE_HEIGHT,
            max_width: MAX_WIDTH,
            max_height: MAX_HEIGHT,
            tv_par_num: TV_PAR.0,
            tv_par_den: TV_PAR.1,
            flags: FbDisplayFlags::DisplayVariableSize as u32,
        })
    }
}

/// v1.1. The frame `fb_kiwi_framebuffer` holds now: 256, 341 or 512 wide (the dot clock) by the
/// last frame's display lines. A NULL or poisoned core writes 0 x 0. NULL pointers are skipped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_frame_size(core: *const FbCore, width: *mut u32, height: *mut u32) {
    let (w, h) = unsafe { with_ref(core, (0, 0), |c| c.frame) };
    if let Some(p) = unsafe { width.as_mut() } {
        *p = w;
    }
    if let Some(p) = unsafe { height.as_mut() } {
        *p = h;
    }
}

/// Power cycle. The backup RAM, the buttons, the region and the pad stay as they were.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_reset(core: *mut FbCore) -> FbStatus {
    let dead = unsafe { dead_status(core) };
    unsafe {
        with_mut(core, dead, |c| {
            c.reset();
            FbStatus::Ok
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_run_frame(core: *mut FbCore) -> FbStatus {
    let dead = unsafe { dead_status(core) };
    unsafe {
        with_mut(core, dead, |c| {
            c.run_frame();
            FbStatus::Ok
        })
    }
}

/// The frame, RGBA8888, `frame_size` pixels, row stride width * 4. The pointer is the same for
/// the core's lifetime (a 512 x 263 buffer).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_framebuffer(core: *const FbCore) -> *const u8 {
    unsafe { with_ref(core, std::ptr::null(), |c| c.rgba.as_ptr()) }
}

/// Stereo frames at 48 kHz, interleaved L, R.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_audio_read(core: *mut FbCore, out: *mut i16, max_frames: usize) -> usize {
    if out.is_null() || max_frames == 0 {
        return 0;
    }
    unsafe {
        with_mut(core, 0, |c| {
            let n = max_frames.min(c.audio.len());
            let dst = std::slice::from_raw_parts_mut(out.cast::<[i16; 2]>(), n);
            for (d, s) in dst.iter_mut().zip(c.audio.drain(..n)) {
                *d = s;
            }
            n
        })
    }
}

/// Port 0: bit 0 A = I, 1 B = II, 2 Select, 3 Start = RUN, 4-7 the D-pad, and for the Avenue
/// Pad 6 bit 8 R = VI, 9 L = V, 10 X = III, 11 Y = IV. Other ports and bits are ignored. A host
/// input: kept across reset and state load.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_set_input(core: *mut FbCore, port: u32, mask: u32) {
    if port != 0 {
        return;
    }
    unsafe {
        with_mut(core, (), |c| {
            c.mask = mask;
            c.apply_host_inputs();
        })
    }
}

/// Kiwi. Port $1000 bit 6: true for a TurboGrafx-16 (US, the default), false for a PC Engine
/// (Japan). US cards check it and lock out on a PC Engine (COMPAT "Region"); the app takes it from
/// the file name ("(USA)", "(Japan)") as the desktop frontend does. A host input: kept across
/// reset and state load; takes effect at once (games read it at boot, so set it before the first
/// frame or reset after).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_set_region(core: *mut FbCore, us: bool) {
    unsafe {
        with_mut(core, (), |c| {
            c.us_region = us;
            c.apply_host_inputs();
        })
    }
}

/// Kiwi. Plugs the Avenue Pad 6 (true) or the 2-button pad (false, the default) into port 0
/// (COMPAT "Avenue Pad 6"): III-VI read from mask bits 10, 11, 9, 8. Games not made for it can
/// misread it, so it is a per-game choice. A host input: kept across reset and state load.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_set_six_button(core: *mut FbCore, on: bool) {
    unsafe {
        with_mut(core, (), |c| {
            c.six_button = on;
            c.apply_host_inputs();
        })
    }
}

/// The backup RAM: 2048 bytes, always present (the Tennokoe 2 / TurboBooster Plus / CD unit's).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_sram_size(core: *const FbCore) -> usize {
    unsafe { with_ref(core, 0, |_| SRAM_BYTES) }
}

/// Copies the backup RAM (up to `cap` bytes) and clears its dirty flag.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_sram_read(core: *const FbCore, out: *mut u8, cap: usize) -> usize {
    if out.is_null() || cap == 0 {
        return 0;
    }
    unsafe {
        with_ref(core, 0, |c| {
            let n = cap.min(SRAM_BYTES);
            std::slice::from_raw_parts_mut(out, n).copy_from_slice(&c.pce.bram()[..n]);
            c.sram_dirty.set(false);
            n
        })
    }
}

/// Replaces the backup RAM with exactly 2048 bytes (`FB_ERR_SAVE` otherwise). Call after create,
/// before the first frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_sram_write(core: *mut FbCore, data: *const u8, len: usize) -> FbStatus {
    let dead = unsafe { dead_status(core) };
    if data.is_null() {
        return unsafe { bad_arg(core) };
    }
    if len != SRAM_BYTES {
        return unsafe { with_ref(core, dead, |_| FbStatus::ErrSave) };
    }
    let data = unsafe { std::slice::from_raw_parts(data, len) };
    unsafe {
        with_mut(core, dead, |c| {
            c.pce.load_bram(data);
            c.sram_dirty.set(false);
            FbStatus::Ok
        })
    }
}

/// True if the game wrote the backup RAM since the app last read it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_sram_dirty(core: *const FbCore) -> bool {
    unsafe { with_ref(core, false, |c| c.sram_dirty.get()) }
}

/// Kiwi's own versioned state (magic `KIWI`, version, the card's identity, the machine), about
/// 80 KB. Free it with `fb_kiwi_buffer_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_state_save(core: *mut FbCore, out: *mut *mut u8, out_len: *mut usize) -> FbStatus {
    let dead = unsafe { dead_status(core) };
    if out.is_null() || out_len.is_null() {
        return unsafe { bad_arg(core) };
    }
    unsafe {
        with_mut(core, dead, |c| {
            let buf = c.state_save().into_boxed_slice();
            *out_len = buf.len();
            *out = Box::into_raw(buf).cast::<u8>();
            FbStatus::Ok
        })
    }
}

/// See `fb_kiwi_state_save`. A state from another card or another version, or garbage, is
/// `FB_ERR_STATE` and changes nothing. The backup RAM stays as it is (a load never rolls a save
/// back); the host inputs are re-applied.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_state_load(core: *mut FbCore, data: *const u8, len: usize) -> FbStatus {
    let dead = unsafe { dead_status(core) };
    let Some(data) = (unsafe { bytes(data, len) }) else {
        return unsafe { bad_arg(core) };
    };
    unsafe { with_mut(core, dead, |c| c.load_state(data)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_kiwi_buffer_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_match_core_abi() {
        use std::mem::{align_of, size_of};
        assert_eq!((size_of::<FbInfo>(), align_of::<FbInfo>()), (24, 4));
        assert_eq!((size_of::<FbDisplay>(), align_of::<FbDisplay>()), (28, 4));
        assert_eq!(size_of::<FbStatus>(), 4);
        assert_eq!(FbDisplayFlags::DisplayVariableSize as u32, 1);
    }

    #[test]
    fn fps_is_the_master_clock_over_the_frame() {
        assert_eq!(FPS.0 as u64 * 262 * LINE_CLOCKS as u64, FPS.1 as u64 * MASTER_HZ as u64);
    }

    #[test]
    fn the_mask_is_the_pad_order() {
        use kiwi_core::bus::pad;
        let bits = [pad::I, pad::II, pad::SELECT, pad::RUN, pad::RIGHT, pad::LEFT, pad::UP, pad::DOWN, pad::VI, pad::V, pad::III, pad::IV];
        for (i, b) in bits.iter().enumerate() {
            assert_eq!(*b, 1 << i, "mask bit {i}");
        }
    }

    #[test]
    fn states_name_their_card() {
        let mut s = STATE_MAGIC.to_vec();
        s.extend_from_slice(&STATE_VERSION.to_le_bytes());
        s.extend_from_slice(&7u64.to_le_bytes());
        s.push(1);
        assert_eq!(parse_state(&s, 7), Some(&[1u8][..]));
        assert_eq!(parse_state(&s, 8), None);
        assert_eq!(parse_state(&s[..10], 7), None);
    }
}
