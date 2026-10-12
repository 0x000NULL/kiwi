//! The HuC6270 video display controller (HuC6270 manual H7-2 to H7-25).
//!
//! Ports (physical $1FE000-$1FE3FF, A1-A0): 0 the address register (write) / status register
//! (read), 2 and 3 the low and high byte of the selected register. VRAM is 32K words (the PC
//! Engine's 64 KB).
//!
//! M0 scope: the register file, VRAM access through MAWR/MARR/VWR/VRR with the CR increment,
//! the status register and its interrupt line, the vertical timing from VPR/VDW/VCR with the
//! raster counter (64 on the first display line, H7-7) and the VBlank interrupt, VRAM-SATB DMA,
//! and the background drawn line by line. Sprites, VRAM-VRAM DMA timing and the horizontal
//! timing are M2.

#[cfg(feature = "savestate")]
use serde::{Deserialize, Serialize};

pub const VRAM_WORDS: usize = 0x8000;

/// Status register bits (H7-4).
pub const SR_CR: u8 = 0x01;
pub const SR_OR: u8 = 0x02;
pub const SR_RR: u8 = 0x04;
pub const SR_DS: u8 = 0x08;
pub const SR_DV: u8 = 0x10;
pub const SR_VD: u8 = 0x20;
pub const SR_BSY: u8 = 0x40;

/// Control register (R05) bits.
pub const CR_CC: u16 = 0x01;
pub const CR_OC: u16 = 0x02;
pub const CR_RC: u16 = 0x04;
pub const CR_VC: u16 = 0x08;
pub const CR_SB: u16 = 0x40;
pub const CR_BB: u16 = 0x80;

#[derive(Clone)]
#[cfg_attr(feature = "savestate", derive(Serialize, Deserialize))]
pub struct Vdc {
    pub vram: Vec<u16>,
    /// The sprite attribute table buffer (64 sprites x 4 words).
    #[cfg_attr(feature = "savestate", serde(with = "crate::serde_big"))]
    pub satb: [u16; 256],
    /// AR: the selected register (0-31).
    pub ar: u8,
    pub status: u8,
    pub mawr: u16,
    pub marr: u16,
    /// The VRAM data read latch (VRR).
    pub vrr: u16,
    /// The VRAM data write latch (VWR); its low byte waits for the high byte's write.
    pub vwr: u16,
    pub cr: u16,
    pub rcr: u16,
    pub bxr: u16,
    pub byr: u16,
    pub mwr: u16,
    pub hsr: u16,
    pub hdr: u16,
    pub vpr: u16,
    pub vdw: u16,
    pub vcr: u16,
    pub dcr: u16,
    pub sour: u16,
    pub desr: u16,
    pub lenr: u16,
    /// DVSSR: the SATB transfer's source.
    pub dvssr: u16,
    /// A VRAM-SATB transfer waits for the next VBlank (DVSSR written, or DCR auto-repeat).
    satb_pending: bool,
    /// The raster counter (64 on the first display line).
    pub raster: u16,
    /// The background's vertical position for the line being drawn.
    bg_y: u16,
    /// The frame's display window: the first display line and the line after the last.
    disp_start: u32,
    disp_end: u32,
}

impl Default for Vdc {
    fn default() -> Self {
        Vdc {
            vram: vec![0; VRAM_WORDS],
            satb: [0; 256],
            ar: 0,
            status: 0,
            mawr: 0,
            marr: 0,
            vrr: 0,
            vwr: 0,
            cr: 0,
            rcr: 0,
            bxr: 0,
            byr: 0,
            mwr: 0,
            hsr: 0,
            hdr: 0,
            vpr: 0,
            vdw: 0,
            vcr: 0,
            dcr: 0,
            sour: 0,
            desr: 0,
            lenr: 0,
            dvssr: 0,
            satb_pending: false,
            raster: 0,
            bg_y: 0,
            disp_start: 0,
            disp_end: 0,
        }
    }
}

impl Vdc {
    /// The interrupt line (IRQ1): any status flag that is set.
    pub fn irq(&self) -> bool {
        self.status & (SR_CR | SR_OR | SR_RR | SR_DS | SR_DV | SR_VD) != 0
    }

    /// The MAWR/MARR increment from CR bits 11-12 (H7-7).
    fn increment(&self) -> u16 {
        match self.cr >> 11 & 3 {
            0 => 1,
            1 => 0x20,
            2 => 0x40,
            _ => 0x80,
        }
    }

    fn vram_read(&self, addr: u16) -> u16 {
        self.vram[addr as usize & (VRAM_WORDS - 1)]
    }

