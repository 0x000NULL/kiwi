//! The PC Engine's bus: the physical memory map behind the HuC6280's MMU, the on-chip timer and
//! interrupt controller, the pad port, and the clock that drives the video chips.
//!
//! Physical map (HuC6280 Hardware Manual HB-9, HB-24):
//! - $000000-$0FFFFF (banks $00-$7F): the HuCard;
//! - $1EE000-$1EE7FF (bank $F7): 2 KB of backup RAM (BRAM), the Tennokoe 2 / TurboBooster
//!   Plus / CD unit's, readable and writable only while unlocked: a write to $1807 with bit 7
//!   set unlocks it, a read of $1803 locks it again (pcedocs pce_io "Extensions for the CD-ROM
//!   system", pcetech.txt 8.); locked, it reads $FF and ignores writes. Not mirrored: the rest
//!   of the bank reads $FF;
//! - $1F0000-$1F7FFF (banks $F8-$FB): the 8 KB work RAM, mirrored;
//! - $1FE000-$1FFFFF (bank $FF): I/O, decoded in 1 KB blocks: the VDC ($0000), the VCE
//!   ($0400), the PSG ($0800), the timer ($0C00), the pad port ($1000), the interrupt
//!   controller ($1400). Of the CD-ROM block ($1800), only the BRAM lock ($1803, $1807); the
//!   rest reads as $FF.
//!
//! Time: the master clock is 21.477 MHz; the CPU runs at master / 3 after CSH and master / 12
//! after CSL. A scan line is 1365 master clocks and a frame 262 lines (263 with VCE CR bit 2).
//! The timer's prescaler divides master / 3 by 1024 (HB-20).

use crate::card::Card;
use crate::cpu::{self, CpuBus};
use crate::psg::Psg;
use crate::vce::Vce;
use crate::vdc::Vdc;

#[cfg(feature = "savestate")]
use serde::{Deserialize, Serialize};

pub const MASTER_HZ: u32 = 21_477_270;
pub const LINE_CLOCKS: u32 = 1365;
/// Master clocks per timer count: (master / 3) / 1024.
pub const TIMER_CLOCKS: u32 = 3 * 1024;
/// The widest picture: the 10.74 MHz dot clock's 512 pixels.
pub const MAX_WIDTH: usize = 512;
/// The most lines a frame can have (VCE CR bit 2).
pub const MAX_LINES: usize = 263;
/// The backup RAM's size.
pub const BRAM_SIZE: usize = 0x800;

/// The pad's buttons, numbered as the Fruit Basket apps' 12-bit input mask (CORE-ABI "Input
/// mask": A B Select Start Right Left Up Down R L X Y): I on A, II on B, Run on Start; the
/// 6-button pad's III-VI will take R, L, X, Y (M5).
pub mod pad {
    pub const I: u16 = 1 << 0;
    pub const II: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const RUN: u16 = 1 << 3;
    pub const RIGHT: u16 = 1 << 4;
    pub const LEFT: u16 = 1 << 5;
    pub const UP: u16 = 1 << 6;
    pub const DOWN: u16 = 1 << 7;
    /// The Avenue Pad 6's extra buttons, on CORE-ABI's X, Y, L and R bits.
    pub const VI: u16 = 1 << 8;
    pub const V: u16 = 1 << 9;
    pub const III: u16 = 1 << 10;
    pub const IV: u16 = 1 << 11;
}

#[derive(Clone, Default)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Timer {
    pub reload: u8,
    pub counter: u8,
    pub enabled: bool,
    /// Master clocks toward the next count.
    pub prescale: u32,
}

