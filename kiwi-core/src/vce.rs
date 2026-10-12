//! The HuC6260 video colour encoder (HuC6260 manual H6-2 to H6-5): the control register, the
//! 512-entry colour table (9 bits: GGGRRRBBB) and its address register, which counts up after
//! each access to the high byte of the data.
//!
//! Ports (physical $1FE400-$1FE7FF, A2-A0): 0 CR, 2/3 CTA low/high, 4/5 CTW (write) / CTR (read)
//! low/high. CR bits 0-1 select the dot clock (0: 5.37 MHz, 1: 7.16 MHz, 2-3: 10.74 MHz) and bit 2
//! the frame length (262 or 263 lines); see docs/COMPAT.md "Video timing" for the sources.

#[cfg(feature = "savestate")]
use serde::{Deserialize, Serialize};

#[derive(Clone)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Vce {
    pub cr: u8,
    pub cta: u16,
    #[cfg_attr(feature = "savestate", serde(with = "crate::serde_big"))]
    pub ram: [u16; 512],
    /// RGBA8888 (as `u32::from_le_bytes([r, g, b, 255])`) for each table entry.
    #[cfg_attr(feature = "savestate", serde(skip, default = "blank_rgb"))]
    pub rgb: [u32; 512],
}

#[cfg(feature = "savestate")]
fn blank_rgb() -> [u32; 512] {
    [0; 512]
}

impl Default for Vce {
    fn default() -> Self {
        let mut v = Vce { cr: 0, cta: 0, ram: [0; 512], rgb: [0; 512] };
        v.refresh();
        v
    }
}

/// A 9-bit colour (GGGRRRBBB) as RGBA8888 in memory order. Each 3-bit level n is n * 255 / 7
/// (a linear ramp; the encoder's real output levels are an open question, docs/COMPAT.md).
pub fn rgba(c: u16) -> u32 {
    let lvl = |n: u16| ((n & 7) * 255 / 7) as u8;
    u32::from_le_bytes([lvl(c >> 3), lvl(c >> 6), lvl(c), 0xFF])
}

impl Vce {
    /// Rebuilds the RGB cache (after a state load).
    pub fn refresh(&mut self) {
        for i in 0..512 {
            self.rgb[i] = rgba(self.ram[i]);
        }
    }

    /// The dot clock's divider of the master clock (4, 3 or 2).
    pub fn divider(&self) -> u32 {
        match self.cr & 3 {
            0 => 4,
            1 => 3,
            _ => 2,
        }
    }

    /// The picture width the frontends show for the dot clock (256 / 341 / 512).
    pub fn width(&self) -> u32 {
        match self.cr & 3 {
            0 => 256,
            1 => 341,
            _ => 512,
        }
    }

    /// The first dot of the picture, counted from the start of horizontal sync: 192 master clocks
    /// in at every dot clock (48, 64 or 96 dots). Kiwi's model, not a documented figure: the
    /// standard settings (HSW 2, HDS 2 at 5.37 MHz, a 256-dot display from dot 48; R-Type's HSW 3,
    /// HDS 5 at 7.16 MHz, 320 dots from dot 80) are then centred in the 1024-clock picture
    /// (docs/COMPAT.md "Video timing").
    pub fn picture_start_dot(&self) -> u32 {
        192 / self.divider()
    }

    pub fn lines_per_frame(&self) -> u32 {
        if self.cr & 4 != 0 { 263 } else { 262 }
    }

    pub fn write(&mut self, port: u32, v: u8) {
        match port & 7 {
            0 => self.cr = v,
            2 => self.cta = (self.cta & 0x100) | v as u16,
            3 => self.cta = (self.cta & 0xFF) | ((v as u16 & 1) << 8),
            4 => self.set((self.ram[self.cta as usize] & 0x100) | v as u16),
            5 => {
                self.set((self.ram[self.cta as usize] & 0xFF) | ((v as u16 & 1) << 8));
                self.cta = (self.cta + 1) & 0x1FF;
            }
            _ => {}
        }
    }

    fn set(&mut self, c: u16) {
        let i = self.cta as usize;
        self.ram[i] = c;
        self.rgb[i] = rgba(c);
    }

    /// A read; `None` for the ports that do not drive the data bus.
    pub fn read(&mut self, port: u32) -> Option<u8> {
        match port & 7 {
            4 => Some(self.ram[self.cta as usize] as u8),
            5 => {
                let v = (self.ram[self.cta as usize] >> 8) as u8 | 0xFE;
                self.cta = (self.cta + 1) & 0x1FF;
                Some(v)
            }
            _ => None,
        }
    }
}
