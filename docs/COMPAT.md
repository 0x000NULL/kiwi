# Compatibility

Every test ROM and title checked, with its result. Each failure states its cause. Goldens live in
`tests/golden.toml` (test ROMs) and `tests/compat.toml` (titles, with xxh3 frame checkpoints); a
golden is pinned only after its PNG has been reviewed.

**Shipped: v1.0.0 (2026-10-13)**, this page's state. The apps draw Kiwi's frames at full height
from Android v0.6.0 and TestFlight 0.8.0 (they had taken 224-242-line frames for interlace; see
"Picture shape").

**Summary (2026-10-12, M7):** the HuC6280 passes the 65C02 SingleStepTests on the shared subset
(all 2,089,975 cases) and hand-derived tests of every Hudson instruction and cycle count, now
with pcetech.txt's VDC/VCE access cycle. Kiwi's own ROMs (timer, VDC sprites and background,
PSG) pass, and their screens are reviewed goldens. All six exit cards load, reach their reviewed
checkpoints and run their attract modes; Neutopia is played from power-on to a File Cabinet
save that continues after a reboot; Street Fighter II' CE runs on its 2.5 MB mapper with the
Avenue Pad 6. What is known to differ from the hardware, and why, is listed under "Known
differences" at the end; nothing on that list shows in the exit cards' checkpoints.

## The suite

| Test | Where | Result |
|---|---|---|
| CPU, loader, bus, VDC, VCE, PSG unit tests | `cargo test -p kiwi-core` | pass |
| `hello.pce` reaches its main loop (result block "KIWI", status 1, VBlank count, the count on screen) | `kiwi-test/tests/own_roms.rs` | pass (M0 exit) |
| `hello.pce` as a bit-reversed US dump, and with a 512-byte header | `own_roms.rs` | pass |
| `tests/roms/bin` matches its sources (MANIFEST) | `own_roms.rs`; CI also rebuilds it with the pinned WLA-DX and diffs | pass |
| 65C02 SingleStepTests, the shared subset (209 opcodes) | `kiwi-test/tests/singlestep.rs` (1000 per opcode; `KIWI_SST_FULL=1`: all 2,089,975) | pass |
| every Hudson instruction and behaviour, hand-derived from the manuals; pcetech.txt's VDC/VCE access cycle, block-transfer I/O reads, TMA/TAM #$00 | `kiwi-test/tests/hudson.rs` (22 tests, every opcode's cycle count) | pass |
| `timer.pce`: the timer's period at both speeds, reload, TIQ and its acknowledge, stop, the interrupt via $FFFA (8 checks, expected values from HB-14, HB-20 to HB-22) | `own_roms.rs` | pass (8/8; check 8 measured 501 polls for 499 derived, see "Timer ROM tolerance") |
| `vdc_sprites.pce`: sizes, flips, cells, priority, the 16-cell line limit and OR, collision CR, SATB DMA DS (5 checks + screen golden) | `own_roms.rs`, `golden.rs` | pass (5/5), golden reviewed |
| `vdc_bg.pce`: VRAM read back, MAWR/MARR increments, VRAM DMA waiting for VBlank, DV, one RCR interrupt per frame (7 checks); the 64 x 64 map, scroll, RCR split, border (golden) | `own_roms.rs`, `golden.rs` | pass (7/7), golden reviewed |
| `psg.pce`: every segment's sound against the manual (tone, levels, DDA, noise, LFO) | `own_roms.rs` | pass |
| exit titles: sha1, size, reset vector; reviewed frame checkpoints | `kiwi-test/tests/compat.rs` (`KIWI_ROMS`) | pass |
| Neutopia: the backup RAM survives a reboot; a scripted slot save continues after one | `compat.rs` | pass |
| kiwi-ffi: the CORE-ABI surface and its golden | `kiwi-ffi/tests/abi.rs` | pass |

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
  transfers tick per byte.
