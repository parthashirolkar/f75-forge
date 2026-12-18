//! Linux device access. hidraw nodes are root-only by default, so the app installs a udev rule
//! that tags the F75's nodes `uaccess`: logind then grants the user at the seat read/write
//! access, with no group membership or world-writable mode.

use std::process::Command;

use crate::Error;

pub const RULE_PATH: &str = "/etc/udev/rules.d/70-f75-forge.rules";

/// Must sort before 73-seat-late.rules, which applies the `uaccess` tag.
pub const RULE: &str = "\
# F75 Forge: let the logged-in user configure the AULA F75.
# Wired keyboard
SUBSYSTEM==\"hidraw\", ATTRS{idVendor}==\"258a\", ATTRS{idProduct}==\"010c\", TAG+=\"uaccess\"
# 2.4 GHz receiver
SUBSYSTEM==\"hidraw\", ATTRS{idVendor}==\"3554\", ATTRS{idProduct}==\"fa09\", TAG+=\"uaccess\"
";

/// Returned by `connect` when an F75 is present but its hidraw node can't be opened.
#[derive(Debug)]
pub struct AccessDenied;

impl std::fmt::Display for AccessDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Found the F75, but Linux denies access to it. Grant access, then read again.")
    }
}

impl std::error::Error for AccessDenied {}

pub fn is_access_denied(error: &Error) -> bool {
    error.downcast_ref::<AccessDenied>().is_some()
}

/// Whether opening `path` (a /dev/hidraw node) for read/write is refused by permissions.
pub(crate) fn denied(path: &str) -> bool {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied)
}

/// Writes the rule as root through polkit (a password prompt) and re-applies it to plugged-in
/// devices. Blocks until the prompt is answered.
pub fn install_rule() -> Result<(), Error> {
    let script = "printf '%s' \"$1\" > \"$2\" && udevadm control --reload-rules \
        && udevadm trigger --subsystem-match=hidraw --action=change && udevadm settle";
    let status = Command::new("pkexec")
        .args(["/bin/sh", "-c", script, "sh", RULE, RULE_PATH])
        .status()
        .map_err(|error| format!("Could not run pkexec ({error}). Install the rule by hand: see {RULE_PATH} in the README."))?;
    match status.code() {
        Some(0) => Ok(()),
        // pkexec: 126 = the user dismissed the prompt, 127 = not authorized.
        Some(126 | 127) => Err("Access was not granted.".into()),
        _ => Err(format!("Installing {RULE_PATH} failed ({status}).").into()),
    }
}
