# kiwi-ffi: CORE-ABI mapping (approved 2026-10-12)

Kiwi's C ABI for the Fruit Basket apps, prefix `fb_kiwi_`, an rlib like every FFI crate
(fruit-basket-ios `docs/CORE-ABI.md`). Kiwi implements all of v1.0 and v1.1, nothing of v1.2
(one screen, no touch, no lid) and none of v1.3's PlayStation calls (pads and axes, discs,
memory cards), plus two Kiwi extras in the "core-specific extras" sense of v1.0
(`fb_nes_set_zapper`, `fb_gb_set_dmg_palette`). `fb_kiwi_abi_minor()` returns 3: the revision Kiwi
was mapped against. The extras are core-specific, not an ABI revision (approved
2026-10-12); every exit card runs without either call.

## What v1.0 / v1.1 mean for Kiwi

| Call | Kiwi |
|---|---|
| `fb_kiwi_create(rom, len, bios, bios_len, out)` | A HuCard image in memory (`.pce`): a 512-byte copier header is stripped, a raw TurboGrafx dump (bit-reversed) is turned around. `bios` is ignored (HuCards need none; never a BIOS); pass NULL/0. Empty, over 2.5 MB, or not whole 8 KB banks is `FB_ERR_ROM`. Unzipping is the app's job |
| `FbInfo` | `width 256, height 240` (the base picture); `fps_num 715909, fps_den 11921` (the master clock 21477270 Hz over 262 lines of 1365 clocks, reduced; about 60.054 Hz); `sample_rate 48000`; `ports 1` |
| `FbDisplay` (v1.1) | base 256 x 240, max 512 x 263, `tv_par` 8/7, flags `FB_DISPLAY_VARIABLE_SIZE` |
| `fb_kiwi_frame_size` (v1.1) | the VCE's picture: width 256, 341 or 512 (the dot clock: 5.37, 7.16 or 10.74 MHz), height = the last frame's display lines (typically 224-242). Changes only on `run_frame`, `state_load` or `reset` |
| `fb_kiwi_framebuffer` | `frame_width x frame_height` RGBA8888, tightly packed, A = 255, allocated once at 512 x 263. The VCE's 9-bit colours expanded to 8 bits a channel |
| input mask | port 0. Bits 0-7 as v1.0 by position: A = I (the right button), B = II, Select, Start = RUN, the D-pad. The Avenue Pad 6's extra buttons: bit 8 R = VI, 9 L = V, 10 X = III, 11 Y = IV (as the desktop frontend's pad mapping). Other ports and bits are ignored |
| `audio_read` | 48 kHz stereo, resampled from the PSG's 44.1 kHz (Catmull-Rom), paced by the master clock: exactly 48000 frames per emulated second |
| `sram_*` | the 2 KB backup RAM (the Tennokoe 2 / TurboBooster Plus / CD unit's, bank $F7; COMPAT "Backup RAM"), always present: `sram_size` is 2048 for every card. `sram_write` takes exactly 2048 bytes (`FB_ERR_SAVE` otherwise). `sram_dirty` turns true when the game writes it |
| `state_*` | Kiwi's own versioned format: `KIWI`, version, the card's identity (FNV-1a 64 of the image as loaded), then the machine (about 80 KB). Another card's state, another version's or garbage is `FB_ERR_STATE` and changes nothing |

**The picture's shape.** Every dot clock spans the same TV picture (COMPAT "Picture shape": the
pixel aspect is the divider x 2/7, so 256, 341 and 512 dots are all about 292.6 square pixels
wide), so v1.1's rule is right unchanged: the app draws every frame into the rectangle computed
from the base 256 x 240, and the TV option stretches it by 8/7. Kiwi does not set v1.3's
`FB_DISPLAY_ASPECT_4_3`: the PC Engine's picture is about 292.6 x 240 (1.22:1), not 4:3. A
224-line frame drawn into the 240-line base stretches 240/224 vertically, as v1.3 says for Fig.

**States and the backup RAM.** A state carries the machine, including the backup RAM it was made
with, but `state_load` keeps the live backup RAM, as the desktop frontend does: rewinding or
resuming never rolls a save back (the same reasoning as v1.3 §6 for Fig's memory cards; the
backup RAM sits in a separate unit, not in the card). `reset` keeps it too.

