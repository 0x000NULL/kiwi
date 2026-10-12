# Compatibility

Every test ROM and title checked, with its result. Each failure states its cause. Goldens live in
`tests/golden.toml` (test ROMs) and `tests/compat.toml` (titles, with xxh3 frame checkpoints); a
golden is pinned only after its PNG has been reviewed.

**Summary (2026-10-12, M1):** the HuC6280 passes the 65C02 SingleStepTests on the shared subset
(all 2,089,975 cases), hand-derived tests of every Hudson instruction and cycle count, and Kiwi's
own timer ROM. **M0:** the HuCard loader takes `.pce` (and the `.pce` in a `.zip`), strips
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
| 65C02 SingleStepTests, the shared subset (209 opcodes) | `kiwi-test/tests/singlestep.rs` (1000 per opcode; `KIWI_SST_FULL=1`: all 2,089,975) | pass |
| every Hudson instruction and behaviour, hand-derived from the manuals | `kiwi-test/tests/hudson.rs` (19 tests, every opcode's cycle count) | pass |
| `vdc_sprites.pce`: sizes, flips, cells, priority, the 16-cell line limit and OR, collision CR, SATB DMA DS (5 checks + screen golden) | `own_roms.rs`, `golden.rs` | pass (5/5); golden awaiting review |
| `vdc_bg.pce`: VRAM read back, MAWR/MARR increments, VRAM DMA waiting for VBlank, DV, one RCR interrupt per frame (7 checks); the 64 x 64 map, scroll, RCR split, border (golden) | `own_roms.rs`, `golden.rs` | pass (7/7); golden awaiting review |
| `timer.pce`: the timer's period at both speeds, reload, TIQ and its acknowledge, stop, the interrupt via $FFFA (8 checks, expected values from HB-14, HB-20 to HB-22) | `own_roms.rs` | pass (8/8; check 8 measured 501 polls for 499 derived) |

## 65C02 SingleStepTests

`rockwell65c02/v1` at 2f6980a (the 65C02 with the Rockwell bit instructions, which the HuC6280
has). Compared after one instruction: A, X, Y, S, PC, P, RAM. Not compared: bus cycles (the
HuC6280's counts are its own; hudson.rs checks every opcode's count against the manual).

Excluded opcodes (47): BRK ($00, the HuC6280 vectors through $FFF6); the Hudson instructions that
reuse 65C02 cells (SXY SAX SAY ST0 ST1 ST2 TMA TAM CSL CSH BSR CLA CLX CLY TII TDD TIN TIA TAI,
TST x4, SET); the cells blank on the HuC6280's map, undocumented NOPs on the 65C02 ($0B $1B $2B
$33 $3B $4B $5B $5C $63 $6B $7B $8B $9B $AB $BB $CB $DB $DC $E2 $EB $FB $FC).

