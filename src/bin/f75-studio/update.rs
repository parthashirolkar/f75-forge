//! Self-update from GitHub releases. The release job publishes `latest.json` next to the
//! installer and AppImage, each signed with the key whose public half is below.

use std::time::Duration;

use cargo_packager_updater::{Config, Update, UpdaterBuilder};
use f75_forge::Error;

const ENDPOINT: &str =
    "https://github.com/parthashirolkar/f75-forge/releases/latest/download/latest.json";
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEE4NkNCRTBBNkY1ODA0OEIKUldTTEJGaHZDcjVzcU1Fb3VNSkF2TUxxdDJwbFA2MExkbEkrdnZjY2srblMrYUM5NHJGYWdpbGMK";

/// Only packaged release builds update: the NSIS install (it leaves `uninstall.exe` beside the
/// app) or an AppImage. A `cargo run` build would otherwise be replaced by a release.
pub fn supported() -> bool {
    if cfg!(debug_assertions) {
        return false;
    }
    if cfg!(target_os = "linux") {
        return std::env::var_os("APPIMAGE").is_some();
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("uninstall.exe").is_file()))
        .unwrap_or(false)
}

pub fn check() -> Result<Option<Update>, Error> {
    let config = Config {
        endpoints: vec![ENDPOINT.parse()?],
        pubkey: PUBKEY.into(),
        ..Default::default()
    };
    let updater = UpdaterBuilder::new(env!("CARGO_PKG_VERSION").parse()?, config)
        .timeout(Duration::from_secs(60))
        .build()?;
    Ok(updater.check()?)
}

/// Downloads the package, checks its signature and installs it. On Windows the installer
/// takes over (it relaunches the app) and this process exits. On Linux the AppImage file is
/// replaced in place and the new one is started; the caller then quits.
pub fn install(update: &Update) -> Result<(), Error> {
    update.download_and_install()?;
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        relaunch(appimage)?;
    }
    Ok(())
}

/// Starts the new AppImage without this one's runtime environment: paths into our mount
/// point stop resolving once this process exits and the old image unmounts.
fn relaunch(appimage: std::ffi::OsString) -> Result<(), Error> {
    let mut command = std::process::Command::new(appimage);
    for var in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        command.env_remove(var);
    }
    if let Some(appdir) = std::env::var("APPDIR").ok().filter(|dir| !dir.is_empty()) {
        for (key, value) in std::env::vars().filter(|(_, value)| value.contains(&appdir)) {
            let kept: Vec<&str> = value
                .split(':')
                .filter(|part| !part.starts_with(&appdir))
                .collect();
            command.env(key, kept.join(":"));
        }
    }
    command.spawn()?;
    Ok(())
}
