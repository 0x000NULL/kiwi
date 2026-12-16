# Kiwi: quick start

Kiwi is a PC Engine / TurboGrafx-16 emulator, Fruit Basket No. 18. It has its own library, a pause
panel, save-state slots, rewind, fast-forward and resume where you left off. It plays HuCards: a
`.pce` image, or a `.zip` holding one. The image works with or without the 512-byte copier header. Raw
TurboGrafx dumps are detected and turned around. You don't need a BIOS file, because HuCards don't use
one. CD-ROM² and SuperGrafx games are not supported.

## Run it

- Windows: unzip, then double-click `kiwi.exe` or run it from a terminal.
- macOS (x64 and arm64): run `tar xzf kiwi-*.tar.gz`, then `./kiwi`.
  - The binary isn't notarised, so the first launch may need *System Settings › Privacy &
    Security › Open Anyway*.
- Linux: run `tar xzf kiwi-*.tar.gz`, then `./kiwi`. It needs ALSA (`libasound2`) and an X11 or
  XWayland display.

If you run it with no arguments, the library opens. Add your game folder in *Settings › System*,
or give it on the command line:

```
kiwi --library "D:\Games\PC Engine"
kiwi "D:\Games\PC Engine\Bonk's Adventure (USA).pce"   # play straight away
kiwi --slot 2 "Bonk's Adventure (USA).pce"             # start from save-state slot 2 (1-8)
kiwi --no-resume "Bonk's Adventure (USA).pce"          # start fresh, without the resume point
kiwi --fullscreen --exit-on-quit "Some Game.pce"       # for launchers and the couch
```

`--fullscreen` is for that run only (nothing is saved). `--exit-on-quit` makes Quit in the pause panel close
the program instead of opening the library.

## Region

US cards check that they run on a TurboGrafx-16 and stop on a PC Engine. Kiwi takes the region
from the file name: "(USA)" plays as a TurboGrafx-16, "(Japan)" as a PC Engine. A name with
neither plays as a TurboGrafx-16 when the image is a raw (bit-reversed) TurboGrafx dump. Otherwise it
plays as a PC Engine. If a US card shows only a lockout screen, add "(USA)" to its file name.

## The picture

The PC Engine draws at three dot clocks (256, 341 or 512 dots a line). All of them fill the same
TV picture, about 292 x 240 square pixels, so Kiwi shows every game at that shape. Integer scaling
scales the lines by whole steps.

## Keys (defaults, rebindable in Settings)

| PC Engine | Keyboard | Gamepad |
|---|---|---|
| D-pad | arrows | D-pad |
| I / II | X / Z | South / East |
| Select / Run | Right Shift / Enter | Select / Start |
| III / IV / V / VI (Avenue Pad 6) | A / S / D / C | West / North / LB / RB |

Other keys:
- Esc pause, Tab fast-forward, Backspace (held) rewind, N frame step (paused)
- F5 save state, F7 load state, F2 the states screen
- F6 write the backup RAM now, F4 reset
- F11 full screen, F12 screenshot

On a gamepad, Guide pauses, or hold Select and Start together for a second.

The Avenue Pad 6 (six buttons, for Street Fighter II' Champion Edition) is off by default. The
switch is in *Settings › System › Controller*. Games not made for it can misread it.

## Files

Battery saves go in the backup RAM, the 2 KB of the Tennokoe 2 / TurboBooster Plus / CD unit. There's one
per game: `<data dir>/kiwi/bram/<game>.brm` (`%APPDATA%\kiwi\bram` on Windows). Save states go
next to the card as `<game>.s<N>.state`, each with a picture. Slot 9 is the resume point. A save
state never rolls the backup RAM back.

## What runs

`docs/COMPAT.md` lists every game and test checked. Sound is the console's own: the PSG's six
wavetable channels, with DDA samples, noise and the LFO, at 44.1 kHz. The volume is in
*Settings › Controls · Screen & sound*. The output device is in *Settings › System › Sound & timing*.