**Host inputs.** The buttons, the region and the pad are host inputs (v1.2 rule (d)): `reset` and
`state_load` keep them.

## Kiwi extras

```c
// Kiwi. Port $1000 bit 6: true for a TurboGrafx-16 (US, the default), false for a PC Engine
// (Japan). US cards check it and lock out on a PC Engine; the app takes it from the file name
// ("(USA)" -> true, "(Japan)" -> false), as the desktop frontend does. A host input: reset and
// state_load keep it. Games read it at boot: set it before the first frame (or reset after).
void fb_kiwi_set_region(FbCore* core, bool us);

// Kiwi. Plugs the Avenue Pad 6 (true) or the 2-button pad (false, the default) into port 0:
// III-VI then read from mask bits 10, 11, 9, 8. Games not made for it can misread it, so it is a
// per-game choice (the desktop frontend's Settings > Controller). A host input.
void fb_kiwi_set_six_button(FbCore* core, bool on);
```

Exact semantics, both calls:

| | `fb_kiwi_set_region` | `fb_kiwi_set_six_button` |
|---|---|---|
| Default | `true` (US) | `false` (2-button pad) |
| When it may be called | any time after create, any number of times; NULL is ignored | the same |
| Takes effect | at once: the next read of port $1000 returns the new bit 6. Games read it while booting, so set it after create and before the first `run_frame`; a change later reaches the game at its next `reset` | at once: the pad port's next read answers as the chosen pad (switching it off drops III-VI there) |
| `reset` | kept | kept |
| `state_load` | kept: the app's value wins over the one the state was made with | kept, the same |
| `state_save` | recorded in the machine but never restored over the host's value | the same |

Why the region is a call: the image's bytes do not say where a card was sold (a No-Intro "(USA)"
dump is not bit-reversed), and every US exit card (Bonk's Adventure, Blazing Lazers, Neutopia,
R-Type, Splatterhouse) shows a lockout screen on a PC Engine, while the Japanese SF2'CE runs the
same on both. US is the default because the US cards are the ones that check. An app that never
calls it plays the five US exit cards and SF2'CE.

Why the pad is a call: the Avenue Pad 6 answers every second read of the pad port with its III-VI
set, which a 2-button game can misread as all four directions held. v1.3's `FbPadKind` names
PlayStation pads, so a new kind there would be a new CORE-ABI revision; a Kiwi extra keeps it
local.

## Tests (kiwi-ffi/tests/abi.rs)

`abi_minor() == 3`; `info` and `display` as in the table; garbage, oversize and NULL images
refused; the golden (below); audio paced by the master clock (48000 a second within 2%, exact
against the clock), non-silent from psg.pce, the 200 ms ring; `frame_size` follows the dot
clock (256 / 341 / 512) only on `run_frame`, with the pointer fixed; buttons (bits 0-11, port 0
only), region and pad reach the machine; host inputs survive reset and state load; reset boots
the same picture again; state round trip (save at 60, run 60, load, run 60, same hash); another
card's, another version's, garbage and truncated states change nothing; the backup RAM: size,
2048-only writes, dirty and read, kept by a state load and a reset; NULL safety on every call.
`cargo build --target aarch64-apple-ios(-sim) -p kiwi-ffi` in CI, and `cargo check --target
aarch64-linux-android`.

**The golden** (for review): Kiwi's own `tests/roms/bin/hello.pce` (MIT;
shipped as the release asset `hello.pce`) through `fb_kiwi_create`, then 60 `fb_kiwi_run_frame`
calls with no input. The frame is 256 x 240, and the FNV-1a 64 (offset basis cbf29ce484222325,
prime 100000001b3) of its 256 x 240 x 4 framebuffer bytes is **`d43d374ff677d59d`**: the same
picture as the reviewed screen golden hello @60 in `tests/golden.toml` (xxh3 `e86667c9393c4550`),
which the test also checks.

## History

- 2026-10-12: proposed (M6); approved the same day: the mapping as written,
  the golden `d43d374ff677d59d`, and the two extras as core-specific extras.
