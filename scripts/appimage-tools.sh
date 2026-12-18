#!/usr/bin/env bash
# Pre-fetches the tools `cargo packager -f appimage` would download, made world-executable.
# cargo-packager saves them as 0764 and copies AppRun into the AppDir with that mode, which
# current appimagetool rejects ("needs at least mode 0755"). Same URLs as cargo-packager 0.11.
set -euo pipefail
dir="${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage"
mkdir -p "$dir"
fetch() {
  [ -s "$dir/$1" ] || curl -fsSL --retry 3 -o "$dir/$1" "$2"
  chmod 755 "$dir/$1"
}
fetch AppRun-x86_64 https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
fetch linuxdeploy-x86_64.AppImage https://github.com/tauri-apps/binary-releases/releases/download/linuxdeploy/linuxdeploy-x86_64.AppImage
fetch linuxdeploy-plugin-appimage.AppImage https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/continuous/linuxdeploy-plugin-appimage-x86_64.AppImage
