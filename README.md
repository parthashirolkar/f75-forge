# F75 Forge

An unofficial configurator for the AULA F75 keyboard on Windows and Linux, written in Rust. It works over the USB cable or the 2.4 GHz receiver, so you don't need AULA's own driver (`OemDrv.exe`).

> **Disclaimer:** F75 Forge is an independent, unofficial project. It is not affiliated with, endorsed by, or sponsored by AULA or its parent company. "AULA" and "F75" are trademarks of their respective owners and are used here only to name the hardware this app works with. Some interface icons are adapted from AULA's own configuration utility, and the app logo uses the AULA name; all rights in them belong to their owners. The protocol was worked out from public projects and by reverse engineering the vendor app for interoperability. Use at your own risk.

## What's in the box

**`f75-studio`**: desktop app (GPUI)

- **Keys**: a drawn F75 with Base and Fn layers. Remap a key, or bind it to an onboard macro. Edits stay as drafts, marked with a pending badge, until you apply them. Esc, modifiers, Fn, the F-row and the knob can't be remapped yet.
- **Macros**: record a key sequence into the keyboard's onboard macro memory. The editor shows how much room is left. Over the cable only.
- **Lighting**: 15 built-in effects plus Off (Solid, Breathing, Rainbow, Flash, Raindrops, Wheel, Ripple, Twinkle, Snake, Neon stream, Reaction, Sine wave, Windmill, Waterfall, Blossom), with brightness, speed and color where the effect supports them. An animated preview shows the effect before you apply it.
- **Safe writes**: Apply re-reads the keyboard first and refuses if it changed since your last read. It saves a backup, then checks every write by reading it back, and restores the original if anything fails. Backups go to `%LOCALAPPDATA%\F75 Studio\Backups` on Windows and `~/.local/share/f75-forge/backups` on Linux.
- **Updates**: the installed app checks GitHub for a newer release at startup and offers to install it. Updates are signature-checked before they replace anything.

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

## Install

- **Windows**: run `f75-studio_<version>_x64-setup.exe` from the [latest release](https://github.com/parthashirolkar/f75-forge/releases/latest). It installs per user, with no admin prompt. Close AULA's `OemDrv.exe` first, since it uses the same channel to the keyboard.
- **Linux**: download `f75-studio_<version>_x86_64.AppImage`, `chmod +x` it, and run it. It runs on any x86_64 distro with glibc 2.35 or newer (Fedora 36+, Debian 12+, Ubuntu 22.04+) and needs a Vulkan driver, which Mesa provides. Keep the AppImage somewhere you can write to, such as `~/Applications`, so it can update itself.

### Linux device access

By default only root can open `/dev/hidraw*`. On first run the app finds the keyboard, says access is denied, and shows **Grant access**. That asks for your password through polkit, then installs this rule as `/etc/udev/rules.d/70-f75-forge.rules`:

```
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="258a", ATTRS{idProduct}=="010c", TAG+="uaccess"
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="3554", ATTRS{idProduct}=="fa09", TAG+="uaccess"
```

`uaccess` gives the user at the seat access to just these devices. `f75-probe --grant-access` does the same from a terminal. You only need to do it once per machine.

## Usage

Linux builds need `libudev`, `libxkbcommon` (with x11) and `libxcb` headers: `sudo dnf install systemd-devel libxkbcommon-x11-devel libxcb-devel` on Fedora, `sudo apt install libudev-dev libxkbcommon-x11-dev libxcb1-dev` on Debian/Ubuntu.

```sh
cargo run --release --features studio --bin f75-studio   # the app
cargo run -- backup.bin                                   # save the settings block
cargo run -- --test-brightness backup.bin                 # save it, then test one write
cargo test                                                # unit tests
cargo test -- --ignored                                   # wired hardware round trips; writes to the keyboard, then restores it
```

## Releases

Bump `version` in `Cargo.toml`, merge, then push a matching tag (`git tag v0.1.1 && git push origin v0.1.1`). GitHub Actions builds and tests on both platforms, packages a per-user NSIS installer (Windows) and an AppImage (Linux, built on Ubuntu 22.04 for its older glibc) with [cargo-packager](https://github.com/crabnebula-dev/cargo-packager), and publishes a GitHub release.

Tag builds sign both packages with the updater key (repo secrets `UPDATER_PRIVATE_KEY` and `UPDATER_PRIVATE_KEY_PASSWORD`) and upload `latest.json`. The app reads that manifest from `releases/latest/download/latest.json`, checks the signature against the public key in `src/bin/f75-studio/update.rs`, then runs the new installer (Windows) or replaces the AppImage file in place (Linux) and restarts. Only release builds that were installed or run as an AppImage update themselves, never `cargo run` builds. If the private key is lost, installed copies can't verify new releases: generate a new pair with `cargo packager signer generate`, update the public key and secrets, and users install that release by hand once.

Local packages: `cargo install cargo-packager --locked`, then `cargo build --release --features studio --bins`, then:

- Windows: `cargo packager --release -f nsis`. Release builds need `fxc.exe` from the Windows SDK; set `GPUI_FXC_PATH` if it isn't on SDK 10.0.26100.
- Linux: `./scripts/appimage-tools.sh && cargo packager --release -f appimage`. On distros whose libraries are newer than linuxdeploy's `strip` (Fedora 45, for one), add `NO_STRIP=1`. An AppImage built on a new distro won't run on older ones, so ship the CI build.

## Layout

- `src/lib.rs`: device discovery, settings and keymap read/write
- `src/dongle.rs`: receiver transport (20-byte frames on report `0x13`)
- `src/lighting.rs`, `src/macros.rs`: palette and effects, onboard macros
- `src/access.rs`: Linux udev rule for device access
- `src/bin/f75-studio/`: the app (`update.rs`: self-update)
- `vendor/xattr`: xattr 0.2.3 patched for current libc (gpui depends on it)
- `docs/FEASIBILITY.md`: background research and protocol sources
