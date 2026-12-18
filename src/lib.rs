use std::io;
use std::thread;
use std::time::Duration;

use hidapi::{HidApi, HidDevice};

#[cfg(target_os = "linux")]
pub mod access;
mod dongle;
pub mod lighting;
pub mod macros;

/// An open F75 protocol channel: wired feature reports or the 2.4 GHz receiver.
pub struct Device {
    hid: HidDevice,
    dongle: bool,
}

impl Device {
    pub fn wired(&self) -> bool {
        !self.dongle
    }
}

pub const CONFIG_SIZE: usize = 128;
pub type Config = [u8; CONFIG_SIZE];
pub type Keymap = [u8; 504];
pub type Error = Box<dyn std::error::Error + Send + Sync>;
const REPORT_ID: u8 = 6;
const REPORT_SIZE: usize = 520;
const READ_HEADER: [u8; 8] = [REPORT_ID, 0x84, 0, 0, 1, 0, 128, 0];

fn config_payload(reply: &[u8]) -> Option<Config> {
    let payload = reply.get(8..8 + CONFIG_SIZE)?;
    if reply.starts_with(&READ_HEADER) && payload.ends_with(&[0x5a, 0xa5]) {
        return payload.try_into().ok();
    }
    None
}

pub fn read_config(device: &Device) -> Result<Config, Error> {
    if device.dongle {
        let mut config = [0; CONFIG_SIZE];
        if dongle::read(&device.hid, 0x44, 0, &mut config)? == CONFIG_SIZE
            && config.ends_with(&[0x5a, 0xa5])
        {
            return Ok(config);
        }
        return Err(
            io::Error::new(io::ErrorKind::InvalidData, "no valid configuration reply").into(),
        );
    }
    let device = &device.hid;
    let mut reply = [0; REPORT_SIZE];
    reply[0] = REPORT_ID;
    device.get_feature_report(&mut reply)?;
    let mut request = [0; REPORT_SIZE];
    request[..8].copy_from_slice(&READ_HEADER);
    for _ in 0..4 {
        device.send_feature_report(&request)?;
        thread::sleep(Duration::from_millis(30));
        reply.fill(0);
        reply[0] = REPORT_ID;
        let length = device.get_feature_report(&mut reply)?;
        if let Some(config) = reply.get(..length).and_then(config_payload) {
            return Ok(config);
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "no valid configuration reply").into())
}

pub fn read_keymap(device: &Device, fn_layer: bool) -> Result<Keymap, Error> {
    if device.dongle {
        let mut map = [0; 504];
        if dongle::read(&device.hid, 0x41, u8::from(fn_layer), &mut map)? != map.len() {
            return Err("The receiver returned a short keymap.".into());
        }
        return Ok(map);
    }
    let device = &device.hid;
    let header = [REPORT_ID, 0x83, u8::from(fn_layer), 0, 1, 0, 0xf8, 1];
    let (reply, length) = read_report(device, header)?;
    parse_keymap(reply.get(..length).unwrap_or_default(), &header)
        .ok_or_else(|| "The keyboard returned an invalid keymap reply.".into())
}

fn read_report(device: &HidDevice, header: [u8; 8]) -> Result<([u8; REPORT_SIZE], usize), Error> {
    let mut request = [0; REPORT_SIZE];
    request[..8].copy_from_slice(&header);
    device.send_feature_report(&request)?;
    thread::sleep(Duration::from_millis(30));
    let mut reply = [0; REPORT_SIZE];
    reply[0] = REPORT_ID;
    let length = device.get_feature_report(&mut reply)?;
    Ok((reply, length))
}

pub fn write_keymap(device: &Device, fn_layer: bool, map: &Keymap) -> Result<(), Error> {
    if device.dongle {
        dongle::write(&device.hid, 0x01, u8::from(fn_layer), map)?;
    } else {
        // Wired 0x03 writes the 504-byte map and a signature at the end of the report.
        let mut report = [0; REPORT_SIZE];
        report[..8].copy_from_slice(&[REPORT_ID, 3, u8::from(fn_layer), 0, 1, 0, 0xf8, 1]);
        report[8..512].copy_from_slice(map);
        report[518..].copy_from_slice(&[0x5a, 0xa5]);
        device.hid.send_feature_report(&report)?;
    }
    thread::sleep(Duration::from_millis(150));
    if &read_keymap(device, fn_layer)? != map {
        return Err("Keymap readback differs from the requested layer.".into());
    }
    Ok(())
}

fn parse_keymap(reply: &[u8], header: &[u8; 8]) -> Option<Keymap> {
    // The wired read contains 504 data bytes. The write trailer is not present.
    if reply.len() == 8 + 504 && reply.starts_with(header) {
        return reply[8..].try_into().ok();
    }
    None
}

