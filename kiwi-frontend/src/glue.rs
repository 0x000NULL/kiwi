//! How `kiwi_core` plugs into the generic frontend traits: [`Console`] (the machine plus the
//! host's buttons, the picture and the silence the core makes until M4), the slot and save traits
//! through [`Machine`], and the library's [`PcePlatform`].
//!
//! The PC Engine's frame is the dot clock's width (256, 341 or 512 dots) by the display lines.
//! Every dot clock spans the same stretch of the line (1024 master clocks for 256 dots at /4, 341
//! at /3, 512 at /2), so the game window gives the frame one shape whatever its width: dots at
//! their pixel aspect ([`pixel_aspect`]), lines square. Everything else (slot pictures,
//! thumbnails, the library) works on a fixed 4:3 copy, 256x192 BGR555, [`Console::picture`]: each
//! of its dots is the average of the frame's dots under it.
//!
//! The backup RAM (2 KB, the Tennokoe 2 / TurboBooster Plus / CD unit's) is the battery save: one
//! raw `.brm` per game (`<data dir>/kiwi/bram/<game>.brm`, never beside the card), the `SaveRam`
//! of [`Machine`]. A state carries the BRAM it was made with, but loading one keeps the live BRAM
//! (`Console::load_state`): loading a slot never rolls a save back.

use crate::library::{Art, Platform, RomInfo};
use crate::saves::SaveRam;
use crate::slots::{SlotFormat, Snapshot};
use anyhow::{Context, Result};
use kiwi_core::Pce;
use kiwi_core::bus::BRAM_SIZE;
use std::path::{Path, PathBuf};

/// The fixed picture of the frontend (slots, library art, thumbnails): 4:3.
pub const PIC_W: usize = 256;
pub const PIC_H: usize = 192;

/// kiwi-core's save-state format. `Pce::save_state` is bincode of the machine with no version
/// field of its own, so the frontend's slot header carries this number: raise it whenever
/// kiwi-core's state layout changes, so older slots are listed as an older version, not loaded.
pub const STATE_VERSION: u32 = 1;

/// Kiwi's slot files: `KIWI`, [`STATE_VERSION`], a 256x192 BGR555 picture.
pub const PCE_SLOTS: SlotFormat =
    SlotFormat { magic: *b"KIWI", core_version: STATE_VERSION, emulator: env!("CARGO_PKG_VERSION"), frame_w: PIC_W, frame_h: PIC_H };

/// Where a session that quits mid-game keeps its place (`<card>.s9.state`): past the eight
/// slots, so the slot lists never show it.
pub const RESUME_SLOT: u8 = 9;

/// The library's only system tag.
pub const SYSTEM_PCE: &str = "pce";

/// The width of one dot in lines (a line's height is 1) at a dot clock of master / `divider`:
/// NTSC's square-pixel rate (135/11 MHz for 480 lines, half of it for 240) over the dot rate.
/// The master clock is 6 x 315/88 MHz, so this is `divider` x 2/7: 8/7 for 256 dots (/4), 6/7
/// for 341 (/3), 4/7 for 512 (/2).
pub fn pixel_aspect(divider: u32) -> f32 {
    divider as f32 * 2.0 / 7.0
}

/// The divider of a frame `pw` dots wide (256 -> 4, 341 -> 3, 512 -> 2).
pub fn divider_of(pw: usize) -> u32 {
    match pw {
        0..=300 => 4,
        301..=420 => 3,
        _ => 2,
    }
}

/// The game a card belongs to, for its battery save: the file stem.
pub fn game_key(rom: &Path) -> String {
    rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "game".into())
}

/// The battery save of `rom`'s game in `bram_dir`.
pub fn bram_path(bram_dir: &Path, rom: &Path) -> PathBuf {
    bram_dir.join(format!("{}.brm", game_key(rom)))
}

/// 0RGB -> BGR555 (the top 5 of each 8 bits).
pub fn bgr555(p: u32) -> u16 {
    (((p >> 19) & 31) | ((p >> 11) & 31) << 5 | ((p >> 3) & 31) << 10) as u16
}

/// A game in the frontend: the machine, the HuCard image it plays, the host's buttons for it
/// (re-applied after every reset and state load, CORE-ABI's rule (d)) and its last picture.
pub struct Console {
    pub pce: Pce,
    /// The HuCard image.
    pub image: PathBuf,
    buttons: u16,
    /// The last frame, 0RGB, `frame_w` x `frame_h`.
    frame: Vec<u32>,
    frame_w: usize,
    frame_h: usize,
    rgba: Vec<u8>,
}

