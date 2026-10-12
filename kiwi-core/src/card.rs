//! HuCards: `.pce` images. A 512-byte copier header (an image whose length is 512 more than a
//! multiple of 8 KB) is stripped. TurboGrafx-16 (US) HuCards have their data lines in the
//! opposite order to the PC Engine's, so a raw dump of one reads every byte bit-reversed; such an
//! image is detected by its reset vector and turned around once at load.
//!
//! The reset sequence reads the vector through MPR7 = 0 (HB-18), so it is the last two bytes of
//! the first 8 KB bank, and the program starts in that bank at logical $E000-$FFFF. An image whose
//! vector points below $E000 as stored, but into $E000-$FFFF bit-reversed, is a reversed dump.

use std::fmt;

pub const BANK: usize = 0x2000;
/// HuCards occupy physical banks $00-$7F (1 MB of the 2 MB space).
pub const CARD_BANKS: usize = 0x80;
/// The largest HuCard (Street Fighter II' Champion Edition, with its mapper): 2.5 MB.
pub const MAX_SIZE: usize = 0x280000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardError {
    Empty,
    TooLarge(usize),
    /// Not a whole number of 8 KB banks after the header strip.
    BadSize(usize),
}

impl fmt::Display for CardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CardError::Empty => write!(f, "empty HuCard image"),
            CardError::TooLarge(n) => write!(f, "HuCard image too large ({n} bytes; the largest is {MAX_SIZE})"),
            CardError::BadSize(n) => write!(f, "HuCard image is {n} bytes, not a multiple of 8 KB"),
        }
    }
}

impl std::error::Error for CardError {}

/// What the loader found in the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct CardInfo {
    /// A 512-byte copier header was stripped.
    pub header: bool,
    /// The image was a raw TurboGrafx-16 dump (bit-reversed) and has been turned around.
    pub bit_reversed: bool,
}

#[derive(Clone)]
pub struct Card {
    pub rom: Vec<u8>,
    pub info: CardInfo,
    /// The ROM offset behind each physical bank $00-$7F.
    map: [u32; CARD_BANKS],
}

impl fmt::Debug for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Card").field("size", &self.rom.len()).field("info", &self.info).finish()
    }
}

/// Reverses the bit order of a byte (D0..D7 <-> D7..D0).
pub const fn reverse_bits(b: u8) -> u8 {
    b.reverse_bits()
}

fn vector_hi_ok(hi: u8) -> bool {
    hi >= 0xE0
}

impl Card {
    /// Loads a `.pce` image.
    pub fn load(bytes: &[u8]) -> Result<Card, CardError> {
        if bytes.is_empty() {
            return Err(CardError::Empty);
        }
        let header = bytes.len() % BANK == 512;
        let body = if header { &bytes[512..] } else { bytes };
        if body.is_empty() {
            return Err(CardError::Empty);
        }
        if body.len() > MAX_SIZE {
            return Err(CardError::TooLarge(body.len()));
        }
        if body.len() % BANK != 0 {
            return Err(CardError::BadSize(body.len()));
        }
        let mut rom = body.to_vec();
        let hi = rom[0x1FFF];
        let bit_reversed = !vector_hi_ok(hi) && vector_hi_ok(reverse_bits(hi));
        if bit_reversed {
            for b in &mut rom {
                *b = reverse_bits(*b);
            }
        }
        let map = Self::layout(rom.len());
        Ok(Card { rom, info: CardInfo { header, bit_reversed }, map })
    }

    /// The bank-to-offset table. A card whose size is a power of two mirrors across $00-$7F.
    /// A card of three times a power of two (384 KB, 768 KB) is two parts: its first two thirds
    /// answer at $00-$3F and its last third at $40-$7F, each mirrored in its half. The exit cards
    /// show it: Neutopia (384 KB) maps banks $4C/$4D for data in its last 128 KB (docs/COMPAT.md
    /// "Cards"). Any other size wraps by modulo.
    fn layout(len: usize) -> [u32; CARD_BANKS] {
        let banks = len / BANK;
        let mut map = [0u32; CARD_BANKS];
        let third = banks / 3;
        let split = banks.is_multiple_of(3) && third.is_power_of_two() && banks <= CARD_BANKS;
        for (b, m) in map.iter_mut().enumerate() {
            let rom_bank = if split { if b < 0x40 { b % (2 * third) } else { 2 * third + (b - 0x40) % third } } else { b % banks };
            *m = (rom_bank * BANK) as u32;
        }
        map
    }

    /// The byte at physical address `addr` (< $100000).
    #[inline]
    pub fn read(&self, addr: u32) -> u8 {
        let bank = (addr >> 13) as usize & (CARD_BANKS - 1);
        self.rom[self.map[bank] as usize + (addr as usize & (BANK - 1))]
    }

