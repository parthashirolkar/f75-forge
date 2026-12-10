use std::{thread, time::Duration};

use crate::{Config, Device, Error, REPORT_SIZE, dongle, read_report};

pub type Palette = [u8; 512];

#[derive(Clone, Copy)]
pub struct Effect {
    pub id: u8,
    pub name: &'static str,
    pub speed: bool,
    pub color: bool,
}

pub const EFFECTS: &[Effect] = &[
    effect(1, "Solid", false, true),
    effect(2, "Breathing", true, true),
    effect(3, "Rainbow", true, false),
    effect(4, "Flash", true, true),
    effect(5, "Raindrops", true, true),
    effect(6, "Wheel", true, true),
    effect(7, "Ripple", true, true),
    effect(8, "Twinkle", true, true),
    effect(10, "Snake", true, true),
    effect(11, "Neon stream", true, true),
    effect(12, "Reaction", true, true),
    effect(13, "Sine wave", true, true),
    effect(15, "Windmill", true, false),
    effect(16, "Waterfall", true, false),
    effect(17, "Blossom", true, false),
    effect(0, "Off", false, false),
];

const fn effect(id: u8, name: &'static str, speed: bool, color: bool) -> Effect {
    Effect {
        id,
        name,
        speed,
        color,
    }
}

pub fn current(config: &Config) -> Option<Effect> {
    (config[9] == 0).then_some(())?;
    EFFECTS
        .iter()
        .copied()
        .find(|effect| effect.id == config[10])
}

pub fn parameters(config: &Config, effect: Effect) -> (u8, u8, u8) {
    if effect.id == 0 {
        return (0, 0, 7);
    }
    let slot = slot(effect);
    (
        config[slot].min(9),
        (config[slot + 1] >> 4).min(4),
        config[slot + 1] & 15,
    )
}

pub fn select(config: &mut Config, effect: Effect) {
    config[9] = 0;
    config[10] = effect.id;
}

pub fn set_parameters(config: &mut Config, effect: Effect, brightness: u8, speed: u8, color: u8) {
    if effect.id != 0 {
        let slot = slot(effect);
        config[slot] = brightness.min(9);
        config[slot + 1] = (speed.min(4) << 4) | color.min(7);
    }
}

fn slot(effect: Effect) -> usize {
    56 + 2 * usize::from(effect.id)
}

pub fn color_at(palette: &Palette, effect: Effect, index: u8) -> [u8; 3] {
    let offset = palette_offset(effect, index);
    [palette[offset], palette[offset + 1], palette[offset + 2]]
}

pub fn set_color(palette: &mut Palette, effect: Effect, index: u8, rgb: [u8; 3]) {
    let offset = palette_offset(effect, index);
    palette[offset..offset + 3].copy_from_slice(&rgb);
}

fn palette_offset(effect: Effect, index: u8) -> usize {
    21 * usize::from(effect.id) + 3 * usize::from(index.min(6))
}

const PALETTE_HEADER: [u8; 8] = [6, 0x8a, 0, 0, 1, 0, 0, 2];
/// The receiver's LED RGB table: the same 21-byte-per-effect layout, without the signature.
const DONGLE_PALETTE: usize = 490;

pub fn read_palette(device: &Device) -> Result<Palette, Error> {
    if device.dongle {
        let mut palette = [0; 512];
        let length = dongle::read(&device.hid, 0x49, 0, &mut palette[..DONGLE_PALETTE])?;
        if length != DONGLE_PALETTE {
            return Err(format!("Invalid lighting palette reply ({length} bytes).").into());
        }
        return Ok(palette);
    }
    let (report, length) = read_report(&device.hid, PALETTE_HEADER)?;
    // Firmware may omit the four padded bytes after the signature.
    if !(516..=520).contains(&length)
        || !report.starts_with(&PALETTE_HEADER)
        || report[514..516] != [0x5a, 0xa5]
    {
        return Err(format!("Invalid lighting palette reply ({length} bytes).").into());
    }
    Ok(report[8..].try_into()?)
}

pub fn write_palette(device: &Device, palette: &Palette) -> Result<(), Error> {
    if device.dongle {
        if palette[DONGLE_PALETTE..].iter().any(|&byte| byte != 0) {
            return Err("This palette came from a wired read; read it over the receiver.".into());
        }
        dongle::write(&device.hid, 0x09, 0, &palette[..DONGLE_PALETTE])?;
    } else {
        if palette[506..508] != [0x5a, 0xa5] {
            return Err("This palette came from a receiver read; read it over the cable.".into());
        }
        let mut report = [0; REPORT_SIZE];
        report[..8].copy_from_slice(&PALETTE_HEADER);
        report[1] = 0x0a;
        report[8..].copy_from_slice(palette);
        device.hid.send_feature_report(&report)?;
    }
    thread::sleep(Duration::from_millis(150));
    if read_palette(device)? != *palette {
        return Err("The keyboard returned a different lighting palette.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_color_preserves_other_palette_entries() {
        let mut palette = [0x77; 512];
        let mut expected = palette;
        expected[21..24].copy_from_slice(&[3, 5, 7]);
        set_color(&mut palette, EFFECTS[0], 0, [3, 5, 7]);
        assert_eq!(palette, expected);
        assert_eq!(color_at(&palette, EFFECTS[0], 0), [3, 5, 7]);
    }
}
