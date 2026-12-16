# Contributing to Kiwi

Kiwi is a PC Engine / TurboGrafx-16 emulator for HuCards, written from scratch in Rust. It's Fruit Basket
No. 18. The other fruits share its layout. Pear and Fig were the templates for the workspace, the test
harness, CI, the docs, releases and the FFI. Crabapple supplied the 6502 that became the HuC6280. CD-ROM² and
SuperGrafx come after v1.0. `docs/COMPAT.md` lists every test and title with its result. `docs/SOURCES.md`
records the sources, crates, tools and exposures.

## Ground rules

- Kiwi is written from these sources only:
  - Hudson's HuC6280/HuC6270/HuC6260/PSG manuals
  - pcetech.txt, and the archived pcedev / Magic Kit / HuC docs
  - the WDC 65C02 datasheet
  - test-ROM sources and the 65C02 SingleStepTests

  The source of Mednafen, Geargrafx, ares, MAME's pce, Magic Engine, Ootake, HuExpress/Hu-Go!, BizHawk or
  any other PC Engine emulator (FPGA cores too) is off-limits. That means no source and no diffs. Code
  searches will list emulator paths. Don't open them. I can't accept a contribution that's derived from one of them.
- HuCards only, and no BIOS. The format is `.pce` with the copier header stripped, also inside a
  `.zip` in the frontend. Raw TurboGrafx dumps (bit-reversed) are detected and turned around at
  load. CD-ROM² and SuperGrafx (`.sgx`) are out of scope for v1.0. Never ask for a BIOS.
- No per-game hacks without a documented justification in `docs/COMPAT.md`.
- A milestone is done only when its gate passes headless through `cargo test`. Don't weaken, skip
  or special-case a test.