    /// A card larger than the 1 MB card space (Street Fighter II' Champion Edition's 2.5 MB):
    /// its first 512 KB stay at banks $00-$3F, and banks $40-$7F show one of the 512 KB pages
    /// after it, chosen by a write to $001FF0-$001FF3 (COMPAT "Cards").
    pub fn paged(&self) -> bool {
        self.rom.len() > CARD_BANKS * BANK
    }

    /// The byte at `addr` (banks $40-$7F) with page `page` selected.
    #[inline]
    pub fn read_page(&self, page: u8, addr: u32) -> u8 {
        let off = 0x80000 + page as usize * 0x80000 + (addr as usize & 0x7FFFF);
        self.rom[off % self.rom.len()]
    }

    /// The byte the CPU reads at `addr` (< $100000) with page `page` selected.
    #[inline]
    pub fn read_mapped(&self, page: u8, addr: u32) -> u8 {
        if addr >= 0x80000 && self.paged() { self.read_page(page, addr) } else { self.read(addr) }
    }

    /// The reset vector as the CPU will read it.
    pub fn reset_vector(&self) -> u16 {
        u16::from_le_bytes([self.rom[0x1FFE], self.rom[0x1FFF]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(banks: usize) -> Vec<u8> {
        let mut v = vec![0u8; banks * BANK];
        for (i, b) in v.iter_mut().enumerate() {
            *b = (i >> 13) as u8;
        }
        v[0x1FFE] = 0x00;
        v[0x1FFF] = 0xE0;
        v
    }

    #[test]
    fn a_card_past_1_mb_pages_its_upper_half() {
        // 2.5 MB: 320 banks, the first 512 KB fixed, four 512 KB pages at $40-$7F
        let c = Card::load(&image(320)).unwrap();
        assert!(c.paged() && !Card::load(&image(128)).unwrap().paged());
        assert_eq!(c.read_mapped(0, 0x3F * 0x2000), 0x3F, "the fixed half");
        for page in 0..4u8 {
            let want = (64 + 64 * page as usize) as u8; // bank 64 + 64 x page, as the image numbers it (mod 256)
            assert_eq!(c.read_mapped(page, 0x40 * 0x2000), want, "page {page} at bank $40");
            assert_eq!(c.read_mapped(page, 0x7F * 0x2000), want.wrapping_add(63), "page {page} at bank $7F");
        }
    }

    #[test]
    fn plain_image() {
        let c = Card::load(&image(4)).unwrap();
        assert_eq!(c.info, CardInfo::default());
        assert_eq!(c.reset_vector(), 0xE000);
        assert_eq!(c.read(0x2000 * 3 + 5), 3);
        assert_eq!(c.read(0x2000 * 5), 1, "mirrors");
    }

    #[test]
    fn copier_header_is_stripped() {
        let mut v = vec![0xAAu8; 512];
        v.extend(image(2));
        let c = Card::load(&v).unwrap();
        assert!(c.info.header);
        assert_eq!(c.rom.len(), 2 * BANK);
        assert_eq!(c.reset_vector(), 0xE000);
    }

    #[test]
    fn us_bit_reversed_image_is_turned_around() {
        let plain = image(2);
        let rev: Vec<u8> = plain.iter().map(|&b| reverse_bits(b)).collect();
        let c = Card::load(&rev).unwrap();
        assert!(c.info.bit_reversed);
        assert_eq!(c.rom, plain);
    }

    #[test]
    fn three_part_cards_split_at_40() {
        // 384 KB: $00-$3F the first 256 KB (mirrored once), $40-$7F the last 128 KB (mirrored 3x).
        let c = Card::load(&image(48)).unwrap();
        assert_eq!(c.read(0x1F << 13), 31);
        assert_eq!(c.read(0x20 << 13), 0);
        assert_eq!(c.read(0x40 << 13), 32);
        assert_eq!(c.read(0x4F << 13), 47);
        assert_eq!(c.read(0x50 << 13), 32);
        assert_eq!(c.read(0x7F << 13), 47);
        // 768 KB: $00-$3F the first 512 KB, $40-$7F the last 256 KB (mirrored once).
        let c = Card::load(&image(96)).unwrap();
        assert_eq!(c.read(0x3F << 13), 63);
        assert_eq!(c.read(0x40 << 13), 64);
        assert_eq!(c.read(0x60 << 13), 64);
    }

    #[test]
    fn bad_sizes() {
        assert_eq!(Card::load(&[]).unwrap_err(), CardError::Empty);
        assert_eq!(Card::load(&vec![0; 1000]).unwrap_err(), CardError::BadSize(1000));
        assert!(matches!(Card::load(&vec![0; MAX_SIZE + BANK]), Err(CardError::TooLarge(_))));
    }
}
