# Kiwi

Kiwi is a PC Engine and TurboGrafx-16 emulator for Windows, macOS and Linux. It's part of Fruit Basket: 15
console emulators and one launcher. No BIOS file needed.

<img src="docs/media/hero.gif" alt="Kiwi running Bonk's Adventure" width="480">

[![Download the Fruit Basket launcher](https://img.shields.io/badge/download-Fruit%20Basket%20launcher-c0392b)](https://projects.ethanaldrich.net/fruit-basket/launcher/) [![Latest release](https://img.shields.io/github/v/release/0x000NULL/kiwi?label=release)](https://github.com/0x000NULL/kiwi/releases/latest) [![GitHub downloads](https://img.shields.io/github/downloads/0x000NULL/kiwi/total?label=GitHub%20downloads)](https://github.com/0x000NULL/kiwi/releases) [![License: MIT](https://img.shields.io/github/license/0x000NULL/kiwi)](LICENSE)

Or download Kiwi alone: https://projects.ethanaldrich.net/fruit-basket/kiwi/ · Compatibility list: https://projects.ethanaldrich.net/fruit-basket/kiwi/compat.txt.html

Kiwi is Fruit Basket No. 18. It's a PC Engine / TurboGrafx-16 emulator for HuCards, written from
scratch in Rust. HuCards don't need a BIOS, so Kiwi doesn't use one.

v1.0.0 came out on 2026-10-13. On the desktop (Windows, Linux, macOS x64 and arm64), you get it through the
Fruit Basket launcher v1.4.0 and its site feed. It's also in the Fruit Basket apps (Android v0.6.0, TestFlight
0.8.0).

`QUICKSTART.md` is how to start, and `CHANGELOG.md` is what changed. Compatibility is in `docs/COMPAT.md`. The
sources Kiwi is written from are in `docs/SOURCES.md`. Building, testing and the project's rules are in
`CONTRIBUTING.md`.

```
cargo run --release -p kiwi-frontend -- --headless --frames 60 --dump out.png <card.pce>
```

## How it's built

Most of this code is written by an AI coding agent. I set the rules it works under and the
documents it can use. I write some of the code myself and review the rest. I test the builds by
hand and decide what ships. `docs/SOURCES.md` lists what it's written from, and
`docs/COMPAT.md` lists what was tested.

## Licence

MIT licensed (see `LICENSE`). The Fruit Basket and Kiwi names, marks and icons are not covered
by the MIT License. See `NOTICE`.

## Credits

Kiwi is written from Hudson Soft's HuC6280, HuC6270, HuC6260 and PSG manuals. It also uses Charles
MacDonald's *TurboGrafx-16 Hardware Notes* (http://cgfm2.emuviews.com/). The full list of sources is in
`docs/SOURCES.md`.
