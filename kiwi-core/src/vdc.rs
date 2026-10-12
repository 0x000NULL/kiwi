//! The HuC6270 video display controller (HuC6270 manual H7-2 to H7-25).
//!
//! Ports (physical $1FE000-$1FE3FF, A1-A0): 0 the address register (write) / status register
//! (read), 2 and 3 the low and high byte of the selected register. VRAM is 32K words (the PC
//! Engine's 64 KB).
//!
//! The register file, VRAM access through MAWR/MARR/VWR/VRR with the CR increment, the status
//! register and its interrupt line, the vertical timing from VPR/VDW with the raster counter (64
//! on the first display line, H7-7), VBlank, VRAM-SATB and VRAM-VRAM DMA, and each display line
//! drawn at its start: the background, the sprites, the display window placed by HSR/HDR in the
//! picture the bus asks for. The VDC's own horizontal timing (when in the line the interrupts
//! fire, the sprite fetch limits of H7-19's table) is M7.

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
    /// A VRAM-VRAM transfer waits for VBlank.
    dma_pending: bool,
    /// Between the end of the display and the end of the frame.
    pub in_vblank: bool,
    /// The frame line where VBlank starts: the line after the display, or the next-to-last line
    /// of the frame when the display runs past it (pcetech.txt 5.).
    vblank_line: u32,
    /// The frame line where the SATB transfer's DS flag rises: the last display line + 4
    /// (pcetech.txt 5.4), in the next frame when that runs past this one; or never.
    ds_line: u32,
    /// Lines in the current frame.
    frame_lines: u32,
    /// Burst mode, latched at the start of the frame: BB and SB both clear then (pcetech.txt 5.1,
    /// CR; clearing them during the display does not start it).
    pub burst: bool,
    #[cfg_attr(feature = "savestate", serde(skip))]
    line_buf: Vec<u16>,
    #[cfg_attr(feature = "savestate", serde(skip))]
    sprite_buf: Vec<u16>,
    #[cfg_attr(feature = "savestate", serde(skip))]
    sprite0_buf: Vec<bool>,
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
            dma_pending: false,
            in_vblank: false,
            vblank_line: 0,
            ds_line: u32::MAX,
            frame_lines: 262,
            burst: false,
            line_buf: vec![0; MAX_DISPLAY],
            sprite_buf: vec![0; MAX_DISPLAY],
            sprite0_buf: vec![false; MAX_DISPLAY],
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
        // pcetech.txt 5.: $0001 reads $00; with any register but VRR selected, $0002/$0003 read
        // the read buffer and $0003 leaves MARR alone.
        match port & 3 {
            0 => {
                let s = self.status;
                self.status &= SR_BSY;
                s
            }
            1 => 0,
            2 => self.vrr as u8,
            _ => {
                let v = (self.vrr >> 8) as u8;
                if self.ar == 2 {
                    self.marr = self.marr.wrapping_add(self.increment());
                    self.vrr = self.vram_read(self.marr);
                }
                v
            }
        }
    }

    /// A write: $0000 the register select, $0001 nothing (pcetech.txt 5.), $0002/$0003 the
    /// selected register's low and high byte.
    pub fn write(&mut self, port: u32, v: u8) {
        match port & 3 {
            0 => self.ar = v & 0x1F,
            1 => {}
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
                    self.dma_pending = true;
                    if self.in_vblank || self.burst {
                        self.vram_dma();
                    }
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
    /// directions; DV and its interrupt (DCR bit 1) at the end. The manual: the transfer "can be
    /// performed during a vertical blanking period or in the burst mode", so a write to LENR's
    /// high byte during display waits for the next VBlank; in VBlank or burst mode it runs at
    /// once. Its duration within VBlank is M7.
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
        self.dma_pending = false;
        if self.dcr & 2 != 0 {
            self.status |= SR_DV;
        }
    }

    /// Vertical layout for the frame starting now (H7-10, H7-11): VSW + 1 sync lines, VDS + 2 back
    /// porch lines, then VDW + 1 display lines; `frame_lines` lines in all. Burst mode is
    /// latched here (pcetech.txt 5.1).
    pub fn start_frame(&mut self, frame_lines: u32) {
        let vsw = (self.vpr & 0x1F) as u32;
        let vds = (self.vpr >> 8) as u32;
        self.disp_start = vsw + 1 + vds + 2;
        self.disp_end = self.disp_start + (self.vdw & 0x1FF) as u32 + 1;
        self.vblank_line = self.disp_end.min(frame_lines - 2);
        self.frame_lines = frame_lines;
        self.in_vblank = false;
        self.burst = self.cr & (CR_BB | CR_SB) == 0;
    }

    /// The display window of this frame, in frame lines.
    pub fn display_lines(&self) -> (u32, u32) {
        (self.disp_start, self.disp_end)
    }

    /// The dot, counted from the start of horizontal sync, where the display begins: HSW + 1
    /// sync characters and HDS + 1 back porch characters of 8 dots (H7-9).
    pub fn display_start_dot(&self) -> u32 {
        ((self.hsr & 0x1F) as u32 + 1 + (self.hsr >> 8 & 0x7F) as u32 + 1) * 8
    }

    /// The display width in dots: HDW + 1 characters (H7-10).
    pub fn display_width(&self) -> u32 {
        ((self.hdr & 0x7F) as u32 + 1) * 8
    }

    /// Runs the start of frame line `line`: the raster counter and its interrupt, VBlank (its
    /// interrupt, the SATB transfer, a waiting VRAM-VRAM transfer), and for a display line the
    /// picture. `out` is the picture's row: `out.len()` pixels starting `pic_dot` dots after
    /// horizontal sync, as 9-bit colour-table indices; dots outside the display get the border
    /// ($100, H7-18). Returns true when the line was a display line.
    pub fn line(&mut self, line: u32, out: &mut [u16], pic_dot: u32) -> bool {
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
        if line == self.vblank_line {
            self.in_vblank = true;
            if self.cr & CR_VC != 0 {
                self.status |= SR_VD;
            }
            if self.satb_pending || self.dcr & 0x10 != 0 {
                self.satb_pending = false;
                for i in 0..256 {
                    self.satb[i] = self.vram_read(self.dvssr.wrapping_add(i as u16));
                }
                // pcetech.txt 5.4: the end interrupt comes four lines after the last display line
                // (last line $DF: DS at $E3), so three after VBlank starts.
                self.ds_line = (line + 3) % self.frame_lines;
            }
            if self.dma_pending {
                self.vram_dma();
            }
        }
        if line == self.ds_line {
            self.ds_line = u32::MAX;
            if self.dcr & 1 != 0 {
                self.status |= SR_DS;
            }
        }
        if line < self.disp_start || line >= self.disp_end {
            return false;
        }
        let width = (self.display_width() as usize).min(MAX_DISPLAY);
        let mut buf = std::mem::take(&mut self.line_buf);
        buf.resize(MAX_DISPLAY, 0);
        if self.burst {
            // Burst mode (H7-6): SPBG high, VD7-VD0 low: colour $100 across the display.
            buf[..width].fill(0x100);
        } else {
            self.draw_background(&mut buf[..width]);
            if self.cr & CR_SB != 0 {
                self.draw_sprites(&mut buf[..width]);
            }
        }
        let start = self.display_start_dot();
        for (x, px) in out.iter_mut().enumerate() {
            let dot = pic_dot + x as u32;
            *px = if dot >= start && dot < start + width as u32 { buf[(dot - start) as usize] } else { 0x100 };
        }
        self.line_buf = buf;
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

    /// The background into `out` (H7-14 to H7-18): colour-table indices CG COLOR * 16 + the
    /// pattern colour, 0 where the pattern colour is 0. With BB clear, all 0.
    fn draw_background(&self, out: &mut [u16]) {
        out.fill(0);
        if self.cr & CR_BB == 0 {
            return;
        }
        let (sw, sh) = self.screen();
        let vy = self.bg_y & (sh * 8 - 1);
        let row = (vy >> 3) * sw;
        let fine_y = vy & 7;
        let mut x = 0usize;
        let mut vx = self.bxr & (sw * 8 - 1);
        while x < out.len() {
            let bat = self.vram_read(row + (vx >> 3));
            let pal = (bat >> 12) << 4;
            let addr = ((bat & 0x0FFF) << 4) + fine_y;
            let p01 = self.vram_read(addr);
            let p23 = self.vram_read(addr + 8);
            // The rest of this character, from its column (vx & 7).
            for bit in (0..8 - (vx & 7)).rev() {
                if x >= out.len() {
                    break;
                }
                let c = (p01 >> bit & 1) | (p01 >> (bit + 8) & 1) << 1 | (p23 >> bit & 1) << 2 | (p23 >> (bit + 8) & 1) << 3;
                if c != 0 {
                    out[x] = pal | c;
                }
                x += 1;
            }
            vx = (vx | 7).wrapping_add(1) & (sw * 8 - 1);
        }
    }

    /// How many SATB entries the VDC searches for a line, and how many sprite cells it can fetch
    /// in the horizontal blank (H7-19's table, by MWR's sprite access mode SM, bits 3-2, H7-8):
    /// with d = HDW + 1 display characters and e = HDE + HSW + HDS + 3 blanking characters, it
    /// searches all 64 entries when d >= 32, otherwise 2d + 1 (SM 00, 01) or 2d (SM 10, 11); it
    /// fetches 2(e - 2) cells (SM 00, 01), e - 2 (SM 10) or (e - 2) / 2 (SM 11), never more than
    /// 16. The standard settings (d = 32, e = 11) give 64 and 16; R-Type's (SM 10, e = 16), 14.
    pub fn sprite_limits(&self) -> (usize, usize) {
        let d = (self.hdr & 0x7F) as usize + 1;
        let e = (self.hdr >> 8 & 0x7F) as usize + (self.hsr & 0x1F) as usize + (self.hsr >> 8 & 0x7F) as usize + 3;
        let sm = self.mwr >> 2 & 3;
        let searched = if d >= 32 {
            64
        } else if sm >= 2 {
            2 * d
        } else {
            2 * d + 1
        };
        let fetched = match sm {
            0 | 1 => 2 * e.saturating_sub(2),
            2 => e.saturating_sub(2),
            _ => e.saturating_sub(2) / 2,
        };
        (searched.min(64), fetched.min(16))
    }

    /// The sprites on this line over `out` (H7-19 to H7-24). Raster line r shows sprite rows
    /// r - Y (Y counts from 64 at the first display line, X from 32 at the first display dot).
    /// The cells found in SATB order are shown, up to [`Vdc::sprite_limits`] (16 at the standard
    /// settings; a 32-wide sprite is two cells, and with one cell left only its left half shows,
    /// pcetech.txt 5.3); one more sets OR (H7-4, H7-19). A lower SATB index is in front. SPBG
    /// (attribute bit 7) set puts a sprite in front of the background. Sprite 0 over another
    /// sprite's opaque dot sets CR.
    fn draw_sprites(&mut self, out: &mut [u16]) {
        let (searched, fetched) = self.sprite_limits();
        let fetched = fetched as i32;
        let r = self.raster as i32;
        // The sprite pixels of this line, the front sprite's: 0 = none; bit 9 = SPBG.
        let mut line = std::mem::take(&mut self.sprite_buf);
        line.clear();
        line.resize(out.len(), 0);
        let mut zero = std::mem::take(&mut self.sprite0_buf);
        zero.clear();
        zero.resize(out.len(), false);
        let mut cells = 0;
        let mut collided = false;
        for i in 0..searched {
            let y = (self.satb[i * 4] & 0x3FF) as i32;
            let attr = self.satb[i * 4 + 3];
            let height = match attr >> 12 & 3 {
                0 => 16,
                1 | 2 => 32,
                _ => 64,
            };
            let row = r - y;
            if row < 0 || row >= height {
                continue;
            }
            let wide = attr & 0x100 != 0;
            let mut n: i32 = if wide { 2 } else { 1 };
            if cells + n > fetched {
                if self.cr & CR_OC != 0 {
                    self.status |= SR_OR;
                }
                if cells + 1 != fetched {
                    break;
                }
                // one cell left: a 32-wide sprite's left half (pcetech.txt 5.3)
                n = 1;
            }
            cells += n;
            let x0 = (self.satb[i * 4 + 1] & 0x3FF) as i32 - 32;
            let row = if attr & 0x8000 != 0 { height - 1 - row } else { row };
            let mut index = self.satb[i * 4 + 2] >> 1 & 0x3FF;
            if wide {
                index &= !1;
            }
            index &= match height {
                32 => !2,
                64 => !6,
                _ => !0,
            };
            index |= ((row >> 4) as u16) << 1;
            let flip_x = attr & 0x800 != 0;
            let pal = 0x100 | (attr & 0x0F) << 4;
            let front = attr & 0x80 != 0;
            for col in 0..n {
                let full: i32 = if wide { 2 } else { 1 };
                let cell = index | if flip_x { (full - 1 - col) as u16 } else { col as u16 };
                let addr = (cell << 6) + (row & 15) as u16;
                let p = [self.vram_read(addr), self.vram_read(addr + 16), self.vram_read(addr + 32), self.vram_read(addr + 48)];
                for px in 0..16 {
                    let sx = x0 + col * 16 + px;
                    if sx < 0 || sx >= out.len() as i32 {
                        continue;
                    }
                    let bit = if flip_x { px } else { 15 - px };
                    let c = (p[0] >> bit & 1) | (p[1] >> bit & 1) << 1 | (p[2] >> bit & 1) << 2 | (p[3] >> bit & 1) << 3;
                    if c == 0 {
                        continue;
                    }
                    let sx = sx as usize;
                    if i == 0 {
                        zero[sx] = true;
                    } else if zero[sx] {
                        collided = true;
                    }
                    if line[sx] == 0 {
                        line[sx] = pal | c | if front { 0x200 } else { 0 };
                    }
                }
            }
        }
        if collided && self.cr & CR_CC != 0 {
            self.status |= SR_CR;
        }
        for (o, &s) in out.iter_mut().zip(line.iter()) {
            if s != 0 && (s & 0x200 != 0 || *o & 0x0F == 0) {
                *o = s & 0x1FF;
            }
        }
        self.sprite_buf = line;
        self.sprite0_buf = zero;
    }
}

/// The widest display the VDC can be set to: HDW = 127, 128 characters.
pub const MAX_DISPLAY: usize = 1024;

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
        v.start_frame(262);
        assert_eq!(v.display_lines(), (20, 260));
        let mut buf = [0u16; 512];
        for line in 0..260 {
            v.line(line, &mut buf, 0);
            assert!(!v.irq());
        }
        v.line(260, &mut buf, 0);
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
        v.start_frame(262);
        let mut buf = [0u16; 512];
        for line in 0..=29 {
            v.line(line, &mut buf, 0);
        }
        assert!(!v.irq());
        v.line(30, &mut buf, 0);
        assert!(v.irq());
    }

    #[test]
    fn port_1_and_the_read_buffer() {
        // pcetech.txt 5.: $0001 reads $00 and ignores writes; with another register than VRR
        // selected, $0002/$0003 return the read buffer and leave MARR alone.
        let mut v = Vdc::default();
        v.vram[0x10] = 0xBEEF;
        v.vram[0x11] = 0x1234;
        reg(&mut v, 1, 0x10); // MARR: the buffer holds $BEEF
        v.write(1, 5);
        assert_eq!(v.ar, 1, "a write to $0001 selects nothing");
        assert_eq!(v.read(1), 0);
        reg(&mut v, 5, 0); // CR selected
        assert_eq!((v.read(2), v.read(3)), (0xEF, 0xBE));
        assert_eq!(v.marr, 0x10, "MARR unchanged");
        v.write(0, 2);
        assert_eq!((v.read(2), v.read(3)), (0xEF, 0xBE));
        assert_eq!((v.marr, v.vrr), (0x11, 0x1234), "VRR's high byte advances MARR");
    }

    #[test]
    fn satb_dma_ends_four_lines_after_the_display() {
        // pcetech.txt 5.4: last display line $DF, DS at $E3: four lines after the last display
        // line, three after VBlank.
        let mut buf = [0u16; 512];
        let mut w = Vdc::default();
        reg(&mut w, 0x0C, 0x0F02);
        reg(&mut w, 0x0D, 223); // 224 display lines, 20..=243: VBlank at 244, DS at 247
        reg(&mut w, 0x0F, 1);
        reg(&mut w, 0x13, 0x100);
        w.start_frame(263);
        for line in 0..=246 {
            w.line(line, &mut buf, 0);
        }
        assert_eq!(w.status & SR_DS, 0);
        w.line(247, &mut buf, 0);
        assert_eq!(w.status & SR_DS, SR_DS);
        // a 240-line display ending at line 259 of a 262-line frame: DS on line 1 of the next
        reg(&mut w, 0x0D, 239);
        reg(&mut w, 0x13, 0x100);
        w.read(0);
        w.start_frame(262);
        for line in 0..262 {
            w.line(line, &mut buf, 0);
        }
        assert_eq!(w.status & SR_DS, 0);
        w.start_frame(262);
        w.line(0, &mut buf, 0);
        assert_eq!(w.status & SR_DS, 0);
        w.line(1, &mut buf, 0);
        assert_eq!(w.status & SR_DS, SR_DS);
    }

    #[test]
    fn vblank_comes_by_the_next_to_last_line() {
        // pcetech.txt 5.: a display running past the frame still raises VBlank on the frame's
        // next-to-last line.
        let mut v = Vdc::default();
        reg(&mut v, 5, CR_VC);
        reg(&mut v, 0x0C, 0x0F02);
        reg(&mut v, 0x0D, 0x1FF);
        v.start_frame(262);
        let mut buf = [0u16; 512];
        for line in 0..260 {
            v.line(line, &mut buf, 0);
        }
        assert!(!v.irq());
        v.line(260, &mut buf, 0);
        assert!(v.irq());
    }

    #[test]
    fn burst_mode_is_latched_at_the_frame_start() {
        // pcetech.txt 5.1: BB and SB clear when the frame starts: colour $100 for the whole frame;
        // clearing them during the display gives the backdrop ($000), not burst mode.
        let mut v = Vdc::default();
        reg(&mut v, 0x0C, 0x0F02);
        reg(&mut v, 0x0D, 239);
        reg(&mut v, 0x0B, 0x001F);
        reg(&mut v, 0x0A, 0x0202);
        v.start_frame(262);
        let mut buf = [0u16; 256];
        v.line(20, &mut buf, 48);
        assert_eq!(buf[100], 0x100, "burst");
        reg(&mut v, 5, CR_BB);
        v.line(21, &mut buf, 48);
        assert_eq!(buf[100], 0x100, "still burst until the next frame");
        v.start_frame(262);
        reg(&mut v, 5, 0);
        v.line(20, &mut buf, 48);
        assert_eq!(buf[100], 0x000, "cleared during the frame: the backdrop");
    }

    #[test]
    fn sprite_limits_follow_h7_19() {
        let mut v = Vdc::default();
        reg(&mut v, 0x0A, 0x0202); // HSW 2, HDS 2
        reg(&mut v, 0x0B, 0x041F); // HDW 31 (d = 32), HDE 4: e = 4 + 2 + 2 + 3 = 11
        assert_eq!(v.sprite_limits(), (64, 16));
        reg(&mut v, 0x0B, 0x040F); // d = 16: 2d + 1 searched
        assert_eq!(v.sprite_limits(), (33, 16));
        reg(&mut v, 0x09, 0x08); // SM 10: 2d searched, e - 2 fetched
        assert_eq!(v.sprite_limits(), (32, 9));
        reg(&mut v, 0x09, 0x0C); // SM 11: (e - 2) / 2
        assert_eq!(v.sprite_limits(), (32, 4));
        reg(&mut v, 0x09, 0x04); // SM 01: as 00
        reg(&mut v, 0x0B, 0x001F);
        reg(&mut v, 0x0A, 0x0000); // e = 3: 2(e - 2) = 2
        assert_eq!(v.sprite_limits(), (64, 2));
    }
}
