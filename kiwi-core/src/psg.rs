//! The PSG's registers (HuC6280 PSG manual). M0 keeps the register file so writes land
//! somewhere; the six wavetable channels, noise, LFO, DDA and the mixer are M4.

#[cfg(feature = "savestate")]
use serde::{Deserialize, Serialize};

#[derive(Clone, Default)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Psg {
    /// The registers $0800-$0809 as last written (channel-select register at 0).
    pub regs: [u8; 16],
}

impl Psg {
    pub fn write(&mut self, port: u32, v: u8) {
        self.regs[(port & 0x0F) as usize] = v;
    }
}