- Goldens are pinned only after a contact sheet of the PNGs has been reviewed.
- ROMs are never committed (except Kiwi's own, `tests/roms/bin`). `KIWI_TESTS_DIR` holds the test
  data (`scripts/fetch-tests.*`). `KIWI_ROMS` points at your own copies of the HuCards in
  `docs/COMPAT.md`, with sha1s in a `MANIFEST`. Kiwi only reads them and never writes next to them.
  Tests that need them are skipped when the variable isn't set.
- Read `docs/branding/README.txt` before touching any UI, README, icon, window title or about
  screen. In short:
  - a 16 x 16 sprite at whole-number scales only, never smoothed
  - Silkscreen at multiples of 8 px over a game
  - the mark only where no game is

  The names and marks are not MIT-licensed (see `NOTICE`).
- Mobile is the long-term target. iOS forbids a JIT, so the interpreter is the mobile engine.
  Keep the CPU, the VDC and the bus allocation-free and table-driven.
- Commits are signed. A change that causes a regression doesn't go in.

## Layout

```
kiwi-core/     no deps by default (feature `savestate`)
  cpu/         mod.rs (HuC6280: registers, MPRs, speed, T flag, interrupts, reset; CYCLES table from
               Hudson's manual), ops.rs (every opcode; block transfers tick per byte), tests.rs.
               A copy of Crabapple's 6502 (60628c1), made table-driven. `Cpu::flat` = 64 KB, zp $0000
  card.rs      HuCard images: header strip, US bit-reversal, bank map (power-of-two mirroring)
  bus.rs       physical map, timer, interrupt controller, pad port ($1000), io latch, the line clock
               (1365 master clocks) that drives the VDC; `pad` bits = the CORE-ABI mask order
  vdc.rs       HuC6270: registers, VRAM (32K words), status/IRQ, vertical timing, raster counter,
               VBlank, SATB DMA, VRAM DMA (instant), background per line
  vce.rs       HuC6260: CR (dot clock, 262/263 lines), colour table, RGB cache
  psg.rs       HuC6280 PSG (Hudson's manual): 6 wavetables, DDA, LFO, noise (LFSR unverified),
               levels; synced to the bus clock (master / 6), 44.1 kHz box-averaged stereo
  lib.rs       Pce { cpu, bus }: from_rom, run_frame (until the line counter wraps), set_buttons,
               display_size (dot-clock width x display lines), display_rgba, save/load_state
kiwi-test/     lib: tests_dir, roms_dir, own_rom, read_card (.pce / .zip), open (region from the
               file name), run, frame_hash (xxh3 of w, h, RGBA), write_png, RomResult (the own ROMs'
               result block), InputScript (I II SELECT RUN UP DOWN LEFT RIGHT); bin kiwi-test
               (--boot --input --shots --png --expect --rom-result --region --bram-in/out --wav;
               exit 0/1/2); tests: own_roms.rs (hello, US/header variants, timer,
               own_roms_are_current), compat.rs, singlestep.rs (65C02 SST shared subset;
               KIWI_SST_FULL=1, KIWI_SST_ONLY=hex; the exclusions and masks are listed in COMPAT),
               hudson.rs (every Hudson instruction and every opcode's cycle count, hand-derived
               with SS/HB page cites)
kiwi-frontend/ bin `kiwi`, a copy of Fig's frontend (98daaca) on basket v0.6.0: app.rs (screens,
               Session), glue.rs (Console over Pce: the picture at the dots' aspect
               `pixel_aspect`, the BRAM as the battery save `<data>/kiwi/bram/<game>.brm`, slot
               magic `KIWI`, slot 9 = resume, `PcePlatform` for the library: .pce/.zip, code =
               card size), input.rs (I II SELECT RUN + D-pad; menus: I confirm, II back,
               SELECT/RUN page), settings.rs, screens/ (library, game, states, settings),
               render_tests.rs (`cargo test -p kiwi-frontend -- render` writes target/ui-renders;
               KIWI_ROMS gives Bonk). Flags: --slot --no-resume --fullscreen --exit-on-quit
               --headless --frames --dump --bench --input --scale --library --no-audio --mute
kiwi-ffi/      rlib for the apps: fb_kiwi_* (docs/ffi-v1.3.md: v1.0 + v1.1, abi_minor 3, extras
               set_region / set_six_button; 48 kHz Catmull-Rom from the PSG; states `KIWI` keep
               the live BRAM); tests/abi.rs (the golden: hello.pce @60, FNV-1a d43d374ff677d59d)
tests/roms/    Kiwi's own test ROMs (MIT, WLA-DX v10.7 wla-huc6280): common/kiwi.inc (memory map,
               I/O equates, VDC_SET, KIWI_START/KIWI_DONE, the result block), common/font.inc
               (generated by scripts/make-font.py), <name>/<name>.s (hello: the apps' golden;
               timer: 8 checks of the timer; vdc_sprites, vdc_bg; psg: segments the test listens
               to); built into bin/<name>.pce + MANIFEST, which are committed (CI rebuilds and
               diffs). VDC ports are below $100: write `sta.w VDC_LO`, or WLA-DX emits a
               zero-page store
tests/compat.toml  exit titles (sha1, size, reset); frame checkpoints from M2
tests/golden.toml  test-ROM screen goldens (reviewed)
scripts/       fetch-tests.ps1/.sh (65x02 SST rockwell65c02 at sst-pin.txt, sparse, ~1 GB),
               build-test-roms.ps1/.sh (WLA-DX pinned in rom-toolchain-pin.txt), make-font.py,
               site-data.py (nightly zip + compat.txt for the site; --self-test; STATUS per title)
.github/       ci.yml (tests on every push and pull request); release.yml (tests, then four
               player packages; a tag publishes, a manual run uploads artifacts only)
```

## Commands

```powershell
pwsh -File scripts/fetch-tests.ps1                    # 65x02 SST into tools/tests
pwsh -File scripts/build-test-roms.ps1                # after editing tests/roms; commit bin/
$env:KIWI_TESTS_DIR = "$PWD\tools\tests"
cargo test --workspace
$env:KIWI_ROMS = "C:\path\to\your\hucards"; cargo test -p kiwi-test --test compat -- --nocapture
cargo run --release -p kiwi-test -- tests/roms/bin/hello.pce --frames 120 --png out.png --rom-result
cargo run --release -p kiwi-frontend -- --headless --frames 60 --dump out.png <card.pce>
cargo run --release -p kiwi-frontend -- "C:\path\to\your\hucards\Bonk's Adventure (USA).pce"   # the window
```

On Linux and macOS, `sh scripts/fetch-tests.sh tools/tests` and
`sh scripts/build-test-roms.sh tools/tests` do what the `.ps1` scripts do.
`KIWI_TESTS_REQUIRED=1` turns a "KIWI_TESTS_DIR unset" skip into a failure (CI sets it). Run
`.ps1` scripts with `pwsh -File`. A Windows exe given an MSYS path with an apostrophe
(`/c/.../Bonk's ...`) fails. Pass a Windows path. Linux builds need the ALSA and udev headers
(`libasound2-dev libudev-dev`).

## Shared docs

The fruit-basket repository's `docs/` cover re-pins, releases and launcher flags: ECOSYSTEM,
LAUNCHER-CONTRACT, RELEASING, DEPS. The frontend uses basket-ui/basket-app/basket-build at tag v0.6.0, never
edited from here. CORE-ABI is defined in the fruit-basket-ios repository's `docs/CORE-ABI.md`. Fig's v1.3
mapping is in the fig repository's `docs/ffi-v1.3.md`. Any ABI
change is a new CORE-ABI revision.

## CI

`.github/workflows/ci.yml` runs on GitHub-hosted runners on every push and pull request. It:
- builds WLA-DX v10.7 from its pinned source, then the own ROMs (bin/ must come out byte for byte as
  committed)
- fetches the SST (WLA-DX and the SST are cached between runs)
- runs `cargo test --workspace` with `KIWI_TESTS_REQUIRED=1`
- builds kiwi-ffi for aarch64-apple-ios(-sim) and checks it for aarch64-linux-android

`release.yml` runs the tests, then builds the four player packages. Only a `v*` tag publishes a release. It
comes with `.sha256` files, and `hello.pce` with its NOTICE and LICENSE.