impl Console {
    pub fn new(pce: Pce, image: &Path) -> Console {
        let mut c = Console { pce, image: image.to_path_buf(), buttons: 0, frame: Vec::new(), frame_w: 0, frame_h: 0, rgba: Vec::new() };
        c.refresh_frame();
        c
    }

    /// Opens a HuCard image (`.pce`, or a `.zip` holding one) and powers on.
    pub fn open(image: &Path) -> Result<Console> {
        Ok(Console::new(kiwi_test::open(image)?, image))
    }

    pub fn run_frame(&mut self) {
        self.pce.run_frame();
        self.refresh_frame();
    }

    /// Take the displayed picture.
    fn refresh_frame(&mut self) {
        let (w, h) = self.pce.display_size();
        self.pce.display_rgba(&mut self.rgba);
        self.frame_w = w as usize;
        self.frame_h = h as usize;
        self.frame.clear();
        self.frame.extend(self.rgba.as_chunks::<4>().0.iter().map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32));
    }

    /// Audio made since the last call: the PSG's stereo frames at `config::AUDIO_RATE`, appended
    /// to `out`.
    pub fn drain_audio(&mut self, out: &mut Vec<[i16; 2]>) {
        self.pce.drain_audio(out);
    }

    /// The lines of the current frame (262, or 263 with VCE CR bit 2).
    pub fn lines_per_frame(&self) -> u32 {
        self.pce.bus.vce.lines_per_frame()
    }

    /// Plugs the Avenue Pad 6 (true) or the two-button pad into port 1: a host input, kept across
    /// resets and state loads.
    pub fn set_six_button(&mut self, on: bool) {
        self.pce.bus.six_button = on;
    }

    /// The buttons held (pad 1, `input::PCE_BUTTONS` order).
    pub fn set_buttons(&mut self, mask: u16) {
        self.buttons = mask & crate::input::ALL;
        self.pce.set_buttons(self.buttons);
    }

    /// Power cycle: the same card booted afresh; the BRAM (contents and dirty flag) and the
    /// host's buttons stay.
    pub fn reset(&mut self) -> Result<()> {
        let mut pce = kiwi_test::open(&self.image)?;
        pce.bus.six_button = self.pce.bus.six_button;
        pce.bus.bram.clone_from(&self.pce.bus.bram);
        pce.bus.bram_dirty = self.pce.bus.bram_dirty;
        self.pce = pce;
        self.pce.set_buttons(self.buttons);
        self.refresh_frame();
        Ok(())
    }

    pub fn frame_count(&self) -> u64 {
        self.pce.frame
    }

    pub fn save_state(&self) -> Vec<u8> {
        self.pce.save_state()
    }

    /// Load a state (the machine is untouched on failure); the live BRAM stays, the host's
    /// buttons are re-applied and the picture is the state's.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        self.load_state_keep_picture(data)?;
        self.refresh_frame();
        Ok(())
    }

    /// [`Console::load_state`] without taking the state's picture (run-ahead shows the later one).
    pub fn load_state_keep_picture(&mut self, data: &[u8]) -> Result<(), String> {
        let bram = self.pce.bus.bram.clone();
        let dirty = self.pce.bus.bram_dirty;
        let six = self.pce.bus.six_button;
        self.pce.load_state(data)?;
        self.pce.bus.six_button = six;
        self.pce.bus.bram = bram;
        self.pce.bus.bram_dirty = dirty;
        self.pce.set_buttons(self.buttons);
        Ok(())
    }

    /// The last frame as the console shows it: 0RGB, at its own size.
    pub fn frame(&self) -> (&[u32], usize, usize) {
        (&self.frame, self.frame_w, self.frame_h)
    }

    /// The frontend's picture: the frame filled into 256x192 (each dot the average of the
    /// frame's dots it covers), 0RGB.
    pub fn picture_0rgb(&self) -> Vec<u32> {
        fit_4_3(&self.frame, self.frame_w, self.frame_h)
    }

    /// The frontend's picture as BGR555 (slot files).
    pub fn picture(&self) -> Vec<u16> {
        self.picture_0rgb().into_iter().map(bgr555).collect()
    }

    /// The frontend's picture as packed RGB8 (the launcher's slot `.png`, title captures).
    pub fn picture_rgb(&self) -> Vec<u8> {
        self.picture_0rgb().into_iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]).collect()
    }

    /// The card's CRC32, the library's code (`C3FCF4A2`).
    pub fn code(&self) -> String {
        code_of(self.pce.bus.card.as_ref().map_or(&[], |c| &c.rom[..]))
    }

    /// The BRAM was written since the last call.
    pub fn save_dirty(&mut self) -> bool {
        self.pce.take_bram_dirty()
    }

    /// The BRAM's contents.
    pub fn save_data(&self) -> Option<Vec<u8>> {
        Some(self.pce.bram().to_vec())
    }

    /// Load a battery save (short images fill from the start, long ones are cut at 2 KB).
    pub fn load_save(&mut self, data: &[u8]) {
        if data.len() != BRAM_SIZE {
            eprintln!("warning: a {}-byte BRAM image is not 2 KB; using it padded or cut", data.len());
        }
        self.pce.load_bram(data);
    }
}

