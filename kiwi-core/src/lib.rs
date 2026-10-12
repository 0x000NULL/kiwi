//! Kiwi's PC Engine / TurboGrafx-16 core: no dependencies by default (feature `savestate` adds
//! serde). HuCards only: no BIOS, ever (docs/CLEAN-ROOM.md).
//!
//! [`Pce`] is the machine: a HuC6280 ([`cpu`]) on the [`bus`], which holds the HuCard
//! ([`card`]), the work RAM, the VDC ([`vdc`]), the VCE ([`vce`]), the PSG ([`psg`]), the timer,
//! the interrupt controller and the pad port.

pub mod bus;
pub mod card;
pub mod cpu;
pub mod psg;
pub mod vce;
pub mod vdc;

pub use bus::pad;
pub use card::{Card, CardError, CardInfo};

use bus::{Bus, MAX_WIDTH};
use cpu::Cpu;

/// Serde for arrays longer than serde's built-in 32.
#[cfg(feature = "savestate")]
pub(crate) mod serde_big {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer, T: Serialize, const N: usize>(a: &[T; N], s: S) -> Result<S::Ok, S::Error> {
        a.as_slice().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(d: D) -> Result<[T; N], D::Error> {
        let v: Vec<T> = Vec::deserialize(d)?;
        v.try_into().map_err(|_| serde::de::Error::custom("array length"))
    }
}

/// The picture height when no display line has been drawn yet (the first frame).
pub const DEFAULT_LINES: u32 = 240;

#[derive(Clone)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Pce {
    pub cpu: Cpu,
    pub bus: Bus,
    /// Frames run since power-on.
    pub frame: u64,
}

impl Pce {
    /// A powered-on machine with `card` inserted; the first frame starts with the reset sequence.
    pub fn new(card: Card) -> Pce {
        let us_region = card.info.bit_reversed;
        let mut bus = Bus::new(Some(card));
        bus.us_region = us_region;
        Pce { cpu: Cpu::new(), bus, frame: 0 }
    }

    /// Loads a `.pce` image and powers on.
    pub fn from_rom(bytes: &[u8]) -> Result<Pce, CardError> {
        Ok(Pce::new(Card::load(bytes)?))
    }

    /// Port $1000 bit 6: true for a TurboGrafx-16 (US), false for a PC Engine (Japan). Defaults to
    /// US for a bit-reversed (raw TurboGrafx) dump, Japan otherwise.
    pub fn set_us_region(&mut self, us: bool) {
        self.bus.us_region = us;
    }

    /// Runs until the current frame ends (the line counter wraps).
    pub fn run_frame(&mut self) {
        self.bus.frame_done = false;
        while !self.bus.frame_done {
            self.cpu.step(&mut self.bus);
        }
        self.bus.psg.sync(self.bus.master);
        self.frame += 1;
    }

    /// The sound made since the last call, stereo at [`psg::SAMPLE_RATE`], appended to `out`.
    pub fn drain_audio(&mut self, out: &mut Vec<[i16; 2]>) {
        self.bus.psg.drain(out);
    }

    /// The buttons held ([`pad`] bits).
    pub fn set_buttons(&mut self, held: u16) {
        self.bus.buttons = held;
    }

    /// The picture size: the dot clock's width (256, 341 or 512) by the display lines of the last
    /// frame.
    pub fn display_size(&self) -> (u32, u32) {
        let h = if self.bus.last_lines == 0 { DEFAULT_LINES } else { self.bus.last_lines };
        (self.bus.vce.width(), h)
    }

    /// The picture as RGBA8888 rows (`out` is cleared first).
    pub fn display_rgba(&self, out: &mut Vec<u8>) {
        let (w, h) = self.display_size();
        out.clear();
        out.reserve((w * h * 4) as usize);
        let rgb = &self.bus.vce.rgb;
        for row in 0..h as usize {
            let line = &self.bus.frame[row * MAX_WIDTH..row * MAX_WIDTH + w as usize];
            for &c in line {
                out.extend_from_slice(&rgb[c as usize & 0x1FF].to_le_bytes());
            }
        }
    }

    /// The work RAM (8 KB).
    pub fn ram(&self) -> &[u8; 0x2000] {
        &self.bus.ram
    }

    /// The backup RAM (2 KB), the battery save.
    pub fn bram(&self) -> &[u8] {
        &self.bus.bram
    }

    /// Loads a battery save (shorter data fills from the start; the rest stays).
    pub fn load_bram(&mut self, data: &[u8]) {
        let n = data.len().min(bus::BRAM_SIZE);
        self.bus.bram[..n].copy_from_slice(&data[..n]);
        self.bus.bram_dirty = false;
    }

    /// True once if the BRAM was written since the last call (a game's probe can leave it as it
    /// was; the frontend compares before writing the save).
    pub fn take_bram_dirty(&mut self) -> bool {
        std::mem::take(&mut self.bus.bram_dirty)
    }
}

#[cfg(feature = "savestate")]
impl Pce {
    /// The machine's state without the HuCard (the caller keeps the card).
    pub fn save_state(&self) -> Vec<u8> {
        bincode::serialize(self).expect("state serializes")
    }

    /// Restores a state from [`Pce::save_state`], keeping the inserted card.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let mut st: Pce = bincode::deserialize(data).map_err(|e| e.to_string())?;
        st.bus.card = self.bus.card.take();
        st.bus.frame = std::mem::take(&mut self.bus.frame);
        st.bus.vce.refresh();
        *self = st;
        Ok(())
    }
}

#[cfg(all(test, feature = "savestate"))]
mod tests {
    use super::*;

    #[test]
    fn state_round_trip() {
        let mut rom = vec![0xEAu8; 0x2000];
        rom[0x1FFE] = 0x00;
        rom[0x1FFF] = 0xE0;
        rom[0] = 0x80; // BRA -2
        rom[1] = 0xFE;
        let mut pce = Pce::from_rom(&rom).unwrap();
        pce.run_frame();
        pce.bus.ram[5] = 0x42;
        let st = pce.save_state();
        let mut other = Pce::from_rom(&rom).unwrap();
        other.load_state(&st).unwrap();
        assert_eq!(other.bus.ram[5], 0x42);
        assert_eq!(other.cpu.pc, pce.cpu.pc);
        assert!(other.bus.card.is_some());
    }
}
