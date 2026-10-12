//! Hotkeys and the debug actions behind them (register dump, screenshot, title bar text).

use crate::glue::Console;
use anyhow::Result;
use minifb::Key;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hotkey {
    /// Esc (or Pause): open/close the pause panel (pauses the game)
    Pause,
    /// N (while paused)
    FrameStep,
    /// F10
    DumpIo,
    /// F12
    Screenshot,
    /// F6: write the backup RAM's file now
    SaveNow,
    /// F5: save the current slot
    SaveState,
    /// F7: load the current slot
    LoadState,
    /// F2: the save states screen
    SaveStates,
    /// F4: power-cycle (the backup RAM stays)
    Reset,
    /// Backspace, held: play backwards through the last seconds (Settings › Rewind)
    Rewind,
    /// F11: full screen on and off
    FullScreen,
}

/// Default hotkeys; `HotkeyMap` carries the live (rebindable) copy.
pub const HOTKEYS: &[(Key, Hotkey)] = &[
    (Key::Escape, Hotkey::Pause),
    (Key::Pause, Hotkey::Pause),
    (Key::N, Hotkey::FrameStep),
    (Key::F10, Hotkey::DumpIo),
    (Key::F12, Hotkey::Screenshot),
    (Key::F6, Hotkey::SaveNow),
    (Key::F5, Hotkey::SaveState),
    (Key::F7, Hotkey::LoadState),
    (Key::F2, Hotkey::SaveStates),
    (Key::F4, Hotkey::Reset),
    (Key::Backspace, Hotkey::Rewind),
    (Key::F11, Hotkey::FullScreen),
];

/// Live hotkey bindings (Settings can change them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyMap {
    pub keys: Vec<(Key, Hotkey)>,
    /// Fast-forward on and off (a toggle).
    pub fast_forward: Key,
}

impl Default for HotkeyMap {
    fn default() -> Self {
        HotkeyMap { keys: HOTKEYS.to_vec(), fast_forward: Key::Tab }
    }
}

impl HotkeyMap {
    /// Hotkeys among this frame's edge-triggered key presses.
    pub fn pressed(&self, input: &crate::ui::input::UiInput) -> Vec<Hotkey> {
        let mut out: Vec<Hotkey> = Vec::new();
        for (k, h) in &self.keys {
            if input.pressed(*k) && !out.contains(h) {
                out.push(*h);
            }
        }
        out
    }

    /// The first key bound to `h` (for keycaps).
    pub fn key_for(&self, h: Hotkey) -> Option<Key> {
        self.keys.iter().find(|(_, x)| *x == h).map(|(k, _)| *k)
    }
}

/// F10: print the CPU's state and the display, interrupt and VDC registers that matter most.
pub fn dump_io(c: &Console) {
    let p = &c.pce;
    let cpu = &p.cpu;
    println!("--- frame {} (cycle {}) ---", p.frame, cpu.cycles);
    println!(
        "pc {:04X} a {:02X} x {:02X} y {:02X} s {:02X} p {:02X} | mpr {:02X?} | {}",
        cpu.pc,
        cpu.a,
        cpu.x,
        cpu.y,
        cpu.s,
        cpu.p,
        cpu.mpr,
        if cpu.fast { "7.16 MHz" } else { "1.79 MHz" }
    );
    let b = &p.bus;
    println!(
        "irq disable {:X} | timer {:02X}/{:02X} {} | line {}",
        b.irq_disable,
        b.timer.counter,
        b.timer.reload,
        if b.timer.enabled { "on" } else { "off" },
        b.line
    );
    println!("vdc cr {:04X} rcr {:04X} bxr {:04X} byr {:04X} | vce cr {:02X}", b.vdc.cr, b.vdc.rcr, b.vdc.bxr, b.vdc.byr, b.vce.cr);
    let (w, h) = p.display_size();
    println!("display {w}x{h} | bram {}", if b.bram_unlocked { "unlocked" } else { "locked" });
}

/// `<dir>/<card stem>-<frame>.png`: screenshots go to the frontend's own folder, never beside
/// the card (a dump folder may be read only).
pub fn screenshot_path(dir: &Path, rom: &Path, frame: u64) -> PathBuf {
    let stem = rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "kiwi".into());
    dir.join(format!("{stem}-{frame}.png"))
}

/// F12: write the frame as the console shows it, at its own size, as PNG into `dir`. Returns the
/// path written.
pub fn screenshot(c: &Console, dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = screenshot_path(dir, &c.image, c.frame_count());
    let (f, w, h) = c.frame();
    let rgb: Vec<u8> = f.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    std::fs::write(&path, crate::slots::encode_png(w, h, &rgb)?)?;
    Ok(path)
}

/// Everything the title bar shows.
pub struct TitleInfo<'a> {
    pub game: &'a str,
    pub fps: f64,
    pub paused: bool,
    pub fast_forward: bool,
}

/// `Kiwi · <game>` with the state while it is not plain play.
pub fn format_title(t: &TitleInfo) -> String {
    let mut s = format!("{} · {}", crate::config::APP_NAME, t.game);
    if t.paused {
        s.push_str(" · paused");
    } else if t.fast_forward {
        s.push_str(&format!(" · fast forward {:.0} fps", t.fps));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshots_go_to_their_own_folder() {
        let p = screenshot_path(Path::new("D:/shots"), Path::new("C:/Games/Bonk's Adventure (USA).pce"), 1234);
        assert_eq!(p, PathBuf::from("D:/shots/Bonk's Adventure (USA)-1234.png"));
    }

    #[test]
    fn title_text() {
        let t = TitleInfo { game: "Hello", fps: 59.8, paused: false, fast_forward: false };
        assert_eq!(format_title(&t), "Kiwi · Hello");
        let t = TitleInfo { game: "X", fps: 119.6, paused: false, fast_forward: true };
        assert_eq!(format_title(&t), "Kiwi · X · fast forward 120 fps");
        let t = TitleInfo { game: "X", fps: 0.0, paused: true, fast_forward: true };
        assert_eq!(format_title(&t), "Kiwi · X · paused");
    }

    #[test]
    fn every_hotkey_has_a_default_key() {
        let hk = HotkeyMap::default();
        for h in crate::settings::ALL_HOTKEYS {
            assert!(hk.key_for(h).is_some(), "{h:?}");
        }
        assert_eq!(hk.key_for(Hotkey::Pause), Some(Key::Escape));
        assert_eq!(hk.key_for(Hotkey::SaveState), Some(Key::F5));
        assert_eq!(hk.key_for(Hotkey::LoadState), Some(Key::F7));
        assert_eq!(hk.key_for(Hotkey::FullScreen), Some(Key::F11));
        assert_eq!(hk.fast_forward, Key::Tab);
    }
}
