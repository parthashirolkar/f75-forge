# f75-probe

Windows configurator for the AULA F75 keyboard (wired USB), talking HID feature reports via `hidapi`.

- `f75-probe` — CLI probe: reads and backs up the config, optional brightness write test.
- `f75-studio` — GPUI app for remapping, lighting and macros.

```sh
cargo run -- backup.bin                     # back up config
cargo run --features studio --bin f75-studio
cargo test -- --ignored                     # live round-trip tests; writes to the keyboard and restores
```

Close AULA's `OemDrv.exe` first; it holds the same HID channel. Background research: [docs/FEASIBILITY.md](docs/FEASIBILITY.md).
