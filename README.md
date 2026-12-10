# f75-probe

Windows configurator for the AULA F75 keyboard over wired USB (HID feature reports) or its 2.4 GHz receiver (20-byte report `0x13` frames, see `src/dongle.rs`), via `hidapi`. Macros are wired-only: the receiver has no macro read command.

- `f75-probe` — CLI probe: reads and backs up the config, optional brightness write test.
- `f75-studio` — GPUI app for remapping, lighting and macros.

```sh
cargo run -- backup.bin                     # back up config
cargo run --features studio --bin f75-studio
cargo test -- --ignored                     # live round-trip tests; writes to the keyboard and restores
```

Close AULA's `OemDrv.exe` first; it holds the same HID channel. Background research: [docs/FEASIBILITY.md](docs/FEASIBILITY.md).
