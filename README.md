# Kiwi

Fruit Basket No. 18: a from-scratch PC Engine / TurboGrafx-16 emulator in Rust, for HuCards.
No BIOS, ever: HuCards need none.

Work in progress; see `PROGRESS.md`. Compatibility is in `docs/COMPAT.md`, and the sources Kiwi is
written from are in `docs/CLEAN-ROOM.md`.

```
cargo run --release -p kiwi-frontend -- --headless --frames 60 --dump out.png <card.pce>
```

MIT licensed.

## Credits

Kiwi is written from Hudson Soft's HuC6280, HuC6270, HuC6260 and PSG manuals and from Charles
MacDonald's *TurboGrafx-16 Hardware Notes* (http://cgfm2.emuviews.com/), among the sources listed
in `docs/CLEAN-ROOM.md`.
