//! Keyboard (minifb) and gamepad (gilrs) -> pad 1's button mask; the gamepads themselves are
//! `basket_app::pads` (one port, `Ports::Assigned`).
//!
//! [`PCE_BUTTONS`] describes the pad's buttons to the generic input code in kiwi-core's bit order
//! (`kiwi_core::bus::pad`, CORE-ABI v1.3's 12-bit mask: I II SELECT RUN RIGHT LEFT UP DOWN, bits
//! 0 to 7, then the Avenue Pad 6's VI V III IV on R L X Y, bits 8 to 11; they reach the game only
//! with Settings › Controller on the 6-button pad). The live layouts are `ui::input::KeyMap` and `ui::input::PadMap`; the tables
//! here are their defaults. The pad has no shoulder buttons: the menus page with SELECT and RUN, as
//! Crabapple's and Olive's do.

use crate::ui::input::{ButtonSet, KeyMap, MenuRoles, PadMap};
use gilrs::Button;
use kiwi_core::bus::pad;
use minifb::Key;

pub const I: u16 = pad::I;
pub const II: u16 = pad::II;
pub const SELECT: u16 = pad::SELECT;
pub const RUN: u16 = pad::RUN;
pub const RIGHT: u16 = pad::RIGHT;
pub const LEFT: u16 = pad::LEFT;
pub const UP: u16 = pad::UP;
pub const DOWN: u16 = pad::DOWN;
pub const VI: u16 = pad::VI;
pub const V: u16 = pad::V;
pub const III: u16 = pad::III;
pub const IV: u16 = pad::IV;

/// Every button bit.
pub const ALL: u16 = 0x0FFF;

/// The names kiwi-test's input scripts use (`kiwi_test::button_bit`), in bit order.
pub const NAMES: [&str; 12] = ["I", "II", "SELECT", "RUN", "RIGHT", "LEFT", "UP", "DOWN", "VI", "V", "III", "IV"];

/// The pad's buttons, ordered as the mask's bits, and the ones the menus use: I confirms (the
/// right-hand button, where the Fruit Basket's A sits), II backs out, SELECT and RUN turn pages,
/// RUN starts.
pub const PCE_BUTTONS: ButtonSet = ButtonSet {
    names: &NAMES,
    bits: &[I, II, SELECT, RUN, RIGHT, LEFT, UP, DOWN, VI, V, III, IV],
    roles: MenuRoles { up: UP, down: DOWN, left: LEFT, right: RIGHT, confirm: I, back: II, prev_page: SELECT, next_page: RUN, start: RUN },
};

/// The button bit of a button name, as the generic code wants it.
pub fn bit(name: &str) -> u16 {
    NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| PCE_BUTTONS.bits[i]).unwrap_or(0)
}

pub fn default_keymap() -> KeyMap {
    KeyMap::new(PCE_BUTTONS, KEYBOARD_MAP)
}

pub fn default_padmap() -> PadMap {
    PadMap::new(PCE_BUTTONS, GAMEPAD_MAP)
}

/// Default keyboard layout: X = I (confirm), Z = II (back), Right Shift = SELECT, Enter = RUN,
/// arrows; the Avenue Pad 6's III IV V VI on A S D C.
pub const KEYBOARD_MAP: &[(Key, u16)] = &[
    (Key::X, I),
    (Key::Z, II),
    (Key::RightShift, SELECT),
    (Key::Enter, RUN),
    (Key::Right, RIGHT),
    (Key::Left, LEFT),
    (Key::Up, UP),
    (Key::Down, DOWN),
    (Key::C, VI),
    (Key::D, V),
    (Key::A, III),
    (Key::S, IV),
];

/// Default gamepad layout: I on the bottom face button, II on the right one (the Fruit Basket's
/// A and B), Select, Start = RUN, the D-pad; the Avenue Pad 6's III on the left face button, IV
/// on the top one, V and VI on the bumpers.
pub const GAMEPAD_MAP: &[(Button, u16)] = &[
    (Button::South, I),
    (Button::East, II),
    (Button::Select, SELECT),
    (Button::Start, RUN),
    (Button::DPadRight, RIGHT),
    (Button::DPadLeft, LEFT),
    (Button::DPadUp, UP),
    (Button::DPadDown, DOWN),
    (Button::RightTrigger, VI),
    (Button::LeftTrigger, V),
    (Button::West, III),
    (Button::North, IV),
];

/// How long SELECT+RUN must be held to open the pause menu from a pad.
pub const PAD_PAUSE_HOLD: std::time::Duration = std::time::Duration::from_secs(1);

/// The controller route to the pause menu (the Fruit Basket couch convention): the Guide button,
/// or SELECT+RUN held for [`PAD_PAUSE_HOLD`]. (SELECT+RUN pressed together is also the soft reset
/// many HuCards check; the game still sees the buttons, and the hold only opens the menu.) The
/// hold fires once; both buttons must be released before it can fire again.
#[derive(Debug, Default)]
pub struct PadPause {
    held_since: Option<std::time::Instant>,
    fired: bool,
}