    /// Writes beyond the PC Engine's 32K words are dropped (docs/COMPAT.md "VDC").
    fn vram_write(&mut self, addr: u16, v: u16) {
        if (addr as usize) < VRAM_WORDS {
            self.vram[addr as usize] = v;
        }
    }

    pub fn read(&mut self, port: u32) -> u8 {
        match port & 3 {
            0 | 1 => {
                let s = self.status;
                self.status &= SR_BSY;
                s
            }
            2 => {
                if self.ar == 2 {
                    self.vrr as u8
                } else {
                    0
                }
            }
            _ => {
                if self.ar == 2 {
                    let v = (self.vrr >> 8) as u8;
                    self.marr = self.marr.wrapping_add(self.increment());
                    self.vrr = self.vram_read(self.marr);
                    v
                } else {
                    0
                }
            }
        }
    }

    pub fn write(&mut self, port: u32, v: u8) {
        match port & 3 {
            0 | 1 => self.ar = v & 0x1F,
            2 => self.write_reg(false, v),
            _ => self.write_reg(true, v),
        }
    }

    fn write_reg(&mut self, high: bool, v: u8) {
        fn set(r: &mut u16, high: bool, v: u8) {
            *r = if high { (*r & 0x00FF) | (v as u16) << 8 } else { (*r & 0xFF00) | v as u16 };
        }
        match self.ar {
            0x00 => set(&mut self.mawr, high, v),
            0x01 => {
                set(&mut self.marr, high, v);
                if high {
                    self.vrr = self.vram_read(self.marr);
                }
            }
            0x02 => {
                set(&mut self.vwr, high, v);
                if high {
                    self.vram_write(self.mawr, self.vwr);
                    self.mawr = self.mawr.wrapping_add(self.increment());
                }
            }
            0x05 => set(&mut self.cr, high, v),
            0x06 => set(&mut self.rcr, high, v),
            0x07 => set(&mut self.bxr, high, v),
            0x08 => {
                set(&mut self.byr, high, v);
                // H7-7: a write during display shows from the next line, as BYR + 1.
                self.bg_y = self.byr;
            }
            0x09 => set(&mut self.mwr, high, v),
            0x0A => set(&mut self.hsr, high, v),
            0x0B => set(&mut self.hdr, high, v),
            0x0C => set(&mut self.vpr, high, v),
            0x0D => set(&mut self.vdw, high, v),
            0x0E => set(&mut self.vcr, high, v),
            0x0F => set(&mut self.dcr, high, v),
            0x10 => set(&mut self.sour, high, v),
            0x11 => set(&mut self.desr, high, v),
            0x12 => {
                set(&mut self.lenr, high, v);
                if high {
                    self.vram_dma();
                }
            }
            0x13 => {
                set(&mut self.dvssr, high, v);
                if high {
                    self.satb_pending = true;
                }
            }
            _ => {}
        }
    }

    /// VRAM-VRAM block transfer (H7-11, H7-12): LENR + 1 words, DCR bits 2-3 choosing the
    /// directions. Done at once for now (its VBlank-only timing is M2); DV and its interrupt
    /// (DCR bit 1) at the end.
    fn vram_dma(&mut self) {
        let n = self.lenr as u32 + 1;
        let (ds, dd): (u16, u16) = (if self.dcr & 4 != 0 { 0xFFFF } else { 1 }, if self.dcr & 8 != 0 { 0xFFFF } else { 1 });
        for _ in 0..n {
            let w = self.vram_read(self.sour);
            self.vram_write(self.desr, w);
            self.sour = self.sour.wrapping_add(ds);
            self.desr = self.desr.wrapping_add(dd);
        }
        self.lenr = 0xFFFF;
        if self.dcr & 2 != 0 {
            self.status |= SR_DV;
        }
    }

    /// Vertical layout for the frame starting now (H7-10, H7-11): VSW + 1 sync lines, VDS + 2 back
    /// porch lines, then VDW + 1 display lines.
    pub fn start_frame(&mut self) {
        let vsw = (self.vpr & 0x1F) as u32;
        let vds = (self.vpr >> 8) as u32;
        self.disp_start = vsw + 1 + vds + 2;
        self.disp_end = self.disp_start + (self.vdw & 0x1FF) as u32 + 1;
    }

    /// The display window of this frame, in frame lines.
    pub fn display_lines(&self) -> (u32, u32) {
        (self.disp_start, self.disp_end)
    }