Masked:
- P bits 4 and 5 everywhere (B is not a flag; bit 5 is the HuC6280's T, always 1 on the 65C02).
  The initial P's bit 5 is cleared before the instruction (else it would be a memory operation).
- N and V for BIT #nn ($89), TSB ($04 $0C), TRB ($14 $1C): set from memory on the HuC6280 (HB-5),
  untouched on the 65C02.
- V for decimal ADC/SBC: unaffected on the HuC6280 (SS-17, SS-74).
- Bit 5 of the byte PHP ($08) pushes (T = 0 on the HuC6280).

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
| 384 KB, 768 KB | two parts: the first two thirds at $00-$3F, the last third at $40-$7F, each mirrored in its half. Evidence: Neutopia (384 KB) maps banks $4C/$4D; under plain mirroring its picture is garbage, under this layout it boots |
| 2.5 MB (Street Fighter II' CE) | paged: the first 512 KB fixed at $00-$3F; banks $40-$7F show one of the four 512 KB pages after it, the one chosen by the last write to $001FF0-$001FF3 (the value is not used). No allowed document describes it (pcetech.txt is not in hand); the evidence is the game: in 3000 frames of its attract mode it writes only those four addresses in card space, always $00, and with this window its subtitle, character select and fight demo draw correctly where plain mirroring garbled them. The page is in the bus (`card_page`), so states carry it |

## Avenue Pad 6 (M5)

pcedocs pce_io: the pad sends two sets in turn, the usual one and one whose four directions all
read pressed with III IV V VI in the button nibble. Kiwi swaps the set at each rising CLR ($1000
bit 1, the start of a poll), only when Settings › Controller is the Avenue Pad 6 (off by default:
the doc warns older games misread it). The host mask carries III-VI on CORE-ABI's X, Y, L, R
(bits 10, 11, 9, 8). Street Fighter II' CE decodes the second set into its own bits ($0C77-$0C7F,
bits 0-3, apart from I/II at $0C74-$0C7C), so the alternation is right. **Unverified:** which
label sits on which bit of the second nibble (Kiwi: III bit 0, IV bit 1, V bit 2, VI bit 3, the
doc's order); the hand-play checks SF2's punches and kicks against the pad's labels.

## Region

Port $1000 bit 6 reads 0 on a TurboGrafx-16 and 1 on a PC Engine. The pcedocs page
(`pce_io.html`) says the opposite; the exit cards decide it: Bonk's Adventure (USA) begins `LDA
$1000; AND #$40; BEQ` to its normal start and otherwise maps bank $90 and jumps there (a lockout).
The region follows the file name ("(USA)", "(Japan)"), else US for a raw TurboGrafx dump, else
Japan; `kiwi-test --region us|jp` overrides it.

## Video (M2)

- A line is 1365 master clocks; a frame 262 lines (263 with VCE CR bit 2).
- Each frame starts with the VDC's vertical sync: VSW + 1 sync lines, VDS + 2 back porch lines,
  VDW + 1 display lines (H7-10). The picture's height is the display lines.
- **The horizontal window is Kiwi's model, not a documented figure** (pcetech.txt, which may give
  it, is not in hand): the picture is the dot clock's 256 / 341 / 512 dots starting 192 master
  clocks after horizontal sync (dot 48, 64 or 96). The VDC's display starts (HSW + 1 + HDS + 1) x 8
  dots after sync and is (HDW + 1) x 8 dots wide (H7-9, H7-10); dots of the picture outside it
  show the border ($100, H7-18). With this, the standard 256-dot setting (HSW 2, HDS 2) fills the
  picture exactly and R-Type's 320-dot display (7.16 MHz, HSW 3, HDS 5) sits 16 dots in.
- The raster counter is 64 on the first display line (H7-7); the RCR and VBlank interrupts are
  raised at the start of the line, before it is drawn, so a handler's writes show from the next
  line (BYR's rule, H7-7, falls out of it). When in the line they fire is M7.
- Sprites (H7-19 to H7-24): Y from 64, X from 32; 16 x 16 cells, CGX for 32 wide, CGY 0/1/3 for
  16/32/64 high (CGY 2, "not used" in H7-23, is taken as 32); flips; SATB order is priority;
  the first 16 cells on a line show (a 32-wide sprite is two) and a 17th raises OR; sprite 0 over
  another sprite's opaque dot raises CR; SPBG puts a sprite in front of the background. The fetch
  limits of H7-19's table (fewer sprites with short horizontal blanking) and the 2-dot 4-colour
  modes are M7.
- VRAM-VRAM DMA waits for VBlank when started during display (H7-12) and then completes at once;
  SATB DMA at VBlank, auto-repeat with DCR bit 4. Their durations are M7.
- Burst mode (BB = SB = 0): the display shows colour $100 (H7-6).
- The 3-bit colour levels are a linear ramp (n * 255 / 7).

## PSG (M4)

From Hudson's PSG manual (PB-1 to PB-12), unit-tested in `kiwi-core/src/psg.rs`: six 32 x 5-bit
wavetable channels stepping every F ticks of master / 6 (A4: F = 254 gives 440 cycles a
second); writes fill the waveform only while a channel is off, DDA sends R6 to the DAC; R1/R5
attenuate 3 dB a step, AL 1.5 dB, silence at 45 dB (the manual's PB-10 example is a test); the LFO
steps channel 2 every F2 x FLF ticks and adds its value (-16..+15) to channel 1's F shifted by
0, 2 or 4; LF TRG resets channel 2's address. Output: 44.1 kHz stereo, each sample the exact
box average of the channels over its span; the DAC's 0-31 is centred at 16.

**Unverified (M7 unless a source turns up):** the noise generator. The manual gives its clock
(fmaster / (2 x 32 x 2 x NF), NF the complement of R7's five bits) but not its shift register;
Kiwi uses a 15-bit maximal-length LFSR (x^15 + x^14 + 1), NF = 0 taken as 32. Listening notes
must name the sounds that use noise (channels 5 and 6 with R7 bit 7). Also open: the exact
handling of F = 0 (taken as $1000) and of writes to R6 while a channel plays (ignored).

## Picture shape (M3)

The game window shows the frame at its own size with each dot at its dot clock's pixel aspect: a
dot is `divider x 2/7` of a line wide (8/7 at 256 dots, master/4; 6/7 at 341, master/3; 4/7 at
512, master/2). That is NTSC's square-pixel rate (135/11 MHz for 480 lines, half for 240) over
the dot rate, with the master clock 6 x 315/88 MHz. Every dot clock spans the same 1024 master
clocks of the line, so all three give one shape, about 292.6 x 240: a television's 4:3 with the
picture inside its overscan, not stretched to the edges. Integer scaling steps the lines (2x of
240 lines is 585 x 480); Fill keeps the shape. Slot pictures, thumbnails and library art are a
fixed 4:3 256 x 192 copy (box-averaged), as in every Fruit Basket app.

## Backup RAM (M3)

The 2 KB backup RAM of the Tennokoe 2 / TurboBooster Plus / CD unit sits at bank $F7
($1EE000-$1EE7FF, mirrored in the bank) and is always present: a HuCard-only machine with one
attached is the case the battery-saving cards were written for. pcedocs pce_io gives the lock:
any write to $1807 enables it, a read of $1803 disables it; disabled, it reads $FF and ignores
writes. (Neutopia writes $48, $75, $80 to $1807; the docs give no meaning to the values, so Kiwi
does not check them.) The frontends keep it as the card's battery save. Kiwi does not format it:
the game does (Neutopia writes the `HUBM` header when the player initializes the File Cabinet).

Neutopia (compat.rs `neutopia_bram_survives_reboot`, tests/inputs/neutopia-*.toml): CONTINUE, File Cabinet on blank BRAM
asks to initialize; after YES the BRAM starts `HUBM`, and after a reboot with that BRAM the
cabinet opens ("There is no file.") and leaves it as it was. `kiwi-test --bram-in/--bram-out`
does the same by hand.
A save into a slot (M5, compat.rs `neutopia_slot_save_continues_after_reboot`): the scripted walk
tests/inputs/neutopia-slot-save.toml takes the Book of Revival and saves NEUTOPIA 1 at the shrine's
sage (on blank BRAM the game initializes the cabinet first); after a reboot with that BRAM,
CONTINUE › File Cabinet › NEUTOPIA 1 resumes at the shrine with the Book held ($0E51 = 1, 0 in a
new game) and the slot's 24-byte record (the password's data, after the name) in work RAM at
$15E7. The RAM addresses were found by diffing work RAM around the chest and the save.

## Timer ROM tolerance

timer.pce check 8 (ten interrupts at reload 0) accepts 480-519 polls around the 499 derived from
the cycle counts of the poll loop and the handler; Kiwi measures 501. The two polls are the
instructions around the loop that the derivation leaves out: the timer's start falls within the
`STA $0C01` that starts it, the loop's first pass begins after `CLI`, and the last interrupt lands
partway through a pass. Exactness here needs bus-cycle timing (where in an instruction its write
happens), which is M7; the check will be made exact then.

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

## Public test ROMs

| ROM | Licence | Used |
|---|---|---|
| Chris Covell: CPU Timing Test, Screen Dimension Test, Pad Test (chrismcovell.com) | none stated | no: not fetched in CI without a licence; candidates for a local check at M7 |