impl PadPause {
    /// `pad_pressed`: pad buttons that went down this frame; `mask`: the buttons held now. True
    /// when the pause menu should toggle.
    pub fn update(&mut self, pad_pressed: &[Button], mask: u16, now: std::time::Instant) -> bool {
        let combo = SELECT | RUN;
        let mut toggle = pad_pressed.contains(&Button::Mode);
        if mask & combo == combo {
            let since = *self.held_since.get_or_insert(now);
            if !self.fired && now.duration_since(since) >= PAD_PAUSE_HOLD {
                self.fired = true;
                toggle = true;
            }
        } else {
            self.held_since = None;
            self.fired = false;
        }
        toggle
    }
}

/// Drop simultaneous opposite directions (possible when keyboard and pad disagree); the
/// console's pad cannot report them and some games misbehave.
pub fn sanitize(mask: u16) -> u16 {
    let mut m = mask & ALL;
    if m & (LEFT | RIGHT) == (LEFT | RIGHT) {
        m &= !(LEFT | RIGHT);
    }
    if m & (UP | DOWN) == (UP | DOWN) {
        m &= !(UP | DOWN);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use basket_app::pads::stick_to_dpad;

    const ROLES: &MenuRoles = &PCE_BUTTONS.roles;

    #[test]
    fn pad_pause_is_guide_or_a_one_second_select_run_hold() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let combo = SELECT | RUN;
        let mut p = PadPause::default();
        assert!(p.update(&[Button::Mode], 0, at(0)), "Guide toggles at once");
        assert!(!p.update(&[], 0, at(16)));
        assert!(!p.update(&[], combo, at(100)));
        assert!(!p.update(&[], combo | I, at(1099)));
        assert!(p.update(&[], combo, at(1100)), "a 1 s hold fires");
        assert!(!p.update(&[], combo, at(3000)), "once per hold");
        assert!(!p.update(&[], RUN, at(3016)));
        assert!(!p.update(&[], combo, at(3600)));
        assert!(p.update(&[], combo, at(4600)), "release, then hold again");
    }

    #[test]
    fn the_set_is_the_cores_bit_order() {
        assert_eq!(PCE_BUTTONS.names.len(), PCE_BUTTONS.bits.len());
        for (n, b) in PCE_BUTTONS.names.iter().zip(PCE_BUTTONS.bits) {
            assert_eq!(bit(n), *b, "{n}");
            assert_eq!(kiwi_test::button_bit(n), Some(*b), "{n}: as kiwi-test's input scripts name it");
        }
        assert!(PCE_BUTTONS.bits.iter().enumerate().all(|(i, b)| *b == 1 << i), "the mask's bit order");
        assert_eq!(PCE_BUTTONS.bits.iter().fold(0, |m, b| m | b), ALL);
        assert_eq!(bit("nonsense"), 0);
    }

    #[test]
    fn default_maps_match_the_tables_and_never_take_a_hotkey() {
        let m = default_keymap();
        for (k, b) in [(Key::X, I), (Key::Z, II), (Key::RightShift, SELECT), (Key::Enter, RUN)] {
            assert_eq!(m.key_for(b), k);
        }
        assert_eq!(m.mask(|k| matches!(k, Key::X | Key::Left)), I | LEFT);
        for k in &m.keys {
            assert!(!crate::debug_ui::HOTKEYS.iter().any(|(h, _)| h == k), "{k:?} is a hotkey");
        }
        let p = default_padmap();
        assert_eq!((p.button_for(I), p.button_for(II)), (Button::South, Button::East));
        assert_eq!(p.mask(|b| matches!(b, Button::South | Button::DPadLeft)), I | LEFT);
        // the menus: I confirms, II backs out, SELECT and RUN page, RUN starts
        let acts = crate::ui::input::actions(&m, &[Key::X, Key::Z, Key::RightShift, Key::Enter], &[Key::Up], 0, 0);
        use crate::ui::input::Action::*;
        assert_eq!(acts, vec![Up, Confirm, Back, PrevPage, NextPage, Start]);
    }

    #[test]
    fn stick_mapping() {
        assert_eq!(stick_to_dpad(0.0, 0.0, 0.5, ROLES), 0);
        assert_eq!(stick_to_dpad(1.0, 0.0, 0.5, ROLES), RIGHT);
        assert_eq!(stick_to_dpad(-0.6, 0.9, 0.5, ROLES), LEFT | UP);
        assert_eq!(stick_to_dpad(0.0, -1.0, 0.5, ROLES), DOWN);
    }

    #[test]
    fn sanitize_opposites() {
        assert_eq!(sanitize(LEFT | RIGHT | I), I);
        assert_eq!(sanitize(UP | DOWN | LEFT), LEFT);
        assert_eq!(sanitize(0xFFFF), ALL & !(LEFT | RIGHT | UP | DOWN));
    }
}