#[derive(Clone)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Bus {
    #[cfg_attr(feature = "savestate", serde(skip))]
    pub card: Option<Card>,
    #[cfg_attr(feature = "savestate", serde(with = "crate::serde_big"))]
    pub ram: [u8; 0x2000],
    /// The backup RAM (2 KB), saved by the frontends as the game's battery save.
    pub bram: Vec<u8>,
    pub bram_unlocked: bool,
    /// BRAM written since the frontend last saved it.
    pub bram_dirty: bool,
    pub vdc: Vdc,
    pub vce: Vce,
    pub psg: Psg,
    pub timer: Timer,
    /// The interrupt disable register ($1402): IRQ2D, IRQ1D, TIQD.
    pub irq_disable: u8,
    /// The timer's interrupt request (TIQ).
    pub tiq: bool,
    /// Pad port: the select line (bit 0) and the clear line (bit 1) last written to $1000.
    pub pad_port: u8,
    /// An Avenue Pad 6 is plugged in (a host setting: older games misread it, pcedocs pce_io).
    pub six_button: bool,
    /// The Avenue Pad 6 is sending its second set: no directions (all four read pressed) and III,
    /// IV, V, VI in the button nibble.
    pub six_set: bool,
    /// Buttons held (the [`pad`] bits).
    pub buttons: u16,
    /// Port $1000 bit 6 reads 0 on a TurboGrafx-16 (US) and 1 on a PC Engine (Japan). The pcedocs
    /// page says the opposite; the US exit cards decide it: Bonk's Adventure (USA) reads $1000,
    /// ANDs #$40 and starts only when the result is zero (docs/COMPAT.md "Region").
    pub us_region: bool,
    /// The 512 KB page a paged card (`Card::paged`) shows at banks $40-$7F: the last of
    /// $001FF0-$001FF3 written.
    pub card_page: u8,
    pub fast: bool,
    /// The last byte on the CPU's internal data bus, which the timer, pad and interrupt registers'
    /// unused bits read back.
    pub io_latch: u8,
    /// Master clocks run since power-on.
    pub master: u64,
    /// Master clocks into the current line.
    line_clock: u32,
    /// The current line of the frame.
    pub line: u32,
    /// A frame has ended (the line counter wrapped) since this was last cleared.
    pub frame_done: bool,
    /// The picture: RGBA8888 (`vce::rgba`), `MAX_WIDTH` per line, one row per display line. Each
    /// line is converted through the colour table as it is drawn, so a colour changed during the
    /// frame shows from the next line on, not over the lines already drawn.
    #[cfg_attr(feature = "savestate", serde(skip, default = "blank_frame"))]
    pub frame: Vec<u32>,
    /// The line being drawn, as 9-bit colour-table indices.
    #[cfg_attr(feature = "savestate", serde(skip, default = "blank_line"))]
    line_buf: Vec<u16>,
    /// The display line in progress: its row in `frame` and width, and how many of its dots have
    /// been converted to RGB. A colour-table write during the line converts the dots the beam
    /// has passed with the old colours first, so raster colour changes land mid-line.
    #[cfg_attr(feature = "savestate", serde(skip))]
    line_open: Option<(usize, usize)>,
    #[cfg_attr(feature = "savestate", serde(skip))]
    line_done: usize,
    /// Display lines drawn into `frame` this frame, and in the last finished frame.
    pub lines_drawn: u32,
    pub last_lines: u32,
}

fn blank_frame() -> Vec<u32> {
    vec![0; MAX_WIDTH * MAX_LINES]
}

fn blank_line() -> Vec<u16> {
    vec![0; MAX_WIDTH]
}

impl Bus {
    pub fn new(card: Option<Card>) -> Bus {
        Bus {
            card,
            ram: [0; 0x2000],
            bram: vec![0; BRAM_SIZE],
            bram_unlocked: false,
            bram_dirty: false,
            vdc: Vdc::default(),
            vce: Vce::default(),
            psg: Psg::default(),
            timer: Timer::default(),
            irq_disable: 0,
            tiq: false,
            pad_port: 0,
            six_button: false,
            six_set: false,
            buttons: 0,
            us_region: false,
            card_page: 0,
            fast: false,
            io_latch: 0,
            master: 0,
            line_clock: 0,
            line: 0,
            frame_done: false,
            frame: blank_frame(),
            line_buf: blank_line(),
            line_open: None,
            line_done: 0,
            lines_drawn: 0,
            last_lines: 0,
        }
    }

