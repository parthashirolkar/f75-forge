#![windows_subsystem = "windows"]

use gpui::{prelude::*, *};
use std::collections::HashMap;
use std::io::Write;
use std::ops::RangeInclusive;
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use f75_forge::{
    Config, Error, Keymap, connect, macros, read_keymap, write_and_verify, write_keymap,
};

mod studio_lighting;
mod update;

/// Interface font, picked at startup from what the system has.
static UI_FONT: OnceLock<SharedString> = OnceLock::new();

// Warm graphite neutrals, with the amber of the F75's own accent caps as the only accent.
const BG: u32 = 0x171513;
const RAIL: u32 = 0x100f0d;
const PANEL: u32 = 0x1f1d1a;
const RAISED: u32 = 0x2a2723;
const LINE: u32 = 0x35322d;
const TEXT: u32 = 0xece6dc;
const MUTED: u32 = 0xa39b90;
const FAINT: u32 = 0x8f887d;
const AMBER: u32 = 0xf0b43c;
const AMBER_INK: u32 = 0x231a08;
const DANGER: u32 = 0xff8a73;
const CHASSIS: u32 = 0x0e0e0f;

const UNIT: f32 = 46.;
const GAP: f32 = 4.;
const KEY_H: f32 = 44.;

fn png(bytes: &'static [u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

// Icons recolored from the AULA utility's own skin set.
static ICON_KEYS: LazyLock<[Arc<Image>; 2]> = LazyLock::new(|| {
    [
        png(include_bytes!("../../../assets/icons/keys.png")),
        png(include_bytes!("../../../assets/icons/keys_on.png")),
    ]
});
static ICON_LIGHT: LazyLock<[Arc<Image>; 2]> = LazyLock::new(|| {
    [
        png(include_bytes!("../../../assets/icons/light.png")),
        png(include_bytes!("../../../assets/icons/light_on.png")),
    ]
});
static APP_ICON: LazyLock<Arc<Image>> =
    LazyLock::new(|| png(include_bytes!("../../../assets/app/icon.png")));
static ICON_READ: LazyLock<Arc<Image>> =
    LazyLock::new(|| png(include_bytes!("../../../assets/icons/read.png")));

// Widths are in key units. Empty positions preserve the gaps around the arrow cluster.
const ROWS: &[&[(&str, f32)]] = &[
    &[
        ("Esc", 1.),
        ("", 0.65),
        ("F1", 1.),
        ("F2", 1.),
        ("F3", 1.),
        ("F4", 1.),
        ("", 0.35),
        ("F5", 1.),
        ("F6", 1.),
        ("F7", 1.),
        ("F8", 1.),
        ("", 0.35),
        ("F9", 1.),
        ("F10", 1.),
        ("F11", 1.),
        ("F12", 1.),
        ("", 0.65),
        ("Knob", 1.),
    ],
    &[
        ("`", 1.),
        ("1", 1.),
        ("2", 1.),
        ("3", 1.),
        ("4", 1.),
        ("5", 1.),
        ("6", 1.),
        ("7", 1.),
        ("8", 1.),
        ("9", 1.),
        ("0", 1.),
        ("-", 1.),
        ("=", 1.),
        ("Backspace", 2.),
        ("Del", 1.),
    ],
    &[
        ("Tab", 1.5),
        ("Q", 1.),
        ("W", 1.),
        ("E", 1.),
        ("R", 1.),
        ("T", 1.),
        ("Y", 1.),
        ("U", 1.),
        ("I", 1.),
        ("O", 1.),
        ("P", 1.),
        ("[", 1.),
        ("]", 1.),
        ("\\", 1.5),
        ("PgUp", 1.),
    ],
    &[
        ("Caps", 1.75),
        ("A", 1.),
        ("S", 1.),
        ("D", 1.),
        ("F", 1.),
        ("G", 1.),
        ("H", 1.),
        ("J", 1.),
        ("K", 1.),
        ("L", 1.),
        (";", 1.),
        ("'", 1.),
        ("Enter", 2.25),
        ("PgDn", 1.),
    ],
    &[
        ("Shift", 2.25),
        ("Z", 1.),
        ("X", 1.),
        ("C", 1.),
        ("V", 1.),
        ("B", 1.),
        ("N", 1.),
        ("M", 1.),
        (",", 1.),
        (".", 1.),
        ("/", 1.),
        ("Shift R", 1.75),
        ("↑", 1.),
        ("End", 1.),
    ],
    &[
        ("Ctrl", 1.25),
        ("Win", 1.25),
        ("Alt", 1.25),
        ("Space", 6.25),
        ("Fn", 1.25),
        ("Ctrl R", 1.25),
        ("", 0.5),
        ("←", 1.),
        ("↓", 1.),
        ("→", 1.),
    ],
];

// Matrix positions from the wired F75 layout. Blank cells are never selectable.
const POSITIONS: &[&[usize]] = &[
    &[
        0, 0, 12, 18, 24, 30, 0, 36, 42, 48, 54, 0, 60, 66, 72, 78, 0, 84,
    ],
    &[1, 7, 13, 19, 25, 31, 37, 43, 49, 55, 61, 67, 73, 79, 85],
    &[2, 8, 14, 20, 26, 32, 38, 44, 50, 56, 62, 68, 74, 80, 86],
    &[3, 9, 15, 21, 27, 33, 39, 45, 51, 57, 63, 69, 81, 87],
    &[4, 10, 16, 22, 28, 34, 40, 46, 52, 58, 64, 70, 82, 88],
    &[5, 11, 17, 35, 53, 59, 0, 77, 83, 89],
];

// Output keys the picker offers. Macro taps accept the same HID usage range (0x04..=0x52).
#[allow(clippy::single_range_in_vec_init)]
const GROUPS: &[(&str, &[RangeInclusive<u8>])] = &[
    ("Letters", &[4..=29]),
    ("Numbers", &[30..=39]),
    ("Symbols", &[45..=49, 51..=56]),
    ("Editing", &[40..=44, 57..=57]),
    ("Function", &[58..=69]),
    ("Navigation", &[73..=82]),
    ("System", &[70..=72]),
];

#[derive(Default)]
struct Studio {
    lighting: studio_lighting::Lighting,
    selected: Option<(&'static str, usize)>,
    function_layer: bool,
    keymaps: Option<[Result<Keymap, String>; 2]>,
    /// Unapplied edits by (matrix position, Fn layer), kept while browsing other keys.
    drafts: HashMap<(usize, bool), KeyEdit>,
    /// Longest macro the keyboard's macro storage can take next, once read.
    macro_room: Option<usize>,
    macro_tab: bool,
    busy: bool,
    failed: bool,
    /// Whether the last read found the keyboard; writes that fail leave it set.
    detected: bool,
    /// Whether the last successful read or apply went over the cable rather than the receiver.
    wired: bool,
    status: String,
    /// Linux: the F75 is present but its hidraw node needs the udev rule.
    needs_access: bool,
    update: UpdateState,
}

#[derive(Default)]
enum UpdateState {
    #[default]
    None,
    Available(Arc<cargo_packager_updater::Update>),
    Installing(String),
    Failed(String),
}

#[derive(Clone)]
enum KeyEdit {
    Remap(Option<(&'static str, u8)>),
    Macro(Vec<(&'static str, u8)>),
}

fn usage_name(usage: u8) -> Option<&'static str> {
    const NAMES: [&str; 79] = [
        "A",
        "B",
        "C",
        "D",
        "E",
        "F",
        "G",
        "H",
        "I",
        "J",
        "K",
        "L",
        "M",
        "N",
        "O",
        "P",
        "Q",
        "R",
        "S",
        "T",
        "U",
        "V",
        "W",
        "X",
        "Y",
        "Z",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "0",
        "Enter",
        "Esc",
        "Backspace",
        "Tab",
        "Space",
        "-",
        "=",
        "[",
        "]",
        "\\",
        "",
        ";",
        "'",
        "`",
        ",",
        ".",
        "/",
        "Caps",
        "F1",
        "F2",
        "F3",
        "F4",
        "F5",
        "F6",
        "F7",
        "F8",
        "F9",
        "F10",
        "F11",
        "F12",
        "PrtSc",
        "ScrLk",
        "Pause",
        "Ins",
        "Home",
        "PgUp",
        "Del",
        "End",
        "PgDn",
        "→",
        "←",
        "↓",
        "↑",
    ];
    NAMES
        .get(usize::from(usage.checked_sub(4)?))
        .copied()
        .filter(|name| !name.is_empty())
}

fn key_usage(label: &str) -> Option<u8> {
    (4..=0x52).find(|&usage| usage_name(usage) == Some(label))
}

fn describe(slot: &[u8]) -> String {
    match slot {
        [0, 0, 0, 0] => "Factory default".into(),
        [0, 0, 0, usage] => usage_name(*usage).map_or_else(
            || format!("HID usage {usage:#04x}"),
            |name| format!("Sends {name}"),
        ),
        [3, _, _, index] => format!("Runs onboard macro {}", u16::from(*index) + 1),
        [kind, modifiers, high, low] => {
            format!("Raw assignment {kind:02X} {modifiers:02X} {high:02X} {low:02X}")
        }
        _ => "Unknown assignment".into(),
    }
}

/// `%LOCALAPPDATA%\\F75 Studio\\Backups` on Windows, `$XDG_DATA_HOME/f75-forge/backups`
/// (usually `~/.local/share/f75-forge/backups`) on Linux.
fn backup_folder() -> Result<std::path::PathBuf, Error> {
    use std::path::PathBuf;
    if cfg!(windows) {
        let folder = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable.")?;
        return Ok(PathBuf::from(folder).join("F75 Studio").join("Backups"));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
        .ok_or("HOME is unavailable.")?;
    Ok(data.join("f75-forge").join("backups"))
}

fn save_backup(kind: &str, data: &[u8]) -> Result<(), Error> {
    let folder = backup_folder()?;
    std::fs::create_dir_all(&folder)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(folder.join(format!("{kind}-{stamp}.bin")))?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}

/// How one key should look on the rendered board.
#[derive(Default)]
struct KeyLook {
    /// Backlight color with its level in alpha. `None` draws the board unlit.
    led: Option<Rgba>,
    /// Backlight at the far end of a wide key, drawn as a gradient across it.
    led_end: Option<Rgba>,
    selected: bool,
    /// Short label for a custom assignment, such as "F12" or "M".
    badge: Option<&'static str>,
    /// The badge shows an unapplied draft rather than what the keyboard holds.
    pending: bool,
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0., 1.);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: 1.,
    }
}

fn accent_cap(label: &str) -> bool {
    matches!(label, "Esc" | "Enter" | "Space" | "↑" | "↓" | "←" | "→")
}

/// Keycap and legend colors, after the stock F75 gray and amber colorway.
fn cap_colors(label: &str) -> (u32, u32) {
    if accent_cap(label) {
        (0xd9a23e, 0x2b1f0a)
    } else if label.chars().count() == 1
        || label
            .strip_prefix('F')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        (0x6b6e72, 0xf1efe9)
    } else {
        (0x4a4c50, 0xdcd9d2)
    }
}

/// Primary legend plus the shifted legend printed above it.
fn legends(label: &str) -> (&str, Option<&str>) {
    let shifted = match label {
        "`" => "~",
        "1" => "!",
        "2" => "@",
        "3" => "#",
        "4" => "$",
        "5" => "%",
        "6" => "^",
        "7" => "&",
        "8" => "*",
        "9" => "(",
        "0" => ")",
        "-" => "_",
        "=" => "+",
        "[" => "{",
        "]" => "}",
        "\\" => "|",
        ";" => ":",
        "'" => "\"",
        "," => "<",
        "." => ">",
        "/" => "?",
        "Shift R" => return ("Shift", None),
        "Ctrl R" => return ("Ctrl", None),
        "Caps" => return ("Caps Lock", None),
        "Space" => return ("", None),
        _ => return (label, None),
    };
    (label, Some(shifted))
}

pub(crate) fn key_width(units: f32) -> f32 {
    UNIT * units + GAP * (units - 1.)
}

fn keycap(label: &'static str, look: &KeyLook) -> Div {
    let (cap, ink) = cap_colors(label);
    let (main, shifted) = legends(label);
    let led = look.led.map(|a| {
        look.led_end.map_or(a, |b| Rgba {
            a: (a.a + b.a) / 2.,
            ..mix(a, b, 0.5)
        })
    });
    let level = led.map_or(0., |led| led.a);
    let lit = led.map(|led| mix(led, rgb(0xffffff), 0.62));
    // Unlit legends sit back; lit ones take the LED color, as shine-through legends do.
    let ink = match lit {
        Some(lit) if !accent_cap(label) => mix(rgb(0xc4c6ca), lit, level),
        _ => rgb(ink),
    };
    let cap = match lit {
        Some(_) if !accent_cap(label) => mix(rgb(cap), rgb(0x1c1d1f), 0.45),
        // Accent caps are opaque amber, so the light only tints their edges.
        Some(lit) => mix(mix(rgb(cap), rgb(0x1c1d1f), 0.2), lit, level * 0.18),
        None => rgb(cap),
    };
    let big = shifted.is_none() && main.chars().count() == 1;
    div()
        .relative()
        .size_full()
        .rounded(px(5.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(mix(cap, rgb(0xffffff), 0.1), 0.),
            linear_color_stop(cap, 0.55),
        ))
        .border_1()
        .border_color(mix(cap, rgb(0x000000), 0.35))
        .px(px(6.))
        .whitespace_nowrap()
        .py(px(4.))
        .flex()
        .flex_col()
        .justify_between()
        .text_color(ink)
        .text_size(px(if big { 12. } else { 10.5 }))
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(13.))
        .child(shifted.unwrap_or(main).to_string())
        .when(shifted.is_some(), |el| el.child(main.to_string()))
        .when_some(look.badge, |el, badge| {
            el.child(
                div()
                    .absolute()
                    .right(px(3.))
                    .bottom(px(3.))
                    .px(px(3.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(rgb(AMBER))
                    .bg(rgb(if look.pending { AMBER_INK } else { AMBER }))
                    .text_color(rgb(if look.pending { AMBER } else { AMBER_INK }))
                    .text_size(px(9.))
                    .line_height(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .max_w(px(34.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(badge),
            )
        })
}

/// The F75's rotary knob.
fn knob() -> Div {
    div()
        .size(px(KEY_H))
        .rounded_full()
        .bg(linear_gradient(
            160.,
            linear_color_stop(rgb(0x4a4b4f), 0.),
            linear_color_stop(rgb(0x18191b), 1.),
        ))
        .border_2()
        .border_color(rgb(0x2c2d30))
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.6),
            offset: point(px(0.), px(2.)),
            blur_radius: px(4.),
            spread_radius: px(0.),
        }])
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(26.)).rounded_full().bg(rgb(0x232427)))
}

impl Studio {
    /// The F75 drawn as its physical self: dark case, two-tone caps, knob, optional backlight.
    fn keyboard(
        &self,
        id: &'static str,
        clickable: bool,
        look_at: impl Fn(usize, usize, (f32, f32)) -> KeyLook,
        cx: &mut Context<Self>,
    ) -> Div {
        let rows = ROWS.iter().enumerate().map(|(row, keys)| {
            let mut x = 0.;
            div()
                .flex()
                .gap(px(GAP))
                .children(keys.iter().enumerate().map(|(col, &(label, width))| {
                    let center = (x + width / 2., row as f32);
                    x += width;
                    let position = POSITIONS[row][col];
                    let slot = div()
                        .id((id, row * 32 + col))
                        .flex_shrink_0()
                        .w(px(key_width(width)))
                        .h(px(KEY_H));
                    if label.is_empty() {
                        return slot;
                    }
                    let mut look = look_at(row, col, center);
                    if width >= 1.75 {
                        let end = |dx: f32| (center.0 + dx * (width / 2. - 0.5), center.1);
                        look.led = look.led.and(look_at(row, col, end(-1.)).led);
                        look.led_end = look.led.and(look_at(row, col, end(1.)).led);
                    }
                    if label == "Knob" {
                        let selected = look.selected;
                        return slot
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                knob()
                                    .when(selected, |el| el.border_color(rgb(AMBER)))
                                    .when(clickable && !selected, |el| {
                                        el.hover(|s| s.border_color(rgb(0x6a5a3a)))
                                    }),
                            )
                            .when(clickable, |el| {
                                el.cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.busy {
                                            this.selected = Some((label, position));
                                            this.show_draft_tab();
                                            cx.notify();
                                        }
                                    }))
                            });
                    }
                    // Average both ends for the glow so wide keys bloom evenly.
                    let glow = look
                        .led
                        .map(|a| {
                            look.led_end.map_or(a, |b| Rgba {
                                a: (a.a + b.a) / 2.,
                                ..mix(a, b, 0.5)
                            })
                        })
                        .filter(|led| led.a > 0.01);
                    let lit: Background = match (look.led, look.led_end) {
                        (Some(a), Some(b)) => {
                            linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.))
                        }
                        (Some(a), None) => a.into(),
                        _ => rgb(0x050506).into(),
                    };
                    slot.rounded(px(7.))
                        .p(px(2.))
                        .bg(if look.selected {
                            rgb(AMBER).into()
                        } else {
                            lit
                        })
                        .when_some(glow.filter(|_| !look.selected), |el, led| {
                            el.shadow(vec![BoxShadow {
                                color: Rgba {
                                    a: led.a * 0.75,
                                    ..led
                                }
                                .into(),
                                offset: point(px(0.), px(0.)),
                                blur_radius: px(14.),
                                spread_radius: px(0.),
                            }])
                        })
                        .when(clickable, |el| {
                            el.cursor_pointer()
                                .when(!look.selected, |el| {
                                    el.hover(|s| s.bg(rgb(0x6a5a3a)))
                                        .active(|s| s.bg(rgb(AMBER)))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.busy {
                                        return;
                                    }
                                    this.selected = Some((label, position));
                                    this.show_draft_tab();
                                    cx.notify();
                                }))
                        })
                        .child(keycap(label, &look))
                }))
        });
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(GAP))
            // Auto margins center the board yet never push it past the left edge.
            .mx_auto()
            .p(px(16.))
            .rounded(px(18.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0x1c1c1e), 0.),
                linear_color_stop(rgb(CHASSIS), 1.),
            ))
            .border_1()
            .border_color(rgb(0x2e2e31))
            .shadow(vec![
                BoxShadow {
                    color: hsla(0., 0., 0., 0.55),
                    offset: point(px(0.), px(18.)),
                    blur_radius: px(36.),
                    spread_radius: px(0.),
                },
                BoxShadow {
                    color: hsla(0., 0., 0., 0.4),
                    offset: point(px(0.), px(2.)),
                    blur_radius: px(4.),
                    spread_radius: px(0.),
                },
            ])
            .children(rows)
    }

    /// Records the link an apply used; receiver links can't read macro memory.
    fn set_link(&mut self, wired: bool) {
        self.wired = wired;
        if !wired {
            self.macro_room = None;
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        self.failed = false;
        self.status = "Reading keyboard…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async {
            let (device, config) = connect(|_| {})?;
            let maps = [
                read_keymap(&device, false).map_err(|error| error.to_string()),
                read_keymap(&device, true).map_err(|error| error.to_string()),
            ];
            let palette =
                f75_forge::lighting::read_palette(&device).map_err(|error| error.to_string());
            let room = macros::read(&device).ok().map(|store| macro_room(&store));
            Ok::<_, Error>((config, maps, palette, room, device.wired()))
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok((config, maps, palette, room, wired)) => {
                        this.needs_access = false;
                        this.macro_room = room;
                        this.detected = true;
                        this.wired = wired;
                        this.keymaps = Some(maps);
                                                let colors = palette.is_ok();
                        this.status = if this.lighting.load(config, palette) {
                            "Lighting changed on the keyboard, so unsaved lighting edits were discarded"
                        } else if colors {
                            "Settings read from keyboard"
                        } else {
                            "Settings read; colors couldn't be read"
                        }
                        .into();
                    }
                    Err(error) => {
                        #[cfg(target_os = "linux")]
                        {
                            this.needs_access = f75_forge::access::is_access_denied(&error);
                        }
                        this.keymaps = None;
                        this.detected = false;
                        // The lighting baseline stays: applying re-checks the keyboard first.
                        this.failed = true;
                        this.status = error.to_string();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(target_os = "linux")]
    fn grant_access(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        self.status = "Waiting for permission…".into();
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async { f75_forge::access::install_rule() });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(()) => this.refresh(cx),
                    Err(error) => {
                        this.status = error.to_string();
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn check_update(&mut self, cx: &mut Context<Self>) {
        if !update::supported() {
            return;
        }
        let task = cx.background_executor().spawn(async { update::check() });
        cx.spawn(async move |view, cx| {
            // Offline or rate limited: say nothing, the next launch checks again.
            if let Ok(Some(found)) = task.await {
                let _ = view.update(cx, |this, cx| {
                    this.update = UpdateState::Available(Arc::new(found));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let UpdateState::Available(found) = &self.update else {
            return;
        };
        // Never quit in the middle of a keyboard write.
        if self.busy {
            return;
        }
        let found = found.clone();
        self.busy = true;
        self.update = UpdateState::Installing(found.version.clone());
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { update::install(&found).map(|()| found) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| match result {
                Ok(_) => cx.quit(),
                Err(error) => {
                    this.busy = false;
                    this.update = UpdateState::Failed(format!("Update failed: {error}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn render_update_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let message = match &self.update {
            UpdateState::None => return None,
            UpdateState::Available(found) => format!("F75 Forge {} is available.", found.version),
            UpdateState::Installing(version) => format!("Downloading F75 Forge {version}…"),
            UpdateState::Failed(error) => error.clone(),
        };
        let available = matches!(self.update, UpdateState::Available(_));
        let failed = matches!(self.update, UpdateState::Failed(_));
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .px(px(28.))
                .py(px(8.))
                .bg(rgb(if failed { 0x3a1f19 } else { 0x2b2210 }))
                .border_b_1()
                .border_color(rgb(if failed { 0x5a2e24 } else { 0x4a3a18 }))
                .text_size(px(13.))
                .text_color(rgb(if failed { DANGER } else { TEXT }))
                .child(div().min_w_0().child(message))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .when(available, |el| {
                            el.child(
                                button(
                                    "install-update",
                                    "Install and restart",
                                    Tone::Primary,
                                    !self.busy,
                                )
                                .when(!self.busy, |b| {
                                    b.on_click(
                                        cx.listener(|this, _, _, cx| this.install_update(cx)),
                                    )
                                }),
                            )
                        })
                        .when(available || failed, |el| {
                            el.child(
                                button("dismiss-update", "Later", Tone::Ghost, true).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.update = UpdateState::None;
                                        cx.notify();
                                    }),
                                ),
                            )
                        }),
                ),
        )
    }

    fn apply_key(&mut self, cx: &mut Context<Self>) {
        let Some((_, position)) = self.selected else {
            return;
        };
        let layer = self.function_layer;
        let Some(Ok(original)) = self.keymaps.as_ref().map(|maps| &maps[usize::from(layer)]) else {
            return;
        };
        let original = *original;
        let Some(edit) = self.draft().cloned() else {
            return;
        };
        self.busy = true;
        self.failed = false;
        self.status = "Writing key assignment…".into();
        cx.notify();
        let reached = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reached_task = reached.clone();
        let task = cx.background_executor().spawn(async move {
            let (device, _) = connect(|_| {})?;
            reached_task.store(true, std::sync::atomic::Ordering::Relaxed);
            if read_keymap(&device, layer)? != original {
                return Err("The keymap changed. Read from keyboard and try again.".into());
            }
            save_backup(if layer { "fn" } else { "base" }, &original)?;
                        let mut macro_backup = None;
            let mut room = None;
            let slot = match edit {
                KeyEdit::Remap(Some((_, key))) => [0, 0, 0, key],
                KeyEdit::Remap(None) => return Err("Choose an output key first.".into()),
                KeyEdit::Macro(taps) => {
                    let store = macros::read(&device)?;
                    let keys: Vec<_> = taps.iter().map(|&(_, key)| key).collect();
                    let (edited, index) = macros::append(&store, &keys)?;
                    save_backup("macros", &store)?;
                    if let Err(error) = macros::write(&device, &edited) {
                        macros::write(&device, &store).map_err(|restore| {
                            format!("Macro upload failed ({error}). Restore failed ({restore}). See the local backup.")
                        })?;
                        return Err(format!("Macro upload failed ({error}). Original storage restored.").into());
                    }
                                        room = Some(macro_room(&edited));
                    macro_backup = Some(store);
                    [3, 1, 1, index]
                }
            };
            let mut changed = original;
            changed[position * 4..position * 4 + 4].copy_from_slice(&slot);
            if let Err(error) = write_keymap(&device, layer, &changed) {
                write_keymap(&device, layer, &original).map_err(|restore| {
                    format!("Key assignment failed ({error}). Restore failed ({restore}). See the local backup.")
                })?;
                if let Some(store) = macro_backup {
                    macros::write(&device, &store).map_err(|restore| {
                        format!("Key assignment failed ({error}). Macro restore failed ({restore}). See the local backup.")
                    })?;
                }
                return Err(format!("Key assignment failed ({error}). Original settings restored.").into());
            }
                        Ok::<_, Error>((changed, room, device.wired()))
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok((map, room, wired)) => {
                        this.set_link(wired);
                        if room.is_some() {
                            this.macro_room = room;
                        }
                        if let Some(maps) = &mut this.keymaps {
                            maps[usize::from(layer)] = Ok(map);
                        }
                        this.drafts.remove(&(position, layer));
                        this.detected = true;
                        this.status = "Key assignment written and verified".into();
                    }
                    Err(error) => {
                        this.keymaps = None;
                        this.failed = true;
                        this.detected &= reached.load(std::sync::atomic::Ordering::Relaxed);
                        this.status = error.to_string();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn keymap(&self) -> Option<&Result<Keymap, String>> {
        self.keymaps
            .as_ref()
            .map(|maps| &maps[usize::from(self.function_layer)])
    }

    fn slot(&self, position: usize) -> Option<&[u8]> {
        match self.keymap()? {
            Ok(map) => map.get(position * 4..position * 4 + 4),
            _ => None,
        }
    }

    /// Opens the editor tab that holds the selected key's draft, so Apply matches it.
    fn show_draft_tab(&mut self) {
        if let Some(edit) = self.draft() {
            self.macro_tab = matches!(edit, KeyEdit::Macro(_));
        }
    }

    fn draft(&self) -> Option<&KeyEdit> {
        let (_, position) = self.selected?;
        self.drafts.get(&(position, self.function_layer))
    }

    /// Replaces the selected key's draft; `None` discards it.
    fn set_draft(&mut self, edit: Option<KeyEdit>) {
        let Some((_, position)) = self.selected else {
            return;
        };
        let key = (position, self.function_layer);
        match edit {
            Some(edit) => self.drafts.insert(key, edit),
            None => self.drafts.remove(&key),
        };
    }

    /// Edits the selected key's macro draft, dropping it once empty.
    fn edit_taps(&mut self, edit: impl FnOnce(&mut Vec<(&'static str, u8)>)) {
        if let Some(KeyEdit::Macro(mut taps)) = self.draft().cloned() {
            edit(&mut taps);
            self.set_draft((!taps.is_empty()).then_some(KeyEdit::Macro(taps)));
        }
    }

    fn editable(&self) -> bool {
        !self.busy
            && self.selected.is_some_and(|(label, position)| {
                position != 0
                    && key_usage(label).is_some()
                    && !(label.starts_with('F') && label.len() > 1)
                    && matches!(self.keymap(), Some(Ok(_)))
            })
    }

    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str, label: &'static str, icon: &[Arc<Image>; 2], on: bool| {
            div()
                .id(id)
                .w(px(60.))
                .py(px(9.))
                .rounded(px(10.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .bg(rgb(if on { RAISED } else { RAIL }))
                .text_color(rgb(if on { TEXT } else { FAINT }))
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(|s| s.bg(rgb(PANEL)).text_color(rgb(MUTED)))
                .child(
                    img(icon[usize::from(on)].clone())
                        .size(px(30.))
                        .opacity(if on { 1. } else { 0.5 }),
                )
                .child(label)
        };
        div()
            .w(px(76.))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .pt(px(18.))
            .bg(rgb(RAIL))
            .border_r_1()
            .border_color(rgb(LINE))
            .child(img(APP_ICON.clone()).size(px(44.)).mb(px(14.)))
            .child(
                item("nav-keys", "Keys", &ICON_KEYS, !self.lighting.open).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.lighting.open = false;
                        cx.notify();
                    },
                )),
            )
            .child(
                item("nav-light", "Lighting", &ICON_LIGHT, self.lighting.open).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.lighting.open = true;
                        cx.notify();
                    }),
                ),
            )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let connected = self.detected;
        let state = if self.busy {
            "Syncing…".to_string()
        } else if !connected && self.failed {
            self.status.clone()
        } else if !connected {
            "Not detected".to_string()
        } else if self.keymaps.is_none() {
            "Read the keyboard again before editing".to_string()
        } else {
            if self.wired {
                "Wired USB"
            } else {
                "2.4 GHz receiver"
            }
            .to_string()
        };
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px(px(28.))
            .h(px(68.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("AULA F75"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(if connected || self.busy {
                                MUTED
                            } else {
                                DANGER
                            }))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(state),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .min_w_0()
                    .when(!self.failed, |el| {
                        el.child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(FAINT))
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(self.status.clone()),
                        )
                    })
                    .when(self.needs_access, |el| {
                        el.child(
                            button("grant", "Grant access", Tone::Primary, !self.busy).when(
                                !self.busy,
                                |b| {
                                    b.on_click(cx.listener(|_this, _, _, _cx| {
                                        #[cfg(target_os = "linux")]
                                        _this.grant_access(_cx);
                                    }))
                                },
                            ),
                        )
                    })
                    .child(
                        button("read", "Read from keyboard", Tone::Quiet, !self.busy)
                            .child(img(ICON_READ.clone()).size(px(16.)))
                            .flex_row_reverse()
                            .when(!self.busy, |b| {
                                b.on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                            }),
                    ),
            )
    }

    fn render_keys_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // Base-layer slots that send the key's own usage are defaults written explicitly.
        let badge = |label: &str, position: usize| match self.slot(position)? {
            [0, 0, 0, 0] => None,
            [0, 0, 0, usage] if !self.function_layer && key_usage(label) == Some(*usage) => None,
            [0, 0, 0, usage] => Some(usage_name(*usage).unwrap_or("•")),
            [3, ..] => Some("M"),
            _ => Some("•"),
        };
        let board = self.keyboard(
            "key",
            true,
            |row, col, _| {
                let position = POSITIONS[row][col];
                let draft = self.drafts.get(&(position, self.function_layer));
                KeyLook {
                    selected: self.selected == Some((ROWS[row][col].0, position)),
                    badge: match draft {
                        Some(KeyEdit::Macro(_)) => Some("M"),
                        Some(KeyEdit::Remap(Some((_, 0)))) => Some("Def"),
                        Some(KeyEdit::Remap(Some((name, _)))) => Some(*name),
                        _ => badge(ROWS[row][col].0, position),
                    },
                    pending: draft.is_some(),
                    ..KeyLook::default()
                }
            },
            cx,
        );
        let layer_tab = |id: &'static str, label: &'static str, fn_layer: bool| {
            let on = self.function_layer == fn_layer;
            div()
                .id(id)
                .px(px(14.))
                .h(px(28.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .bg(rgb(if on { RAISED } else { PANEL }))
                .text_color(rgb(if on { TEXT } else { MUTED }))
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(TEXT)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.function_layer = fn_layer;
                    this.show_draft_tab();
                    cx.notify();
                }))
                .child(label)
        };
        // Scrolls as a whole on short displays so the inspector stays reachable.
        div()
            .id("keys-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(28.))
                    .pt(px(18.))
                    .child(
                        div()
                            .flex()
                            .p(px(3.))
                            .gap(px(2.))
                            .rounded(px(8.))
                            .bg(rgb(PANEL))
                            .border_1()
                            .border_color(rgb(LINE))
                            .child(layer_tab("layer-base", "Base layer", false))
                            .child(layer_tab("layer-fn", "Fn layer", true)),
                    ),
            )
            .child(
                div()
                    .id("board-scroll")
                    .flex_shrink_0()
                    .overflow_x_scroll()
                    .flex()
                    .px(px(28.))
                    .pt(px(18.))
                    .pb(px(26.))
                    .child(board),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(220.))
                    .flex()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(PANEL))
                    .child(self.render_inspector(cx))
                    .child(self.render_picker(cx)),
            )
    }

    fn render_inspector(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = div()
            .w(px(324.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_3()
            .p(px(22.))
            .border_r_1()
            .border_color(rgb(LINE));
        let Some((label, position)) = self.selected else {
            return shell
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("No key selected"),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(MUTED))
                        .line_height(px(19.))
                        .child("Click a key on the board to see what it sends, then pick a new output or record a macro for it."),
                );
        };
        let layer = if self.function_layer {
            "Fn layer"
        } else {
            "Base layer"
        };
        let current = match self.keymap() {
            None => "Read the keyboard to see this key's assignment.".to_string(),
            Some(Err(error)) => error.clone(),
            Some(Ok(_)) => self
                .slot(position)
                .map_or("This position has no assignment slot.".into(), describe),
        };
        let editable = self.editable();
        let pending = match self.draft() {
            Some(KeyEdit::Remap(Some((_, 0)))) => Some("Factory default".into()),
            Some(KeyEdit::Remap(Some((key, _)))) => Some(format!("Sends {key}")),
            Some(KeyEdit::Macro(taps)) if !taps.is_empty() => {
                Some(format!("Runs a new {}-tap macro", taps.len()))
            }
            _ => None,
        };
        let width = ROWS
            .iter()
            .flat_map(|row| row.iter())
            .find(|&&(l, _)| l == label)
            .map_or(1., |&(_, w)| w)
            .min(2.25);
        shell
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                                        .child(if label == "Knob" {
                        div().flex_shrink_0().child(knob())
                    } else {
                        div()
                            .flex_shrink_0()
                            .w(px(key_width(width)))
                            .h(px(KEY_H + 6.))
                            .p(px(2.))
                            .rounded(px(8.))
                            .bg(rgb(0x050506))
                            .child(keycap(label, &KeyLook::default()))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(FAINT))
                                    .child(format!("{layer} · matrix {position}")),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field("Now", current, TEXT))
                    .when_some(pending, |el, pending| {
                        el.child(field("After apply", pending, AMBER))
                    }),
            )
            .when(!editable && !self.busy && self.keymap().is_some_and(Result::is_ok), |el| {
                el.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(FAINT))
                        .line_height(px(17.))
                        .child("Esc, modifiers, Fn, the F-row and the knob are not remappable from F75 Studio yet."),
                )
            })
                        .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child({
                        let ready = editable
                                                        && match self.draft() {
                                Some(KeyEdit::Remap(target)) => !self.macro_tab && target.is_some(),
                                                                Some(KeyEdit::Macro(taps)) => {
                                    self.macro_tab
                                        && !taps.is_empty()
                                                                                && self.macro_room.is_some_and(|room| taps.len() <= room)
                                }
                                None => false,
                            };
                        button("apply-key", "Apply", Tone::Primary, ready).when(ready, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| this.apply_key(cx)))
                        })
                    })
                    .child({
                                                let on = !self.busy && self.draft().is_some();
                        button("discard-key", "Discard", Tone::Quiet, on).when(on, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| {
                                this.set_draft(None);
                                cx.notify();
                            }))
                        })
                    })
                    .child(
                        button("default-key", "Restore default", Tone::Ghost, editable).when(
                            editable,
                            |b| {
                                b.on_click(cx.listener(|this, _, _, cx| {
                                    if let Some((label, _)) = this.selected {
                                        this.macro_tab = false;
                                                                                let target = if this.function_layer {
                                            Some(("factory default", 0))
                                        } else {
                                            key_usage(label).map(|usage| (label, usage))
                                        };
                                        this.set_draft(Some(KeyEdit::Remap(target)));
                                        cx.notify();
                                    }
                                }))
                            },
                        ),
                    ),
            )
    }

    fn render_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let editable = self.editable();
        let room = self.macro_room.unwrap_or(32);
        let full = self.macro_tab
            && match self.draft() {
                Some(KeyEdit::Macro(taps)) => taps.len() >= room,
                _ => room == 0,
            };
        let chips = editable && !full;
        let chosen = match self.draft() {
            Some(KeyEdit::Remap(Some((_, usage)))) if !self.macro_tab => Some(*usage),
            _ => None,
        };
        // What the selected key sends today; an empty base-layer slot sends its own legend.
        let current = self
            .selected
            .and_then(|(label, position)| match self.slot(position)? {
                [0, 0, 0, 0] if !self.function_layer => key_usage(label),
                [0, 0, 0, usage] if *usage != 0 => Some(*usage),
                _ => None,
            });
        let tab = |id: &'static str, label: &'static str, macro_tab: bool| {
            let on = self.macro_tab == macro_tab;
            div()
                .id(id)
                .pb(px(8.))
                .border_b_2()
                .border_color(rgb(if on { AMBER } else { PANEL }))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if on { TEXT } else { FAINT }))
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(TEXT)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.macro_tab = macro_tab;
                    cx.notify();
                }))
                .child(label)
        };
        let taps: &[(&str, u8)] = match self.draft() {
            Some(KeyEdit::Macro(taps)) => taps,
            _ => &[],
        };
        let groups = GROUPS.iter().map(|&(name, ranges)| {
            div()
                .flex()
                .gap_3()
                .child(
                    div()
                        .w(px(78.))
                        .flex_shrink_0()
                        .pt(px(6.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(FAINT))
                        .child(name),
                )
                .child(
                    div().flex_1().flex().flex_wrap().gap(px(4.)).children(
                        ranges
                            .iter()
                            .flat_map(|range| range.clone())
                            .filter_map(|usage| Some((usage, usage_name(usage)?)))
                            .map(|(usage, name)| {
                                let on = chosen == Some(usage);
                                let now = !self.macro_tab && current == Some(usage);
                                div()
                                    .id(("out", usize::from(usage)))
                                    .min_w(px(30.))
                                    .h(px(26.))
                                    .px(px(7.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(5.))
                                    .text_size(px(12.))
                                    .border_1()
                                    .border_color(rgb(if on || now { AMBER } else { LINE }))
                                    .bg(rgb(if on { AMBER } else { BG }))
                                    .text_color(rgb(if on {
                                        AMBER_INK
                                    } else if now {
                                        AMBER
                                    } else {
                                        TEXT
                                    }))
                                    .opacity(if chips { 1. } else { 0.35 })
                                    .when(chips, |el| {
                                        el.cursor_pointer()
                                            .hover(|s| s.border_color(rgb(AMBER)))
                                            .active(|s| s.bg(rgb(RAISED)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !this.macro_tab {
                                                    this.set_draft(Some(KeyEdit::Remap(Some((
                                                        name, usage,
                                                    )))));
                                                } else if matches!(
                                                    this.draft(),
                                                    Some(KeyEdit::Macro(_))
                                                ) {
                                                    let room = this.macro_room.unwrap_or(32);
                                                    this.edit_taps(|taps| {
                                                        if taps.len() < room {
                                                            taps.push((name, usage));
                                                        }
                                                    });
                                                } else if this.macro_room != Some(0) {
                                                    this.set_draft(Some(KeyEdit::Macro(vec![(
                                                        name, usage,
                                                    )])));
                                                }
                                                cx.notify();
                                            }))
                                    })
                                    .child(name)
                            }),
                    ),
                )
        });
        let hint = if self.selected.is_none() {
            ""
        } else if !editable {
            "This key can't be changed here."
        } else if self.macro_tab && self.keymaps.is_some() && self.macro_room.is_none() {
            if self.wired {
                "Macro memory couldn't be read. Read the keyboard again before applying a macro."
            } else {
                "Connect the USB cable to edit macros."
            }
        } else if full && room == 0 {
            "The keyboard's macro memory is full."
        } else if full {
            "The keyboard's macro memory is full. Remove taps to make room."
        } else if self.macro_tab {
            "Click outputs to append taps. Each tap is pressed and released for 100 ms."
        } else {
            "Choose what the selected key sends."
        };
        div()
            .id("picker")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .px(px(24.))
            .pt(px(18.))
            .pb(px(22.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(16.))
                    .items_end()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .child(
                        div()
                            .flex()
                            .gap_5()
                            .child(tab("tab-remap", "Remap", false))
                            .child(tab("tab-macro", "Macro", true)),
                    )
                    .child(
                        div()
                            .pb(px(8.))
                            .text_size(px(12.))
                            .text_color(rgb(FAINT))
                            .child(hint),
                    ),
            )
            .when(self.macro_tab, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_h(px(44.))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(rgb(BG))
                        .border_1()
                        .border_color(rgb(LINE))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(FAINT))
                                .child("Sequence"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_wrap()
                                .gap(px(4.))
                                .when(taps.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(rgb(FAINT))
                                            .child("Empty sequence"),
                                    )
                                })
                                .children(taps.iter().enumerate().map(|(i, &(name, _))| {
                                    div()
                                        .id(("tap", i))
                                        .when(!self.busy, |el| {
                                            el.cursor_pointer()
                                                .hover(|s| {
                                                    s.bg(rgb(0x4a2a24)).text_color(rgb(DANGER))
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.edit_taps(|taps| {
                                                        taps.remove(i);
                                                    });
                                                    cx.notify();
                                                }))
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(px(5.))
                                        .h(px(24.))
                                        .pl(px(5.))
                                        .pr(px(8.))
                                        .rounded(px(5.))
                                        .bg(rgb(RAISED))
                                        .text_size(px(12.))
                                        .child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(rgb(FAINT))
                                                .child((i + 1).to_string()),
                                        )
                                        .child(name)
                                })),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(11.))
                                .text_color(rgb(FAINT))
                                .child(format!(
                                    "{} / {}",
                                    taps.len(),
                                    self.macro_room.unwrap_or(32)
                                )),
                        )
                        .when(!taps.is_empty() && !self.busy, |el| {
                            el.child(button("undo-tap", "Undo", Tone::Ghost, true).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.edit_taps(|taps| {
                                        taps.pop();
                                    });
                                    cx.notify();
                                }),
                            ))
                            .child(
                                button("clear-taps", "Clear", Tone::Ghost, true).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.set_draft(None);
                                        cx.notify();
                                    }),
                                ),
                            )
                        }),
                )
            })
            .children(groups)
    }
}

