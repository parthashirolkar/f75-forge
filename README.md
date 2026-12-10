# F75 Forge

An unofficial Windows configurator for the AULA F75 keyboard, written in Rust. It works over the USB cable or the 2.4 GHz receiver, so you don't need AULA's own driver (`OemDrv.exe`).

> **Disclaimer:** F75 Forge is an independent, unofficial project. It is not affiliated with, endorsed by, or sponsored by AULA or its parent company. "AULA" and "F75" are trademarks of their respective owners and are used here only to name the hardware this app works with. Some interface icons are adapted from AULA's own configuration utility, and the app logo uses the AULA name; all rights in them belong to their owners. The protocol was worked out from public projects and by reverse engineering the vendor app for interoperability. Use at your own risk.

## What's in the box

**`f75-studio`**: desktop app (GPUI)

- **Keys**: a drawn F75 with Base and Fn layers. Remap a key, or bind it to an onboard macro. Edits stay as drafts, marked with a pending badge, until you apply them. Esc, modifiers, Fn, the F-row and the knob can't be remapped yet.
- **Macros**: record a key sequence into the keyboard's onboard macro memory. The editor shows how much room is left. Over the cable only.
- **Lighting**: 15 built-in effects plus Off (Solid, Breathing, Rainbow, Flash, Raindrops, Wheel, Ripple, Twinkle, Snake, Neon stream, Reaction, Sine wave, Windmill, Waterfall, Blossom), with brightness, speed and color where the effect supports them. An animated preview shows the effect before you apply it.
- **Safe writes**: Apply re-reads the keyboard first and refuses if it changed since your last read. It saves a backup, then checks every write by reading it back, and restores the original if anything fails. Backups go to `%LOCALAPPDATA%\F75 Studio\Backups`.

**`f75-probe`**: command-line tool. It finds the keyboard, saves its 128-byte settings block to a file, and can optionally run a brightness write test that restores the original afterwards.

## Connections

| | Wired USB (`258A:010C`) | 2.4 GHz receiver (`3554:FA09`) |
|---|---|---|
| Settings and lighting | ✓ | ✓ |
| Lighting colors (palette) | ✓ | ✓ |
| Key remapping | ✓ | ✓ |
| Macros | ✓ | ✗ (the receiver can't read macro memory back) |

Over the receiver, the app checks that it's paired with an F75. The radio drops a few percent of messages, so reads are re-sent and writes are restarted (up to 5 attempts), and every write is still checked by reading it back. If the keyboard is asleep, press a key to wake it.

Bluetooth isn't supported.

## Usage

Close AULA's `OemDrv.exe` first, since it uses the same channel to the keyboard.

```sh
cargo run --release --features studio --bin f75-studio   # the app
cargo run -- backup.bin                                   # save the settings block
cargo run -- --test-brightness backup.bin                 # save it, then test one write
cargo test                                                # unit tests
cargo test -- --ignored                                   # wired hardware round trips; writes to the keyboard, then restores it
```

## Releases

Push a tag matching the `Cargo.toml` version (`git tag v0.1.0 && git push origin v0.1.0`). GitHub Actions builds and tests, packages a per-user NSIS installer with [cargo-packager](https://github.com/crabnebula-dev/cargo-packager) and publishes it as a GitHub release. To build the installer locally: `cargo install cargo-packager --version 0.11.8 --locked`, then `cargo build --release --features studio --bins`, then `cargo packager --release -f nsis`. Release builds need `fxc.exe` from the Windows SDK; set `GPUI_FXC_PATH` if it isn't on SDK 10.0.26100.

## Layout

- `src/lib.rs`: device discovery, settings and keymap read/write
- `src/dongle.rs`: receiver transport (20-byte frames on report `0x13`)
- `src/lighting.rs`, `src/macros.rs`: palette and effects, onboard macros
- `src/bin/f75-studio/`: the app
- `docs/FEASIBILITY.md`: background research and protocol sources
