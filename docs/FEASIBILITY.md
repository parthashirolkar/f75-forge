# AULA F75 app feasibility (Windows-first)

**Assessment: feasible.** GPUI has a Windows backend, Windows HID access is available through `hidapi`, and there are public F75 implementations to use as protocol references. The unresolved risk is device/connection variation: protocol notes warn that wired USB and the 2.4 GHz receiver expose different HID collections and protocols. This assessment combines public primary sources with read-only local inspection; it does not establish that every F75 revision or transport works.

## UI: Rust GPUI on Windows

GPUI's current README explicitly supports Windows: Win32 provides windowing, DirectWrite text, and no platform features are required. GPUI's examples page identifies DirectX 11 as its Windows renderer. The README labels GPUI active development and pre-1.0, so API churn is the practical cost. [GPUI README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md), [GPUI examples](https://gpui.rs/examples/)

## HID: Rust `hidapi` on Windows

The Rust [`hidapi` crate](https://docs.rs/hidapi/latest/hidapi/) offers a `windows-native` feature that calls Windows `hid.dll` directly without building the C HIDAPI library. Its API includes feature-report reads and writes; the underlying Windows `HidD_SetFeature` sends a feature report to a HID top-level collection. [HidDevice API](https://docs.rs/hidapi/latest/hidapi/struct.HidDevice.html), [Microsoft `HidD_SetFeature`](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/hidsdi/nf-hidsdi-hidd_setfeature)

The public F75 wired protocol uses 520-byte HID feature reports with report ID `0x06`. Its notes caution that a device can expose multiple vendor-defined collections with the same VID/PID, and that probing by report ID or returned width alone can select the wrong collection. Their verified wired probe checks for the `0x84` configuration reply signature `5A A5`. [keylux F75 protocol notes](https://github.com/SibteProf/keylux/blob/main/docs/PROTOCOL.md)

## Public protocol implementations

- [`keylux`](https://github.com/SibteProf/keylux) is a Rust implementation with a detailed, hardware-verified protocol document. It supports the F75 over USB and documents the wired feature-report path and the distinct receiver protocol. The notes include concrete safety limits: avoid configuration writes over radio and validate configuration reads before writing.
- [`Lumen75`](https://github.com/whiskey00/lumen75) is an unofficial Windows app with Rust HID and protocol code for the F75; its README describes wired, receiver, and Bluetooth paths, plus tested lighting, remapping, and settings. It says to close AULA's `OemDrv.exe` while using it, since both apps use the keyboard's channel. [Lumen75 README and development notes](https://github.com/whiskey00/lumen75)
- `aula-f75-linux` already pairs a Rust device backend with a GPUI interface for wired key remapping and lighting. It uses Linux `hidraw`, and its README flags unresolved upstream licensing. [Rust and GPUI project](https://github.com/daschinmoy21/aula-f75-linux)
- [`aula-f75-software`](https://github.com/Baklatech/aula-f75-software) is a Windows/Linux wired configurator for lighting, remapping, macros, and profiles. Its author reports testing one tri-mode F75 over cable; the dongle is untested. It is GPL-3.0, so reuse of its code carries that license; its protocol knowledge is still useful as reference. [Test scope and limits](https://github.com/Baklatech/aula-f75-software/blob/main/docs/guide.md), [release notes](https://github.com/Baklatech/aula-f75-software/releases), [license](https://github.com/Baklatech/aula-f75-software/blob/main/LICENSE)

These are independent reverse-engineered projects, not AULA specifications. Their claims of hardware verification are project-maintainer statements. Use their protocol facts as a starting point and confirm against the exact device and connection.

## Local evidence

Read-only inspection of the local sample found `D:\F75\Cfg.ini` identifying the app as AULA F75 (`Appdir=BYCOMBO4`, `Ver=0x200`; this is app configuration, not confirmed firmware version). The analyzed `OemDrv.exe` is a 32-bit x86 Windows PE with SHA-256 `7c41a8af17b8d1577ac5660b8f0ce1be61da50fd33a5238158c62e6097292783`. Ghidra shows HID feature API imports and SetupAPI enumeration. In particular, `CDev916KB::FindHIDDevice` matches VID/PID and usage page `0xFF00` / usage 1, then opens handles by capabilities; wrappers call `HidD_SetFeature` and `HidD_GetFeature` with report length plus one. This supports the feasibility of the Windows feature-report path, but imported APIs alone do not identify which command sequence a given setting uses.

The local `Dev\kb` profiles list wired `258A:010C`, receiver `3554:FA09`, and tables for the base layer, Fn layer and lighting effects. Windows enumerated the connected wired device with three vendor-defined collections on `MI_01`; PnP confirms `MI_01&Col06` has usage page `0xFF00` and usage `1`. The Ghidra discovery path also filters on VID/PID and usage, then opens candidate handles by capabilities. The exact protocol handle is not established until those report capabilities are checked. Relevant Ghidra entry points are `00487580` for discovery, `004878F0` and `00487980` for feature reports, and `00488F80` for applying settings. Live inspection stopped at device metadata. The device firmware version and configuration reads and writes remain unverified.

## Suggested build order

1. Build a small Windows Rust probe that identifies the wired collections by their capabilities and validates a configuration read. Save the original configuration before testing writes. If the replies differ from published examples, compare them with a capture of the vendor app on this board.
2. Change one lighting setting, read it back, and restore it. Repeat with a single remap. Verify persistence after reconnect where the vendor app promises onboard storage. Preserve unrelated bytes when writing a settings block.
3. Put the validated transport behind an original GPUI interface with a clickable key layout, Base and Fn views, and explicit Apply and Revert actions. Add onboard macros after verifying storage capacity, timing encoding and readback on this board.
4. Validate the 2.4 GHz receiver and Bluetooth separately. Keep firmware updates outside the first release.