pub fn connect(mut log: impl FnMut(&str)) -> Result<(Device, Config), Error> {
    let api = HidApi::new()?;
    let mut selected = None;
    let mut tried = Vec::new();
    #[cfg(target_os = "linux")]
    let mut denied = false;
    for info in api.device_list() {
        let ids = (info.vendor_id(), info.product_id());
        let wired = ids == (0x258a, 0x010c) && info.usage_page() >= 0xff00;
        // OemDrv's CDev3632 channel: report 0x13, 20-byte input/output, usage FF02:2.
        let dongle = ids == (0x3554, 0xfa09) && (info.usage_page(), info.usage()) == (0xff02, 2);
        // On Linux one hidraw node carries every top-level collection of an interface, so
        // several matching collections share a path. Open each path once.
        if !wired && !dongle || tried.contains(&info.path()) {
            continue;
        }
        tried.push(info.path());
        let path = info.path().to_string_lossy();
        #[cfg(target_os = "linux")]
        if access::denied(&path) {
            log(&format!("Skipped {path} (permission denied)"));
            denied = true;
            continue;
        }
        let result = info.open_device(&api).map_err(Error::from).and_then(|hid| {
            let device = Device { hid, dongle };
            if dongle {
                // Other AULA boards share this receiver; OemDrv matches KB.ini's Psd=3,0,0,0,0,cd.
                let mut psd = [0; 14];
                let length = dongle::read(&device.hid, 0x05, 0, &mut psd)?;
                if !psd[..length].starts_with(&[3, 0, 0, 0, 0, 0xcd]) {
                    return Err("the receiver is paired with a different keyboard".into());
                }
            }
            let config = read_config(&device)?;
            Ok((device, config))
        });
        match result {
            Ok(candidate) => {
                log(&format!("Validated configuration on {path}"));
                if selected.replace(candidate).is_some() {
                    return Err("Connect only one F75 and retry.".into());
                }
            }
            Err(error) => log(&format!("Skipped {path} ({error})")),
        }
    }
    #[cfg(target_os = "linux")]
    if selected.is_none() && denied {
        return Err(access::AccessDenied.into());
    }
    selected.ok_or_else(|| {
        if cfg!(windows) {
            "No F75 responded. Check the cable or wake the keyboard on its receiver, and close the AULA utility."
        } else {
            "No F75 responded. Check the cable or wake the keyboard on its receiver."
        }
        .into()
    })
}

pub fn brightness_slot(config: &Config) -> Result<usize, &'static str> {
    // Firmware effect ID and per-effect slots, as mapped by Lumen75 and OpenAula.
    let effect = usize::from(config[10]);
    if config[9] != 0 || !(1..=18).contains(&effect) {
        return Err("Brightness editing requires a supported built-in effect.");
    }
    let offset = 56 + 2 * effect;
    if config[offset] > 9 {
        return Err("Unexpected brightness value.");
    }
    Ok(offset)
}

pub fn write_and_verify(device: &Device, config: &Config) -> Result<(), Error> {
    if !config.ends_with(&[0x5a, 0xa5]) {
        return Err("Refusing to write a configuration block without its signature.".into());
    }
    if device.dongle {
        dongle::write(&device.hid, 0x04, 0, config)?;
    } else {
        let mut request = [0; REPORT_SIZE];
        request[..8].copy_from_slice(&READ_HEADER);
        request[1] = 0x04;
        request[8..8 + CONFIG_SIZE].copy_from_slice(config);
        device.hid.send_feature_report(&request)?;
    }
    thread::sleep(Duration::from_millis(450));
    if &read_config(device)? != config {
        return Err("Configuration readback differs from the requested block.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keymap_read_checks_layer_and_size() {
        let header = [6, 0x83, 1, 0, 1, 0, 0xf8, 1];
        let mut reply = [0; 512];
        reply[..8].copy_from_slice(&header);
        assert_eq!(parse_keymap(&reply, &header), Some([0; 504]));
        assert_eq!(parse_keymap(&reply[..511], &header), None);
        reply[2] = 0;
        assert_eq!(parse_keymap(&reply, &header), None);
    }

    #[test]
    fn accepts_complete_config_and_rejects_invalid_replies() {
        let mut reply = [0; REPORT_SIZE];
        reply[..8].copy_from_slice(&[0x06, 0x84, 0, 0, 1, 0, 0x80, 0]);
        reply[134..136].copy_from_slice(&[0x5a, 0xa5]);
        assert_eq!(
            config_payload(&reply).as_ref().map(|p| p.as_slice()),
            Some(&reply[8..136])
        );
        assert_eq!(config_payload(&reply[..135]), None);
        reply[1] = 0x83;
        assert_eq!(config_payload(&reply), None);
        reply[1] = 0x84;
        reply[135] = 0;
        assert_eq!(config_payload(&reply), None);
    }
}
