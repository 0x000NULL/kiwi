# Compatibility

Every test ROM and title checked, with its result. Each failure states its cause. Goldens live in
`tests/golden.toml` (test ROMs) and `tests/compat.toml` (titles, with xxh3 frame checkpoints); a
golden is pinned only after its PNG has been reviewed.

**Summary (2026-10-12, M0):** the HuCard loader takes `.pce` (and the `.pce` in a `.zip`), strips
a copier header and turns around raw TurboGrafx-16 dumps. All six exit cards load (sha1-checked,
plain PC Engine byte order, no header). Kiwi's own `hello.pce` reaches its main loop and draws its
screen. The commercial cards run but show nothing yet: sprites and the rest of the VDC are M2.

## The suite

| Test | Where | Result |
|---|---|---|
| CPU, loader, VDC, VCE unit tests | `cargo test -p kiwi-core` | pass |
| `hello.pce` reaches its main loop (result block "KIWI", status 1, VBlank count, the count on screen) | `kiwi-test/tests/own_roms.rs` | pass (M0 exit) |
| `hello.pce` as a bit-reversed US dump, and with a 512-byte header | `own_roms.rs` | pass |
| `tests/roms/bin` matches its sources (MANIFEST) | `own_roms.rs`; CI also rebuilds it with the pinned WLA-DX and diffs | pass |
| exit titles load (sha1, size, reset vector) | `kiwi-test/tests/compat.rs` (`KIWI_ROMS`) | pass |
| 65C02 SingleStepTests (shared subset) | M1 | - |

## CPU

Decisions where Hudson's manuals are silent, to be checked against test ROMs (M1, M7):
- The blank cells of the instruction map (HB-25: $0B $1B $2B $33 $3B $4B $5B $5C $63 $6B $7B $8B $9B
  $AB $BB $CB $DB $DC $E2 $EB $FB $FC) run as one-byte, two-cycle NOPs.
- A hardware interrupt sequence takes 8 cycles (BRK's count; no count is given for the hardware
  sequence).
- TMA with several bits set reads the lowest selected MPR.
- TSB/TRB: N and V from the memory byte before the operation, Z from A AND M (the manual: "Memory
  bit 7 is saved in the negative flag and bit 6 in the overflow flag").
- Decimal ADC/SBC: N and Z from the decimal result, C the decimal carry, V unaffected (SS-17,
  SS-74), one more cycle.
- Interrupts are sampled after every instruction with the I flag as it is then (no 6502-style
  one-instruction delay after CLI); a block transfer completes before an interrupt is taken.
- Cycle timing is per instruction (Hudson's counts), ticked when the instruction ends; block
  transfers tick per byte. The speed-dependent VDC/VCE access penalty is M7.

## Cards

| Size | Layout |
|---|---|
| power of two (8 KB to 1 MB) | mirrored across banks $00-$7F |
| 384 KB, 768 KB | modulo for now; the documented layouts are M5 |
| 2.5 MB (Street Fighter II' CE) | its mapper is M5 |

## Video timing (M0 placeholders)

- A line is 1365 master clocks; a frame 262 lines (263 with VCE CR bit 2).
- Each frame starts with the VDC's vertical sync: VSW + 1 sync lines, VDS + 2 back porch lines,
  VDW + 1 display lines (H7-10). The picture is the display lines, as drawn (no overscan crop
  yet); its width is the dot clock's 256 / 341 / 512, the VDC's HDW + 1 characters from the left
  edge and the border colour ($100) after them. The horizontal position (HSW, HDS, HDE) is M2.
- The raster counter is 64 on the first display line (H7-7); the RCR and VBlank interrupts are
  raised at the start of the line, before it is drawn, so a handler's writes show from the next
  line.
- The 3-bit colour levels are a linear ramp (n * 255 / 7).

## Titles

| Title | Size | Reset | Status |
|---|---|---|---|
| Bonk's Adventure (USA) | 384 KB | E000h | loads |
| Blazing Lazers (USA) | 384 KB | E000h | loads |
| R-Type (USA) | 512 KB | E02Ah | loads |
| Street Fighter II' - Champion Edition (Japan) | 2.5 MB | E000h | loads (mapper M5) |
| Neutopia (USA) | 384 KB | E11Ah | loads |
| Splatterhouse (USA) | 512 KB | E000h | loads |

All six USA/Japan files are already in PC Engine byte order (not raw TurboGrafx dumps).
