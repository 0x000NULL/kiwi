# Kiwi

Fruit Basket No. 18: a from-scratch PC Engine / TurboGrafx-16 emulator in Rust, for HuCards.
No BIOS, ever: HuCards need none.

**v1.0.0 (2026-10-13)** is out: on the desktop (Windows, Linux, macOS x64 and arm64) through the
Fruit Basket launcher v1.4.0 and its site feed, and in the Fruit Basket apps (Android v0.6.0,
TestFlight 0.8.0). What changed is in `CHANGELOG.md`; how to start, in `QUICKSTART.md`.
Compatibility is in `docs/COMPAT.md`, the sources Kiwi is written from are in
`docs/CLEAN-ROOM.md`, and building, testing and the project's rules are in `CONTRIBUTING.md`.

```
cargo run --release -p kiwi-frontend -- --headless --frames 60 --dump out.png <card.pce>
```

MIT licensed (see `LICENSE`). The Fruit Basket and Kiwi names, marks and icons are not covered
by the MIT License; see `NOTICE`.

## Credits

Kiwi is written from Hudson Soft's HuC6280, HuC6270, HuC6260 and PSG manuals and from Charles
MacDonald's *TurboGrafx-16 Hardware Notes* (http://cgfm2.emuviews.com/), among the sources listed
in `docs/CLEAN-ROOM.md`.