- Every access to the VDC ($1FE000-$1FE3FF) or the VCE ($1FE400-$1FE7FF), a read, a write or an
  instruction fetch, takes one more cycle at either speed (pcetech.txt 3., note 3: "regardless of
  addressing mode"); a block transfer to the VDC's data port takes 7 cycles a byte. ST0/ST1/ST2
  pay it too, 5 cycles: Chris Covell's CPU Timing Test times them among the 5-cycle instructions
  on hardware.
- A block transfer reading the I/O page's $0800-$17FF (PSG, timer, pad, interrupt registers)
  gets zero and leaves the I/O buffer alone (pcetech.txt 2.: "$0800 through $1400", taken as the
  whole interrupt block).
- TMA #$00 returns the last value TAM wrote (with a bit set) or TMA read; TAM #$00 writes nothing
  (pcetech.txt 2.).
- TSB/TRB: Hudson (SS-101, SS-102: "Memory bit 7 is saved in the negative flag") and pcetech.txt
  2. ("N = Bit 7 of result") disagree. Kiwi follows Hudson (N, V from the operand); unverified.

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
bits 0-3, apart from I/II at $0C74-$0C7C), so the alternation is right. The second nibble's
order (III bit 0, IV bit 1, V bit 2, VI bit 3) is verified by Chris Covell's Pad Test, whose
source and drawing of the pad map bits 0-3 to the buttons labelled III, IV, V, VI (M7, "Chris
Covell's tests"); the hand-play still checks SF2's punches and kicks.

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
- **The horizontal window** is Kiwi's model, checked against pcetech.txt's display parameter
  table (9.): the picture is the dot clock's 256 / 341 / 512 dots starting 192 master clocks after
  horizontal sync (dot 48, 64 or 96). The VDC's display starts (HSW + 1 + HDS + 1) x 8 dots after
  sync and is (HDW + 1) x 8 dots wide (H7-9, H7-10); dots of the picture outside it show the
  border ($100, H7-18; pcetech.txt 6.: colour 0 of sprite palette 0). pcetech's standard 256-dot
  setting (HSW 2, HDS 2) fills the picture exactly, and the largest viewable area it measured at
  each dot clock (288 dots from dot 32, 376 from 48, 536 from 88) is centred within 2 dots (8
  master clocks) of Kiwi's window at all three. The window is the 1024 master clocks inside a
  TV's overscan, narrower than that largest area. R-Type (USA) sets a 336-dot display at 7.16 MHz
  (HSW 3, HDS 4): dots 72-407, so its picture sits 8 dots from the left edge and loses 3 on the
  right; its title is right of centre on the hardware too. R-Type @450 (bac5e182a28141e4) is
  pinned on that evidence (M7 review): the largest viewable area pcetech.txt 9.
  measured is centred within 2 dots of Kiwi's window, and the game's own 336-dot display starting
  at dot 72 puts the logo right of centre.
- The raster counter is 64 on the first display line (H7-7; pcetech.txt 5.1: RCR $40 is the
  first display line, $146 the line before the next frame's, anything else never matches). The
  RCR and VBlank interrupts are raised at the start of the line, before it is drawn, so a
  handler's writes show from the next line (BXR's and BYR's rule, H7-7, falls out of it).
- VBlank starts on the line after the display, or on the frame's next-to-last line when the
  display runs past it (pcetech.txt 5.). VRAM-SATB DMA copies at VBlank; its DS flag rises four
  lines after the last display line (pcetech.txt 5.4: last line $DF, DS at $E3).
- Burst mode is latched when the frame starts: BB and SB both clear then give colour $100 for the
  whole frame; clearing them during the display gives the backdrop (colour $000), not burst mode
  (pcetech.txt 5.1).
- The VDC's ports (pcetech.txt 5.): $0001 reads $00 and ignores writes; with a register other
  than VRR selected, $0002/$0003 read the read buffer and $0003 leaves MARR alone. Writes to VRAM
  past 32K words are dropped. After VRAM-VRAM DMA, SOUR and DESR have moved and LENR is $FFFF.
- Sprites (H7-19 to H7-24): Y from 64, X from 32; 16 x 16 cells, CGX for 32 wide, CGY 0/1/3 for
  16/32/64 high (CGY 2, "not used" in H7-23, is taken as 32); flips; SATB order is priority;
  sprite 0 over another sprite's opaque dot raises CR; SPBG puts a sprite in front of the
  background. H7-19's table limits each line: with d = HDW + 1 and e = HDE + HSW + HDS + 3, the VDC
  searches all 64 SATB entries when d >= 32, else 2d + 1 (MWR SM 00/01) or 2d (SM 10/11), and
  fetches 2(e - 2) cells (SM 00/01), e - 2 (SM 10) or (e - 2) / 2 (SM 11), at most 16. A 32-wide
  sprite is two cells; with one cell left only its left half shows (pcetech.txt 5.3); one more
  sprite raises OR. The standard settings give 64 and 16; R-Type's (SM 10, e = 16) 14.
- VRAM-VRAM DMA waits for VBlank when started during display (H7-12; in burst mode it runs at
  once) and then completes at once; SATB DMA at VBlank, auto-repeat with DCR bit 4.
- The 3-bit colour levels are a linear ramp (n * 255 / 7).

## PSG (M4)

From Hudson's PSG manual (PB-1 to PB-12), unit-tested in `kiwi-core/src/psg.rs`: six 32 x 5-bit
wavetable channels stepping every F ticks of master / 6 (A4: F = 254 gives 440 cycles a
second); writes fill the waveform only while a channel is off and DDA is clear (pcetech.txt 10.),
the waveform address resets when DDA is written as 1 (PB-4) and when it goes from 1 to 0
(pcetech.txt 10.), DDA sends R6 to the DAC; R1/R5
attenuate 3 dB a step, AL 1.5 dB, silence at 45 dB (the manual's PB-10 example is a test); the LFO
steps channel 2 every F2 x FLF ticks and adds its value (-16..+15) to channel 1's F shifted by
0, 2 or 4; LF TRG resets channel 2's address. Output: 44.1 kHz stereo, each sample the exact
box average of the channels over its span; the DAC's 0-31 is centred at 16.

**Unverified (no allowed source gives it; pcetech.txt does not either):** the noise generator.
The manual gives its clock
(fmaster / (2 x 32 x 2 x NF), NF the complement of R7's five bits) but not its shift register;
Kiwi uses a 15-bit maximal-length LFSR (x^15 + x^14 + 1), NF = 0 taken as 32. Listening notes
must name the sounds that use noise (channels 5 and 6 with R7 bit 7). Also open: the exact
handling of F = 0 (taken as $1000) and of writes to R6 while a channel plays (ignored).

**The listening pass (2026-10-12): "All of the audio files sounded good"**, the M4 exit. It covered
the listening FLACs for Bonk's Adventure (with its noise hits, through the unverified LFSR),
Blazing Lazers and SF2'CE's DDA voices. The LFSR stays unverified, judged acceptable by ear.

## Picture shape (M3)

The game window shows the frame at its own size with each dot at its dot clock's pixel aspect: a
dot is `divider x 2/7` of a line wide (8/7 at 256 dots, master/4; 6/7 at 341, master/3; 4/7 at
512, master/2). That is NTSC's square-pixel rate (135/11 MHz for 480 lines, half for 240) over
the dot rate, with the master clock 6 x 315/88 MHz. Every dot clock spans the same 1024 master
clocks of the line, so all three give one shape, about 292.6 x 240: a television's 4:3 with the
picture inside its overscan, not stretched to the edges. Integer scaling steps the lines (2x of
240 lines is 585 x 480); Fill keeps the shape. Slot pictures, thumbnails and library art are a
fixed 4:3 256 x 192 copy (box-averaged), as in every Fruit Basket app.

In the apps (kiwi-ffi, max 512 x 263, overscan and no interlace), a frame is drawn at full height:
before shipping, both apps took any frame taller than half the core's max height for interlace (a
rule made for the SNES) and drew Kiwi's 224-242-line frames at half height. They fixed it on
their side (iOS 2a36f85, Android a8d5d5a: interlaced only over 1.5x the base height) before
Android v0.6.0 and TestFlight 0.8.0; Kiwi did not change.

## Backup RAM (M3)

The 2 KB backup RAM of the Tennokoe 2 / TurboBooster Plus / CD unit sits at bank $F7
($1EE000-$1EE7FF; the rest of the bank reads $FF, pcetech.txt 8.: "not mirrored") and is always
present: a HuCard-only machine with one attached is the case the battery-saving cards were
written for. pcedocs pce_io and pcetech.txt 8. give the lock: a write to $1807 with bit 7 set
enables it, a read of $1803 disables it; disabled, it reads $FF and ignores writes. (Neutopia
writes $48, $75, $80 to $1807: the last unlocks.) The frontends keep it as the card's battery save. Kiwi does not format it:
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
partway through a pass. Exactness needs bus-cycle timing (where in an instruction its write
happens), which Kiwi does not model: it ticks each instruction's cycles when the instruction
ends. No allowed source gives the HuC6280's per-cycle bus activity, so the tolerance stays.

## Titles

| Title | Size | Reset | Checkpoint (reviewed) | Furthest checked |
|---|---|---|---|---|
| Bonk's Adventure (USA) | 384 KB | E000h | @600 title | 1-1 played (M8), the window at full speed (M3) |
| Blazing Lazers (USA) | 384 KB | E000h | @1000 title | Area 1 played to GAME OVER and the continue screen (M8) |
| R-Type (USA) | 512 KB | E02Ah | @450 title | stage 1 played to GAME OVER, continued (M8); its placement: "Video" |
| Street Fighter II' - Champion Edition (Japan) | 2.5 MB | E000h | @2600 fight demo | a 1P fight, Ryu against Ken, over several rounds (M8; mapper, "Cards") |
| Neutopia (USA) | 384 KB | E11Ah | @3000 the shrine's sage | a new game to the Book of Revival and a File Cabinet save that continues after a reboot |
| Splatterhouse (USA) | 512 KB | E000h | @900 the first stage | the first stage played, lives lost (M8) |

All six files are in PC Engine byte order (not raw TurboGrafx dumps). The US cards need the
TurboGrafx-16 region ("Region"). The checkpoints were re-pinned at M7 after the VDC/VCE access
cycle moved the attract modes by a few frames (same scenes, reviewed again).

### Per title (M8)

Each title was played from power-on with a scripted pad (`kiwi-test <card> --frames 5400 --input
tests/inputs/m8-play.toml --shots ...`; Blazing Lazers with `m8-play-blazing.toml` for 6000) and
the shots reviewed (tools/review/m8, gitignored). Kiwi's speed on each is in "Speed" below. No title
has a per-game hack. What each one leans on, and what is still for the hand-play:

| Title | Plays | Leans on | Open |
|---|---|---|---|
| Bonk's Adventure | 1-1: walking, enemies, score, hearts lost | the background scroll, sprites | hand-play: full speed in the window, the feel of the jump |
| Blazing Lazers | Area 1: shots, power-ups, deaths (the fade to black and back to AREA-1), GAME OVER, CONTINUE | a vertical scroll over a 256-dot display, many sprites | none known |
| R-Type | stage 1: the BEAM gauge, deaths, GAME OVER, the CONTINUE count-down, continuing | a 336-dot display at 7.16 MHz, MWR sprite width 2 (14 cells a line, "Video") | its picture sits right of centre, as on hardware ("Video") |
| Street Fighter II' - Champion Edition | a 1P fight with the 2-button pad: rounds, KO, the timer | the SF2 mapper ("Cards"), the Avenue Pad 6 ("Avenue Pad 6") | hand-play: III-VI on the punches and kicks |
| Neutopia | a new game to the Book of Revival; the File Cabinet save, a reboot and Continue (the compat.rs gate) | the backup RAM ("Backup RAM") | hand-play: the same in the window, the .brm kept across launches |
| Splatterhouse | the first stage: blows, enemies, lives lost | sprites over a scrolled background | none known |

Not modelled and not needed by these six: the mid-line VDC register latch and the raster
interrupt's position within the line ("Known differences"); SuperGrafx and CD-ROM² (post-v1.0).

## Speed (M8)

`scripts/bench-m8.sh ROMS` builds `--profile dist` and runs `kiwi --bench` on each title, best of
two runs, to a fixed frame from power-on (Neutopia with its slot-save walk, 11400 frames; the others
3000 with no input), checking the frame hash on every run. Gate: p99 <= 16.7 ms and fps >= 60.05.
**The M8 gate passed on Apple Silicon (A18 Pro, 2026-10-12, c02aa20):** 6 of 6, best of two
under dist, every hash matching; p99 0.94-1.09 ms, 1460-1742 fps (on the Mac).
On the Windows development PC (2026-10-12, 17d5f9e), all six pass too:

| Title | Hash | fps (best) | p99 |
|---|---|---|---|
| Bonk's Adventure | 1202fa3f22ebc729 | 1929 | 0.64 ms |
| Blazing Lazers | 55eb6db04fe7f390 | 1806 | 0.64 ms |
| R-Type | a4d08e4e2e65026f | 1718 | 0.66 ms |
| Street Fighter II' - Champion Edition | 6a61d9d8b4a7dcba | 1828 | 0.61 ms |
| Neutopia | 9e812ab866cdf5d5 | 1958 | 0.74 ms |
| Splatterhouse | c0dcca3df6828183 | 2127 | 0.53 ms |

## Public test ROMs

| ROM | Licence | Used |
|---|---|---|
| Chris Covell: CPU Timing Test 1.0, Pad Test, Screen Dimension Test (chrismcovell.com/data/, the author's host; sha256 in CLEAN-ROOM) | none stated | locally only (M7: never committed, not fetched in CI); results below |

### Chris Covell's tests (M7, run locally)

`tools/tests/covell` (gitignored). Run with `kiwi-test <rom> --frames N --png out.png`
(`--six-button` for the Avenue Pad 6) and compared with the hardware photographs in each
package.

| Test | Result | Notes |
|---|---|---|
| Pad Test | pass | With the 2-button pad, I lights I. With the Avenue Pad 6 (`--six-button`), I + III + V light exactly the buttons labelled I, III and V on the test's own drawing of the pad. Its source reads the second set's nibble as bits 0-3 = III, IV, V, VI, Kiwi's order: **the Avenue Pad 6 label order is verified** |
| CPU Timing Test, 2- to 8-cycle pages (RAM) | pass on the instruction counts: every page's split is vertical, as on hardware | Needed two fixes it found: colour-table writes now land mid-line (the dots the beam has passed keep the old colour), and ST0/ST1/ST2 take 5 cycles (Hudson's 4 + the VDC access cycle), as the test's 5-cycle page shows on hardware. The split stands about 20 dots further left than on the hardware photograph on every page: a constant offset, the dot within the line at which Kiwi raises VBlank ("Known differences") |
| CPU Timing Test, X-cycle page (block transfers) | RAM rows as hardware; VRAM rows differ | The test sizes its VRAM block transfers for about 8 cycles a byte on hardware ($33 bytes to a line); Kiwi charges 7 (6 + the VDC access cycle) and does not model the VDC's access slots ("Known differences") |
| Screen Dimension Test | runs (its 256 x 240 panel and corner sprites draw) | No hardware photograph in the package; its readme's measured largest visible pictures (282 x 242 at 5.37 MHz from HSW 2, HDS 0; 377 at 7.16 MHz; 565 at 10.74 MHz; 242 lines) agree with pcetech.txt 9.'s table used for "Video"'s window check. Kiwi's frame is the display lines (here 240), not the 242-line visible area: the frame size the apps scale (docs/ffi-v1.3.md) |


## Known differences

What Kiwi does not do as the hardware does, with the cause. None of these shows in the exit
cards' checkpoints.

| Area | Kiwi | Cause |
|---|---|---|
| Mid-line VDC writes | each line's background and sprites are drawn when it starts; a VDC register write during a line (scroll, CR) shows from the next line. Colour-table writes do land mid-line (the line is converted to colours up to the beam first), but without pcetech.txt 6.'s stretched dot during the CPU's access | no allowed source gives the dot at which the VDC latches BXR/BYR/CR within the line; H7-7's "valid with the next scanning line" is followed |
| Where in the line interrupts fire | VBlank and RCR are raised as the line starts (horizontal sync) | Covell's CPU Timing Test puts the hardware's raster split about 20 dots (some 80 master clocks) right of Kiwi's on every page: the interrupt comes later in the line than Kiwi raises it. Moving it shifts all game timing; left for a later revision with the checkpoints re-reviewed |
| VRAM block transfers | 7 cycles a byte (6 + the VDC access cycle) | Covell's X-cycle page shows about 8 on hardware, from the VDC's access slots (MWR's VM table, H7-8; BSY), which Kiwi does not model |
| VCR and the repeated display | the display window is VSW + VDS + 3 lines down, VDW + 1 lines; VCR is not used | pcetech.txt 7. describes the display counter restarting after VDW + 3 + VCR lines (a second picture when VCR is short); no exit card relies on it |
| Frame length | 262 lines, 263 with VCE CR bit 2 | pcetech.txt 7. counts 263 lines (14 + 242 + 4 + 3) and calls CR bit 2 an edge blur that alternates lines between frames; Hudson's VCE manual documents only bits 0-1. Kiwi's reading of bit 2 as the 263-line frame (the alternation) is unverified |
| DMA durations | VRAM-VRAM DMA completes at once (at VBlank, or at once in VBlank/burst); SATB DMA copies at VBlank | pcetech.txt 5.4 gives only the DS line; no source gives the transfer rates |
| VRAM reads past 32K words | read the low half (the mirror) | pcetech.txt 5.: "sometimes reading mirrored VRAM returns corrupted data" |
| VDC busy flag (BSY) and the MWR VRAM access modes | VRAM accesses are never delayed; VM's slot table (H7-8) is not modelled; CM and SM 01's 2-dot 4-colour modes draw 16 colours | rare settings; no exit card uses them |
| Sprite search during short blanking | the H7-19 limits per line; which sprites a too-wide display drops is approximate | pcetech.txt 5.3, note 1: "the exact relation ... is unclear" |
| CPU bus timing within an instruction | the cycles of an instruction are ticked when it ends | no allowed source gives per-cycle bus activity (timer.pce check 8's tolerance) |
| CSL/CSH while switching | 3 cycles | pcetech.txt 2.: unknown whether a speed change costs more |
| TMA with several bits | the lowest selected MPR | pcetech.txt 2.: "values from several MPRs are combined ... I have not figured out exactly how" |
| TSB/TRB N and V | from the operand (Hudson) | pcetech.txt says from the result ("CPU") |
| Noise LFSR | 15-bit, taps 15/14 | no allowed source ("PSG"); unverified, judged acceptable by ear (the listening pass, 2026-10-12) |
| CD sense bit ($1000 bit 7) | 1 (no CD unit) while the backup RAM answers | the backup RAM is the CD unit's (pcetech.txt 8.), but games that check bit 7 would then look for a CD system; Neutopia does not check it |