    /// The pad port's read value (pcedocs pce_io): bits 0-3 the selected nibble, active low
    /// (select high: Up, Right, Down, Left; low: I, II, Select, Run), all low while the clear line
    /// is high; bits 4-5 high; bit 6 the region (0 US, 1 Japan); bit 7 high (no CD-ROM unit).
    fn pad_read(&self) -> u8 {
        let b = self.buttons;
        let held = if self.pad_port & 2 != 0 {
            0x0F
        } else if self.six_button && self.six_set {
            let bit = |m: u16, n: u8| if b & m != 0 { 1 << n } else { 0 };
            if self.pad_port & 1 != 0 { 0x0F } else { bit(pad::III, 0) | bit(pad::IV, 1) | bit(pad::V, 2) | bit(pad::VI, 3) }
        } else if self.pad_port & 1 != 0 {
            let bit = |m: u16, n: u8| if b & m != 0 { 1 << n } else { 0 };
            bit(pad::UP, 0) | bit(pad::RIGHT, 1) | bit(pad::DOWN, 2) | bit(pad::LEFT, 3)
        } else {
            b as u8 & 0x0F
        };
        let nibble = !held & 0x0F;
        0x80 | if self.us_region { 0 } else { 0x40 } | 0x30 | nibble
    }

    fn io_read(&mut self, addr: u32) -> u8 {
        let off = addr & 0x1FFF;
        let v = match off >> 10 {
            0 => return self.vdc.read(off),
            1 => return self.vce.read(off).unwrap_or(0xFF),
            2 => self.io_latch,
            3 => (self.io_latch & 0x80) | (self.timer.counter & 0x7F),
            4 => self.pad_read(),
            5 => match off & 3 {
                2 => (self.io_latch & 0xF8) | (self.irq_disable & 7),
                3 => (self.io_latch & 0xF8) | self.irq_request(),
                _ => self.io_latch,
            },
            6 => {
                if off & 0x0F == 0x03 {
                    self.bram_unlocked = false;
                }
                return 0xFF;
            }
            _ => return 0xFF,
        };
        self.io_latch = v;
        v
    }

    fn io_write(&mut self, addr: u32, v: u8) {
        let off = addr & 0x1FFF;
        match off >> 10 {
            0 => self.vdc.write(off, v),
            1 => {
                if off & 6 == 4 {
                    // a colour-table data write: the dots before the beam keep the old colour
                    let dot =
                        (self.line_clock as i64 - (self.vce.picture_start_dot() * self.vce.divider()) as i64) / self.vce.divider() as i64;
                    self.convert_line(dot.max(0) as usize);
                }
                self.vce.write(off, v)
            }
            2 => {
                self.io_latch = v;
                self.psg.sync(self.master);
                self.psg.write(off, v);
            }
            3 => {
                self.io_latch = v;
                if off & 1 == 0 {
                    self.timer.reload = v & 0x7F;
                } else {
                    let on = v & 1 != 0;
                    if on && !self.timer.enabled {
                        self.timer.counter = self.timer.reload;
                        self.timer.prescale = 0;
                    }
                    self.timer.enabled = on;
                }
            }
            4 => {
                self.io_latch = v;
                // the Avenue Pad 6 swaps its button sets each time a poll starts (CLR rising)
                if self.six_button && v & 2 != 0 && self.pad_port & 2 == 0 {
                    self.six_set = !self.six_set;
                }
                self.pad_port = v & 3;
            }
            5 => {
                self.io_latch = v;
                match off & 3 {
                    2 => self.irq_disable = v & 7,
                    3 => self.tiq = false,
                    _ => {}
                }
            }
            // pcetech.txt 8.: bit 7 of the value unlocks (Neutopia's $48, $75, $80: the last)
            6 if off & 0x0F == 0x07 && v & 0x80 != 0 => self.bram_unlocked = true,
            _ => {}
        }
    }

    /// The interrupt request register ($1403): IRQ2 (no source on a HuCard system), IRQ1 (the VDC),
    /// TIQ.
    fn irq_request(&self) -> u8 {
        (if self.vdc.irq() { cpu::IRQ1 } else { 0 }) | if self.tiq { cpu::TIQ } else { 0 }
    }