/// `fw` x `fh` 0RGB -> 256x192 0RGB, each dot the box average of the source dots under it.
pub fn fit_4_3(src: &[u32], fw: usize, fh: usize) -> Vec<u32> {
    let mut out = vec![0u32; PIC_W * PIC_H];
    if fw == 0 || fh == 0 || src.len() < fw * fh {
        return out;
    }
    for y in 0..PIC_H {
        let (y0, y1) = (y * fh / PIC_H, ((y + 1) * fh / PIC_H).max(y * fh / PIC_H + 1));
        for x in 0..PIC_W {
            let (x0, x1) = (x * fw / PIC_W, ((x + 1) * fw / PIC_W).max(x * fw / PIC_W + 1));
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for sy in y0..y1.min(fh) {
                for &p in &src[sy * fw + x0..sy * fw + x1.min(fw)] {
                    r += p >> 16 & 0xFF;
                    g += p >> 8 & 0xFF;
                    b += p & 0xFF;
                    n += 1;
                }
            }
            let n = n.max(1);
            out[y * PIC_W + x] = ((r + n / 2) / n) << 16 | ((g + n / 2) / n) << 8 | ((b + n / 2) / n);
        }
    }
    out
}

/// A running machine as the generic save and slot code sees it (the traits are foreign, so a
/// local wrapper carries the impls).
pub struct Machine<'a> {
    pub c: &'a mut Console,
    /// The picture as BGR555, made when `Snapshot::picture` first asks for it.
    picture: std::cell::OnceCell<Vec<u16>>,
}

impl<'a> Machine<'a> {
    pub fn new(c: &'a mut Console) -> Self {
        Machine { c, picture: std::cell::OnceCell::new() }
    }
}

impl Snapshot for Machine<'_> {
    fn save_state(&self) -> Vec<u8> {
        self.c.save_state()
    }
    fn load_state(&mut self, body: &[u8]) -> Result<(), String> {
        self.c.load_state(body)
    }
    fn frame_count(&self) -> u64 {
        self.c.frame_count()
    }
    fn picture(&self) -> &[u16] {
        self.picture.get_or_init(|| self.c.picture())
    }
    /// The slot's `.png` for the Fruit Basket launcher: the 4:3 picture.
    fn picture_rgb(&self) -> Option<Vec<u8>> {
        Some(self.c.picture_rgb())
    }
}

impl SaveRam for Machine<'_> {
    fn save_dirty(&mut self) -> bool {
        self.c.save_dirty()
    }
    fn save_data(&self) -> Option<Vec<u8>> {
        self.c.save_data()
    }
    fn load_save(&mut self, data: &[u8]) {
        self.c.load_save(data);
    }
}

/// The slots of `rom`.
pub fn scan_slots(rom: &Path) -> crate::slots::SlotSet {
    PCE_SLOTS.scan(rom)
}

/// A card's code in the library: the CRC32 of its data (the copier header stripped, in PC Engine
/// byte order), eight hex digits, the number the dump lists know a HuCard by (HuCards carry no
/// serial of their own).
pub fn code_of(rom: &[u8]) -> String {
    format!("{:08X}", crc32(rom))
}

/// CRC-32 (IEEE 802.3, reflected, polynomial EDB88320).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// The library's save id: every card may use the backup RAM.
pub fn save_kind() -> String {
    "bram".to_string()
}

