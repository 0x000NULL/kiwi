# Sources

Kiwi is written from documentation and test-ROM sources only. It never copies emulator source,
and it never uses a BIOS: HuCards need none. The CD-ROM² System Card BIOS is out of scope (CD-ROM²
is post-v1.0), and no frontend or test ever asks the player for a BIOS file.

Most of the code is written by an AI coding agent. The lists below are the rules it worked
under: what it could open and what it could not. They cover what was read while the code was
written. What a model saw in training can't be checked the same way.

This file records every source Kiwi uses, every third-party crate and its licence, and every
known exposure to emulator source.

## Off-limits

No source, no commit diffs, no issue threads that quote code, for:
- Mednafen (pce, pce_fast);
- Geargrafx;
- ares;
- MAME's pce;
- Magic Engine;
- Ootake;
- HuExpress and Hu-Go!;
- BizHawk's cores;
- any other PC Engine emulator, FPGA cores (HDL) included.

When a search result lands inside one of those repositories (a document vendored there, say), the
file is not opened.

## Allowed sources

| Source | Used for |
|---|---|
| Hudson Soft, *HuC6280 CMOS 8-bit Microprocessor Software Manual* (SHA-256 51eeda397e413527fe33f5446d83bd6ff7a49da2a0fd56cf3840c65c0920fd0c) | every instruction's operation, flags, bytes and cycle count (SS-17 to SS-108); the T flag; the addressing modes (zero page at logical $2000) |
| Hudson Soft, *HuC6280 Hardware Manual* (40a32e5dec7fefd8ea1893be91a53e6f6d4eae5f9c86154019ae792b40374fcb) | registers, the MPRs and the 21-bit map, the reset state, interrupts and their priority and vectors, BRK, the interrupt request/disable registers, the timer, the I/O ports, the instruction map (HB-25) |
| Hudson Soft, *HuC6270 Video Display Controller Manual* (2bb87866b403632bf1ba1a6801ba82ba6f4a13f15e46835500e368e8da5ac6ab) | the VDC: registers, status, CR, MWR, the display timing registers, DMA, BAT and CG layout |
| Hudson Soft, *HuC6260 Video Color Encoder Manual* (c6f0d83a75898f3c1513ee5c152e9ce82bac689978e338974a59b9c4db39bd92) | the VCE: colour table, its address register, the 9-bit colour layout |
| Hudson Soft, *HuC6280 Programmable Sound Generator Manual* (2f463fd388cd64bc1bef79d259cf456c2c6d4bd8aaba25918b71f2443af6c04b) | the PSG (M4) |
| Hudson Soft, *HuC62 System Outline Note* and *HuC62 Tech Notes* (03f428045a31b9d3a05c75edf81d18ff02d6b6d5006735833e5616715562193c, 44034f1db72805d4244e4ab1c2ba5fe095e86cb6b813ebb3021adbdcd54cac40) | the system's block structure; the border colour ($100) |
| "PC-Engine Documentation" (the pcedev pages `pce_cpu.html` and `pce_io.html`) | the pad port at $1000 (select/clear lines, the nibbles, bit 6 the region), the timer and IRQ register summary; the backup-RAM lock ($1803 read, $1807 write) |
| Charles MacDonald, *TurboGrafx-16 Hardware Notes* (pcetech.txt, SHA-256 a7b2ef92123518470de852dbf47fe10924d6a79a33f59c6668dfe840770ee221; used from 2026-10-12, M7) | the VDC/VCE access cycle, block-transfer reads of the I/O page, TMA/TAM #$00; the VDC's ports, VBlank's latest line, the SATB DMA's DS line, burst mode's latch, the RCR range, the sprite buffer's half sprite; the backup RAM's unlock bit and extent; the PSG's waveform write and address-reset rules; the display parameter table (the picture window's check). Credited in README.md as its author asks |
| WDC W65C02S datasheet; Bruce Clark, "Decimal Mode" (6502.org tutorial, Appendix A: the 65C02's ADC/SBC sequences) | the 65C02's decimal ADC/SBC for valid and invalid BCD (`cpu/ops.rs`) |
| SingleStepTests/65x02 (MIT), `rockwell65c02/v1` at 2f6980a | per-instruction expected results for the opcodes the HuC6280 shares with the Rockwell 65C02 (M1). Generated data: Kiwi reads the test files, never the generator |
| Chris Covell's PC Engine test ROMs from his own site (`chrismcovell.com/data/`): CPU_Test.zip (sha256 db65a32d8832663f606afbcedcba3c62e84a28e53001a38bfb4e9bd6c937b625), PCE_PadTest.zip (66436d8bdd93887c4a27849b25413dd043a2a1a778660fbe93bb8a8235304e32), Screen_Dimension_Test.zip (cc47cc7003fb84c88e00f6eda363aaf817e294f5ee72ab30e50d39a3e24ad93d). No licence stated: run locally only, never committed or fetched in CI (the test-ROM rule, M7); kept in `tools/tests/covell`, gitignored | test-ROM sources and the author's hardware photographs: the Avenue Pad 6's bit order, ST0-2's cycle count, mid-line colour writes; the results are in COMPAT "Chris Covell's tests". The CPU test's page also shows emulator screenshots; only the hardware ones were used |
| WLA-DX v10.7 documentation and its `tests/huc6280` assembler tests (GPL-2.0; an assembler, not an emulator) | the assembler syntax for Kiwi's own test ROMs |

## Code copied from Fruit Basket siblings

| Copy | From | Notes |
|---|---|---|
| `kiwi-core/src/cpu/` (mod.rs, ops.rs, tests.rs) | Crabapple, `nes-core/src/cpu/` at b3071eb (our own, MIT) | imported verbatim in 60628c1, then turned into the HuC6280. Crabapple itself is untouched |
| the workspace, harness, CI and docs layout | Fig (0x000NULL/fig) and Pear (0x000NULL/pear) at their v1.0.0 | conventions and structure, adapted |
| `kiwi-frontend/` (src/, tests/headless.rs, assets/drawings/tv-library.svg, pencil-ring.svg) | Fig, `fig-frontend/` at 98daaca (our own, MIT, on basket v0.6.0) | copied in M3, then made the PC Engine's: glue.rs (kiwi-core, the backup RAM, the dots' aspect), input.rs (the two-button pad), the settings and screens without discs, the DualShock or the memory card. The pad drawing (`controller-controls.svg`) and the sprite SVGs (traced from `docs/branding/logo/png/kiwi-sprite-16*.png`) are Kiwi's own. Fig is untouched |