    fn advance_timer(&mut self, clocks: u32) {
        if !self.timer.enabled {
            return;
        }
        self.timer.prescale += clocks;
        while self.timer.prescale >= TIMER_CLOCKS {
            self.timer.prescale -= TIMER_CLOCKS;
            if self.timer.counter == 0 {
                self.timer.counter = self.timer.reload;
                self.tiq = true;
            } else {
                self.timer.counter -= 1;
            }
        }
    }

    /// Converts the open display line's dots up to `dot` (exclusive) through the colour table.
    fn convert_line(&mut self, dot: usize) {
        if let Some((row, width)) = self.line_open {
            let end = dot.min(width);
            if end > self.line_done {
                let rgb = &self.vce.rgb;
                let base = row * MAX_WIDTH;
                for x in self.line_done..end {
                    self.frame[base + x] = rgb[self.line_buf[x] as usize & 0x1FF];
                }
                self.line_done = end;
            }
        }
    }

    /// Ends the current line and starts the next one.
    fn next_line(&mut self) {
        self.convert_line(MAX_WIDTH);
        self.line_open = None;
        self.line += 1;
        if self.line >= self.vce.lines_per_frame() {
            self.line = 0;
            self.frame_done = true;
            self.last_lines = self.lines_drawn;
            self.lines_drawn = 0;
        }
        if self.line == 0 {
            self.vdc.start_frame(self.vce.lines_per_frame());
        }
        let row = self.lines_drawn as usize;
        let width = self.vce.width() as usize;
        if self.vdc.line(self.line, &mut self.line_buf[..width], self.vce.picture_start_dot()) && row + 1 < MAX_LINES {
            self.line_open = Some((row, width));
            self.line_done = 0;
            self.lines_drawn += 1;
        }
    }
}

impl CpuBus for Bus {
    fn read(&mut self, addr: u32) -> u8 {
        match addr >> 13 {
            0x00..=0x7F => self.card.as_ref().map_or(0xFF, |c| c.read_mapped(self.card_page, addr)),
            0xF7 if self.bram_unlocked && (addr as usize & 0x1FFF) < BRAM_SIZE => self.bram[addr as usize & (BRAM_SIZE - 1)],
            0xF8..=0xFB => self.ram[addr as usize & 0x1FFF],
            0xFF => self.io_read(addr),
            _ => 0xFF,
        }
    }

    fn write(&mut self, addr: u32, v: u8) {
        match addr >> 13 {
            0xF7 if self.bram_unlocked && (addr as usize & 0x1FFF) < BRAM_SIZE => {
                let a = addr as usize & (BRAM_SIZE - 1);
                if self.bram[a] != v {
                    self.bram[a] = v;
                    self.bram_dirty = true;
                }
            }
            0xF8..=0xFB => self.ram[addr as usize & 0x1FFF] = v,
            0xFF => self.io_write(addr, v),
            0x00 if addr & 0x1FFC == 0x1FF0 && self.card.as_ref().is_some_and(|c| c.paged()) => {
                self.card_page = (addr & 3) as u8;
            }
            _ => {}
        }
    }

    fn peek(&self, addr: u32) -> u8 {
        match addr >> 13 {
            0x00..=0x7F => self.card.as_ref().map_or(0xFF, |c| c.read_mapped(self.card_page, addr)),
            0xF8..=0xFB => self.ram[addr as usize & 0x1FFF],
            _ => 0xFF,
        }
    }

    fn tick(&mut self, cycles: u32) {
        let clocks = cycles * if self.fast { 3 } else { 12 };
        self.master += clocks as u64;
        self.advance_timer(clocks);
        self.line_clock += clocks;
        while self.line_clock >= LINE_CLOCKS {
            self.line_clock -= LINE_CLOCKS;
            self.next_line();
        }
    }

    fn irq(&self) -> u8 {
        self.irq_request() & !self.irq_disable
    }