/// Longest macro `macros::append` accepts on this store, by its own rules.
fn macro_room(store: &macros::Store) -> usize {
    (1..=32)
        .rev()
        .find(|&taps| macros::append(store, &vec![4; taps]).is_ok())
        .unwrap_or(0)
}

fn field(label: &'static str, value: String, color: u32) -> Div {
    div()
        .flex()
        .gap_3()
        .text_size(px(13.))
        .child(
            div()
                .w(px(74.))
                .flex_shrink_0()
                .text_color(rgb(FAINT))
                .child(label),
        )
        .child(div().min_w_0().text_color(rgb(color)).child(value))
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Primary,
    Quiet,
    Ghost,
}

fn button(id: &'static str, label: &'static str, tone: Tone, enabled: bool) -> Stateful<Div> {
    let (bg, border, ink) = match tone {
        Tone::Primary => (AMBER, AMBER, AMBER_INK),
        Tone::Quiet => (RAISED, LINE, TEXT),
        Tone::Ghost => (PANEL, PANEL, MUTED),
    };
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .px(px(13.))
        .h(px(32.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(bg))
        .text_color(rgb(ink))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .opacity(if enabled { 1. } else { 0.38 })
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(move |s| match tone {
                    Tone::Primary => s.bg(rgb(0xf6c461)).border_color(rgb(0xf6c461)),
                    _ => s.border_color(rgb(0x58534b)).text_color(rgb(TEXT)),
                })
                .active(move |s| match tone {
                    Tone::Primary => s.bg(rgb(0xd99f2c)).border_color(rgb(0xd99f2c)),
                    _ => s.bg(rgb(BG)),
                })
        })
        .child(label)
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.lighting.open {
            self.lighting.tick();
        }
        let page = if self.lighting.open {
            self.render_lighting(window, cx).into_any_element()
        } else {
            self.render_keys_page(cx).into_any_element()
        };
        div()
            .size_full()
            .flex()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .font_family(UI_FONT.get().cloned().unwrap_or_else(|| "Segoe UI".into()))
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, _, cx| this.drag_control(event, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.lighting.drag = None),
            )
            .child(self.render_rail(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(self.render_header(cx))
                    .children(self.render_update_banner(cx))
                    .when(self.failed && self.detected, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_2()
                                .px(px(28.))
                                .py(px(9.))
                                .bg(rgb(0x3a1f19))
                                .border_b_1()
                                .border_color(rgb(0x5a2e24))
                                .text_size(px(13.))
                                .text_color(rgb(DANGER))
                                .child(self.status.clone()),
                        )
                    })
                    .child(page),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let _ = UI_FONT.set(ui_font(cx));
        // Fit short displays, such as 1080p at 150% or 200% scaling.
        let screen = cx
            .primary_display()
            .map_or(size(px(1260.), px(950.)), |d| d.bounds().size);
        let min = size(
            px(960.).min(screen.width - px(40.)),
            px(600.).min(screen.height - px(90.)),
        );
        let bounds = Bounds::centered(
            None,
            size(
                (screen.width - px(40.)).clamp(min.width, px(1260.)),
                (screen.height - px(90.)).clamp(min.height, px(860.)),
            ),
            cx,
        );
        let result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(min),
                titlebar: Some(TitlebarOptions {
                    title: Some("F75 Studio".into()),
                    ..Default::default()
                }),
                // Wayland matches this to the AppImage's f75-studio.desktop for the window icon.
                app_id: Some("f75-studio".into()),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    let mut studio = Studio::default();
                    studio.refresh(cx);
                    studio.check_update(cx);
                    studio
                })
            },
        );
        if result.is_ok() {
            cx.activate(true);
        } else {
            cx.quit();
        }
    });
}

fn ui_font(cx: &App) -> SharedString {
    if cfg!(windows) {
        return "Segoe UI".into();
    }
    // Linux has no single UI font: take the first common sans the system has.
    let installed = cx.text_system().all_font_names();
    [
        "Adwaita Sans",
        "Cantarell",
        "Inter",
        "Noto Sans",
        "Ubuntu",
        "DejaVu Sans",
        "Liberation Sans",
    ]
    .into_iter()
    .find(|name| installed.iter().any(|font| font == name))
    .unwrap_or(".SystemUIFont")
    .into()
}