## Third-party crates

`kiwi-core` has no dependencies by default; its `savestate` feature adds serde and bincode.
Direct dependencies:

| Crate | Licence | Where |
|---|---|---|
| serde 1 | MIT OR Apache-2.0 | kiwi-core (savestate), kiwi-test |
| bincode 1.3 | MIT | kiwi-core (savestate) |
| anyhow 1, clap 4, toml 1, png 0.18, serde_json 1 | MIT OR Apache-2.0 | kiwi-test, kiwi-frontend |
| xxhash-rust 0.8 (xxh3) | BSL-1.0 | kiwi-test (frame hashes) |
| zip 2 (deflate only) | MIT | kiwi-test (a `.pce` inside a `.zip`) |
| sha1_smol 1 | BSD-3-Clause | kiwi-test (dev: ROM sha1 checks, the test-ROM MANIFEST) |
| basket-build (fruit-basket v0.6.0) | MIT (our own) | kiwi-frontend (build) |

Build tools (nothing of them is in Kiwi or its ROMs): WLA-DX v10.7 (GPL-2.0), pinned in
`scripts/rom-toolchain-pin.txt`.

## Exposures

- 2026-10-12: a GitHub code search for "pcetech.txt" listed file paths inside emulator and FPGA
  repositories (retro-go's pce-go, MiSTer TurboGrafx16, openfpga-pcengine, FPGAPCE, MCUME and
  others). Only the result list (repository and path) was seen; none of the files was opened.
  A web search pointed to a copy of pcetech.txt inside an emulator repository (TurboSharp); it was
  not opened.