    fn set_fast(&mut self, fast: bool) {
        self.fast = fast;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::CpuBus;

    const BRAM: u32 = 0xF7 << 13;
    const LOCK: u32 = (0xFF << 13) | 0x1803;
    const UNLOCK: u32 = (0xFF << 13) | 0x1807;

    /// One poll as games make it: CLR high then low (the set switch), then SEL 1 for the
    /// directions, SEL 0 for the buttons. Returns the two nibbles as read (active low).
    fn poll(b: &mut Bus) -> (u8, u8) {
        let pad = (0xFF << 13) | 0x1000;
        b.write(pad, 0x03);
        b.write(pad, 0x01);
        let dirs = b.read(pad) & 0x0F;
        b.write(pad, 0x00);
        (dirs, b.read(pad) & 0x0F)
    }

    #[test]
    fn the_avenue_pad_6_alternates_its_sets() {
        let mut b = Bus::new(None);
        b.buttons = pad::UP | pad::I | pad::III | pad::VI;
        // the 2-button pad: every poll the same, the extra buttons unseen
        assert_eq!(poll(&mut b), (0x0E, 0x0E));
        assert_eq!(poll(&mut b), (0x0E, 0x0E));
        b.six_button = true;
        let (a, c) = (poll(&mut b), poll(&mut b));
        let (normal, extra) = if a.0 == 0 { (c, a) } else { (a, c) };
        assert_eq!(normal, (0x0E, 0x0E), "UP; I");
        assert_eq!(extra, (0x00, 0x06), "all four directions low marks the set; III (bit 0) and VI (bit 3)");
        assert_ne!(poll(&mut b), poll(&mut b), "and they alternate");
    }

    #[test]
    fn a_colour_changed_mid_frame_shows_from_the_next_line() {
        // Lines are converted through the colour table as they are drawn: the backdrop (colour
        // $000) written between lines 30 and 31 colours the lines from 31 on only.
        let mut b = Bus::new(None);
        let io = 0xFF << 13;
        let vdc = |b: &mut Bus, r: u8, w: u16| {
            b.write(io, r);
            b.write(io | 2, w as u8);
            b.write(io | 3, (w >> 8) as u8);
        };
        vdc(&mut b, 0x05, 0x80); // background on
        vdc(&mut b, 0x0A, 0x0202);
        vdc(&mut b, 0x0B, 0x041F);
        vdc(&mut b, 0x0C, 0x0F02); // display from line 20
        vdc(&mut b, 0x0D, 239);
        let colour = |b: &mut Bus, c: u16| {
            b.write(io | 0x402, 0);
            b.write(io | 0x403, 0);
            b.write(io | 0x404, c as u8);
            b.write(io | 0x405, (c >> 8) as u8);
        };
        colour(&mut b, 0x007); // blue
        while !b.frame_done {
            b.tick(1);
        }
        b.frame_done = false;
        while b.line < 30 {
            b.tick(1);
        }
        colour(&mut b, 0x038); // red
        while !b.frame_done {
            b.tick(1);
        }
        let px = |row: usize| b.frame[row * MAX_WIDTH + 100];
        assert_eq!(px(5), crate::vce::rgba(0x007), "drawn before the write");
        assert_eq!(px(20), crate::vce::rgba(0x038), "drawn after it");
    }

    #[test]
    fn bram_locks() {
        let mut b = Bus::new(None);
        b.write(BRAM, 0xAA);
        assert_eq!(b.read(BRAM), 0xFF, "locked: reads $FF, ignores writes");
        assert!(!b.bram_dirty);
        b.write(UNLOCK - 1, 0x80);
        assert_eq!(b.read(BRAM), 0xFF, "only $1807 unlocks");
        b.write(UNLOCK, 0x48);
        assert_eq!(b.read(BRAM), 0xFF, "only a value with bit 7 set unlocks (pcetech.txt 8.)");
        b.write(UNLOCK, 0x80);
        assert_eq!(b.read(BRAM), 0x00);
        b.write(BRAM + 0x801, 0x37);
        assert_eq!(b.read(BRAM + 0x801), 0xFF, "not mirrored: past 2 KB the bank reads $FF");
        assert_eq!(b.read(BRAM + 1), 0x00, "and ignores writes");
        assert!(!b.bram_dirty);
        b.write(BRAM + 1, 0x48);
        assert_eq!(b.read(BRAM + 1), 0x48);
        assert!(b.bram_dirty);
        b.read(LOCK);
        assert_eq!(b.read(BRAM + 1), 0xFF);
        assert_eq!(b.bram[1], 0x48);
    }
}
