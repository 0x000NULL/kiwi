//! Kiwi's C ABI for the Fruit Basket mobile apps (prefix `fb_kiwi_`). The surface is filled in at
//! M6, on CORE-ABI v1.3 (`..\ios\docs\CORE-ABI.md`; Fig's mapping is `..\fig\docs\ffi-v1.3.md`):
//! the per-frame width follows the VCE dot clock (256/341/512) and the height is the display
//! lines; the 2-button pad is I, II, Select, Run on the 12-bit mask and the 6-button pad's III-VI
//! use X/Y/L/R. Never add frontend dependencies here: the crate must build for
//! aarch64-apple-ios(-sim) and aarch64-linux-android.

/// The core's version string, for the apps' about screens.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The largest picture the core can hand over: 512 x 263 RGBA.
pub const MAX_FRAME_BYTES: usize = kiwi_core::bus::MAX_WIDTH * kiwi_core::bus::MAX_LINES * 4;

#[cfg(test)]
mod tests {
    #[test]
    fn the_core_links() {
        let mut rom = vec![0xEAu8; 0x2000];
        rom[0x1FFF] = 0xE0;
        let pce = kiwi_core::Pce::from_rom(&rom).unwrap();
        let (w, h) = pce.display_size();
        assert!((w * h * 4) as usize <= super::MAX_FRAME_BYTES);
    }
}