    /// Runs the start of frame line `line`: the raster counter and its interrupt, the VBlank
    /// interrupt and SATB transfer, and the background of a display line into `out` (9-bit
    /// colour-table indices, `width` of them). Returns true when the line was a display line.
    pub fn line(&mut self, line: u32, out: &mut [u16]) -> bool {
        if line == self.disp_start {
            self.raster = 64;
            self.bg_y = self.byr;
        } else {
            self.raster = (self.raster + 1) & 0x3FF;
            self.bg_y = self.bg_y.wrapping_add(1);
        }
        if self.raster == (self.rcr & 0x3FF) && self.cr & CR_RC != 0 {
            self.status |= SR_RR;
        }
        if line == self.disp_end {
            if self.cr & CR_VC != 0 {
                self.status |= SR_VD;
            }
            if self.satb_pending || self.dcr & 0x10 != 0 {
                self.satb_pending = false;
                for i in 0..256 {
                    self.satb[i] = self.vram_read(self.dvssr.wrapping_add(i as u16));
                }
                if self.dcr & 1 != 0 {
                    self.status |= SR_DS;
                }
            }
        }
        if line < self.disp_start || line >= self.disp_end {
            return false;
        }
        self.draw_background(out);
        true
    }

    /// The virtual screen size in characters (MWR bits 4-6, H7-9).
    fn screen(&self) -> (u16, u16) {
        let w = match self.mwr >> 4 & 3 {
            0 => 32,
            1 => 64,
            _ => 128,
        };
        let h = if self.mwr & 0x40 != 0 { 64 } else { 32 };
        (w, h)
    }

    fn draw_background(&mut self, out: &mut [u16]) {
        let width = (((self.hdr & 0x7F) as usize + 1) * 8).min(out.len());
        out[..width].fill(0);
        // Past the display width the VCE shows the border: colour $100 (the Tech Notes, p. 1).
        out[width..].fill(0x100);
        if self.cr & CR_BB == 0 {
            return;
        }
        let (sw, sh) = self.screen();
        let vy = self.bg_y & (sh * 8 - 1);
        let row = (vy >> 3) * sw;
        let fine_y = vy & 7;
        for (x, px) in out[..width].iter_mut().enumerate() {
            let vx = self.bxr.wrapping_add(x as u16) & (sw * 8 - 1);
            let bat = self.vram_read(row + (vx >> 3));
            let tile = bat & 0x0FFF;
            let addr = (tile << 4) + fine_y;
            let p01 = self.vram_read(addr);
            let p23 = self.vram_read(addr + 8);
            let bit = 7 - (vx & 7);
            let c = (p01 >> bit & 1) | (p01 >> (bit + 8) & 1) << 1 | (p23 >> bit & 1) << 2 | (p23 >> (bit + 8) & 1) << 3;
            if c != 0 {
                *px = (bat >> 12) << 4 | c;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(v: &mut Vdc, r: u8, w: u16) {
        v.write(0, r);
        v.write(2, w as u8);
        v.write(3, (w >> 8) as u8);
    }

    #[test]
    fn vram_write_and_read_with_increment() {
        let mut v = Vdc::default();
        reg(&mut v, 5, 1 << 11); // increment 32
        reg(&mut v, 0, 0x100);
        reg(&mut v, 2, 0x1234);
        reg(&mut v, 2, 0x5678);
        assert_eq!(v.vram[0x100], 0x1234);
        assert_eq!(v.vram[0x120], 0x5678);
        reg(&mut v, 1, 0x100);
        v.write(0, 2);
        assert_eq!((v.read(2), v.read(3)), (0x34, 0x12));
        assert_eq!((v.read(2), v.read(3)), (0x78, 0x56));
    }

    #[test]
    fn vblank_status_and_clear_on_read() {
        let mut v = Vdc::default();
        reg(&mut v, 5, CR_VC);
        reg(&mut v, 0x0C, 0x0F02); // VSW 2, VDS 15: display from line 20
        reg(&mut v, 0x0D, 239);
        v.start_frame();
        assert_eq!(v.display_lines(), (20, 260));
        let mut buf = [0u16; 512];
        for line in 0..260 {
            v.line(line, &mut buf);
            assert!(!v.irq());
        }
        v.line(260, &mut buf);
        assert!(v.irq());
        assert_eq!(v.read(0) & SR_VD, SR_VD);
        assert!(!v.irq());
    }

    #[test]
    fn raster_counter_starts_at_64() {
        let mut v = Vdc::default();
        reg(&mut v, 5, CR_RC);
        reg(&mut v, 6, 64 + 10);
        reg(&mut v, 0x0C, 0x0F02);
        reg(&mut v, 0x0D, 239);
        v.start_frame();
        let mut buf = [0u16; 512];
        for line in 0..=29 {
            v.line(line, &mut buf);
        }
        assert!(!v.irq());
        v.line(30, &mut buf);
        assert!(v.irq());
    }
}