/// Longer save name for the library details row.
pub fn save_name(save: &str) -> &'static str {
    match save {
        "bram" => "backup RAM",
        _ => "no save",
    }
}

/// The system on a case's label.
pub fn system_tag() -> &'static str {
    "PCE"
}

/// Frames a title capture runs (10 s of game time: past the publisher logos most cards open
/// with, before most attract modes).
pub const CAPTURE_FRAMES: u32 = 600;

/// The library's view of the PC Engine: `.pce` HuCards and `.zip` files holding one, the card's
/// CRC32, slot pictures, and title captures run headless.
pub struct PcePlatform;

/// A 256x192 BGR555 picture as art.
pub fn art_from_frame(fb: &[u16]) -> Art {
    Art::new(PIC_W, PIC_H, crate::pixels::bgr555_frame_rgb(&fb[..PIC_W * PIC_H]))
}

impl Platform for PcePlatform {
    fn extensions(&self) -> &'static [&'static str] {
        &["pce", "zip"]
    }

    fn probe(&self, path: &Path) -> RomInfo {
        self.probe_system(path).0
    }

    /// The card, tagged [`SYSTEM_PCE`]; an image that does not load has no tag.
    fn probe_system(&self, path: &Path) -> (RomInfo, String) {
        let file_len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        match kiwi_test::open(path) {
            Ok(pce) => {
                let rom = pce.bus.card.as_ref().map_or(&[][..], |c| &c.rom[..]);
                let info = RomInfo {
                    rom_len: rom.len() as u64,
                    code: code_of(rom),
                    version: 0,
                    save: save_kind(),
                    header_title: String::new(),
                    unreadable: None,
                };
                (info, SYSTEM_PCE.to_string())
            }
            Err(e) => (RomInfo { rom_len: file_len, unreadable: Some(format!("{e:#}")), ..RomInfo::default() }, String::new()),
        }
    }

    fn slot_art(&self, rom: &Path) -> Option<Art> {
        PCE_SLOTS.scan(rom).latest().map(|m| art_from_frame(&m.frame_full[..]))
    }

    /// Run `rom` for [`CAPTURE_FRAMES`] and write the picture to `out` (temp file + rename).
    fn capture_title(&self, rom: &Path, out: &Path) -> Result<Art> {
        let mut c = Console::open(rom)?;
        for _ in 0..CAPTURE_FRAMES {
            c.pce.run_frame();
        }
        c.refresh_frame();
        let rgb = c.picture_rgb();
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let tmp = out.with_extension("png.tmp");
        std::fs::write(&tmp, crate::slots::encode_png(PIC_W, PIC_H, &rgb)?).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, out).with_context(|| format!("renaming {}", tmp.display()))?;
        Ok(Art::new(PIC_W, PIC_H, rgb))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::library::capture::read_png;
    use crate::library::scan::scan_collect;
    use crate::saves::SaveManager;
    use crate::slots::slot_path;
    use std::fs;

    /// Kiwi's own "hello world" HuCard (tests/roms, MIT): "HELLO, KIWI!" and a frame counter.
    pub const HELLO: &[u8] = include_bytes!("../../tests/roms/bin/hello.pce");

    pub fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kiwi-frontend-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// `hello.pce` written as `<dir>/<name>`.
    pub fn hello_in(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, HELLO).unwrap();
        p
    }

    pub fn console() -> Console {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = temp_dir(&format!("console-{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        Console::open(&hello_in(&dir, "hello.pce")).unwrap()
    }

    /// What a game's save leaves: the BRAM unlocked, a byte written, locked again.
    pub fn write_bram(c: &mut Console, at: usize, v: u8) {
        use kiwi_core::cpu::CpuBus;
        let bus = &mut c.pce.bus;
        bus.write((0xFF << 13) | 0x1807, 0x80);
        bus.write((0xF7 << 13) | at as u32, v);
        bus.read((0xFF << 13) | 0x1803);
    }

    #[test]
    fn hello_shows_its_text_after_a_while() {
        let mut c = console();
        for _ in 0..60 {
            c.run_frame();
        }
        let (f, w, h) = c.frame();
        assert_eq!((w, h), (256, 240));
        let lit = f.iter().filter(|&&p| p != f[0]).count();
        assert!(lit > 100, "the text: {lit} dots");
        assert_eq!(c.picture_0rgb().len(), PIC_W * PIC_H);
        assert_eq!(c.frame_count(), 60);
    }

    #[test]
    fn dots_have_the_dot_clocks_aspect() {
        // every dot clock spans the same width: 256 x 8/7 = 341 x 6/7 ~ 512 x 4/7 ~ 292.6 lines
        for (pw, div) in [(256, 4), (341, 3), (512, 2)] {
            assert_eq!(divider_of(pw), div);
            let w = pw as f32 * pixel_aspect(div);
            assert!((w - 292.57).abs() < 0.5, "{pw}: {w}");
        }
    }

    #[test]
    fn fit_4_3_averages_and_fills() {
        let src: Vec<u32> = (0..512 * 240).map(|i| if i % 2 == 0 { 0xFF0000 } else { 0x000000 }).collect();
        let out = fit_4_3(&src, 512, 240);
        assert_eq!(out.len(), 256 * 192);
        assert_eq!(out[0], 0x800000, "two dots, one red one black");
        let one = fit_4_3(&[0x123456], 1, 1);
        assert!(one.iter().all(|&p| p == 0x123456), "a single dot fills the picture");
        assert!(fit_4_3(&[], 0, 0).iter().all(|&p| p == 0));
    }

    #[test]
    fn a_card_and_a_zip_are_listed() {
        let dir = temp_dir("probe");
        hello_in(&dir, "Hello Test (USA).pce");
        let zip = dir.join("Zipped (Japan).zip");
        {
            let mut z = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
            z.start_file("Zipped (Japan).pce", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, HELLO).unwrap();
            z.finish().unwrap();
        }
        fs::write(dir.join("Tiny.pce"), [0u8; 16]).unwrap();
        let got = scan_collect(std::slice::from_ref(&dir), &[], &PcePlatform);
        assert_eq!(got.len(), 3, "{got:?}");
        let good = got.iter().find(|e| e.title == "Hello Test").expect("the card");
        assert_eq!((good.subtitle.as_str(), good.code.as_str(), good.save.as_str()), ("USA", code_of(HELLO).as_str(), "bram"));
        assert_eq!(good.rom_len, HELLO.len() as u64);
        assert!(got.iter().find(|e| e.title == "Zipped").unwrap().unreadable.is_none(), "the zip's card");
        assert!(got.iter().find(|e| e.path.ends_with("Tiny.pce")).unwrap().unreadable.is_some());
        assert_eq!(PcePlatform.probe_system(&dir.join("Tiny.pce")).1, "", "an unreadable image has no tag");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_bram_round_trips_through_its_file() {
        let d = temp_dir("brm");
        let brm = d.join("Hello.brm");
        let mut c = console();
        let mut mgr = SaveManager::new(brm.clone());
        assert!(!mgr.load(&mut Machine::new(&mut c)).unwrap(), "no save file yet");
        write_bram(&mut c, 5, 0x42);
        mgr.poll(&mut Machine::new(&mut c));
        assert!(mgr.is_pending());
        assert!(!c.pce.bus.bram_dirty, "the flag is the manager's now");
        assert!(mgr.flush(&mut Machine::new(&mut c)).unwrap());
        let on_disk = fs::read(&brm).unwrap();
        assert_eq!((on_disk.len(), on_disk[5]), (BRAM_SIZE, 0x42));
        let mut fresh = console();
        assert!(SaveManager::new(brm.clone()).load(&mut Machine::new(&mut fresh)).unwrap());
        assert!(!fresh.save_dirty(), "loading does not dirty the BRAM");
        assert_eq!(fresh.save_data().unwrap()[5], 0x42);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn slots_round_trip_a_real_machine_and_keep_the_bram() {
        use crate::slots::SlotError;
        let rom = temp_dir("slots-rt").join("game.pce");
        let mut c = console();
        for _ in 0..3 {
            c.run_frame();
        }
        let frame = c.frame_count();
        let meta = PCE_SLOTS.save(&Machine::new(&mut c), &rom, 2, 458).unwrap();
        assert_eq!((meta.slot, meta.frame, meta.play_secs), (2, frame, 458));
        assert!(meta.broken.is_none());
        assert_eq!(meta.frame_full, c.picture(), "the picture is the 4:3 copy in BGR555");
        let pic = read_png(&rom.with_file_name("game.s2.png")).expect("slot picture");
        assert_eq!((pic.w, pic.h), (PIC_W, PIC_H));
        assert_eq!(pic.rgb, c.picture_rgb());
        // a save made after the state survives loading it
        write_bram(&mut c, 9, 7);
        for _ in 0..5 {
            c.run_frame();
        }
        let m2 = PCE_SLOTS.load(&mut Machine::new(&mut c), &rom, 2).unwrap();
        assert_eq!((c.frame_count(), m2.frame), (frame, frame));
        assert_eq!(c.pce.bram()[9], 7, "the live BRAM stays");
        // a future state version is listed, not loaded
        let mut bytes = PCE_SLOTS.encode(10, 0, 1, &vec![0u16; PIC_W * PIC_H], &c.save_state());
        bytes[32..36].copy_from_slice(&(STATE_VERSION + 1).to_le_bytes());
        fs::write(slot_path(&rom, 3), &bytes).unwrap();
        assert!(PCE_SLOTS.read_meta(&rom, 3).unwrap().broken.unwrap().contains("state format"));
        fs::write(slot_path(&rom, 4), b"nonsense").unwrap();
        assert!(matches!(PCE_SLOTS.load(&mut Machine::new(&mut c), &rom, 4), Err(SlotError::Corrupt(_))));
    }

    #[test]
    fn buttons_and_bram_survive_reset_and_load() {
        let mut c = console();
        c.set_buttons(crate::input::I);
        c.run_frame();
        let s = c.save_state();
        c.pce.set_buttons(0);
        c.load_state(&s).unwrap();
        assert_eq!(c.pce.bus.buttons, crate::input::I, "the buttons as the host holds them");
        write_bram(&mut c, 1, 9);
        c.reset().unwrap();
        assert_eq!(c.frame_count(), 0, "a fresh boot");
        assert_eq!(c.pce.bus.buttons, crate::input::I);
        assert_eq!(c.pce.bram()[1], 9, "the BRAM stays across a power cycle");
        assert!(c.pce.bus.bram_dirty, "and is still owed to its file");
    }

    #[test]
    fn audio_has_the_emulated_length() {
        let mut c = console();
        let mut out = Vec::new();
        for _ in 0..60 {
            c.run_frame();
            c.drain_audio(&mut out);
        }
        let want = 60.0 * crate::config::AUDIO_RATE as f64 / crate::config::fps(262);
        assert!((out.len() as f64 - want).abs() <= 60.0, "{} vs {want}", out.len());
    }

    #[test]
    fn slot_format_is_kiwi_and_resume_is_slot_9() {
        assert_eq!(&PCE_SLOTS.magic, b"KIWI");
        assert_eq!((PCE_SLOTS.frame_w, PCE_SLOTS.frame_h), (256, 192));
        assert!(RESUME_SLOT as usize > crate::slots::SLOTS, "outside the eight slots");
        let p = slot_path(Path::new("C:/Games/Neutopia (USA).pce"), RESUME_SLOT);
        assert_eq!(p, PathBuf::from("C:/Games/Neutopia (USA).s9.state"));
        assert_eq!(
            bram_path(Path::new("D:/data/kiwi/bram"), Path::new("E:/a/Neutopia (USA).pce")),
            Path::new("D:/data/kiwi/bram/Neutopia (USA).brm")
        );
    }

    #[test]
    fn colours_and_names() {
        assert_eq!(bgr555(0xFF0000), 0x001F);
        assert_eq!(bgr555(0x0000FF), 0x7C00);
        assert_eq!((save_name("bram"), save_name("none")), ("backup RAM", "no save"));
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926, "the CRC-32 check value");
        assert_eq!(code_of(b"123456789"), "CBF43926");
    }

    #[test]
    fn title_capture_and_cover_are_named_by_the_stem() {
        let dir = temp_dir("capture");
        let rom = hello_in(&dir, "Hello Test (USA).pce");
        let captures = dir.join("cache").join("captures");
        let capture = captures.join("title.png");
        let art = PcePlatform.capture_title(&rom, &capture).expect("title capture");
        assert_eq!((art.w, art.h), (PIC_W, PIC_H));
        crate::library::capture::write_cover(&captures, &rom, &capture);
        assert!(crate::library::capture::cover_path(&captures, &rom).is_file(), "the cover");
        let _ = fs::remove_dir_all(&dir);
    }
}
