# Changelog

## v1.0.0 — 2026-10-13

Kiwi's first public release. Shipped on the Fruit Basket site feed and in launcher v1.4.0; in the
apps from Android v0.6.0 and TestFlight 0.8.0 (build 20261013.0351).

- HuCards (`.pce`, a `.zip` holding one; copier headers stripped, raw TurboGrafx dumps turned
  around), including Street Fighter II' Champion Edition's 2.5 MB mapper. No BIOS, ever.
- The HuC6280 CPU, the HuC6270 VDC (backgrounds, sprites, raster interrupts, DMA), the HuC6260
  VCE (three dot clocks, all shown at the TV's shape) and the PSG (six wavetable channels, DDA,
  noise, the LFO).
- The 2-button pad, and the Avenue Pad 6 for the games made for it (Settings › System ›
  Controller). The region follows the file name: "(USA)" plays as a TurboGrafx-16.
- Battery saves in the 2 KB backup RAM, one per game; save states with pictures, slot 9 the
  resume point; rewind and fast-forward.
- kiwi-ffi for the Fruit Basket iOS and Android apps (docs/ffi-v1.3.md).
- Every exit title played and benchmarked (docs/COMPAT.md "Per title", "Speed";
  `scripts/bench-m8.sh`).
