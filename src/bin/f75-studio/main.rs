#![windows_subsystem = "windows"]

use gpui::{prelude::*, *};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use f75_probe::{
    Config, Error, Keymap, brightness_slot, connect, macros, read_keymap, write_and_verify,
    write_keymap,
};

const INK: u32 = 0x202e2e;
const MUTED: u32 = 0x526869;
const PAPER: u32 = 0xeaf0eb;
const TEAL: u32 = 0x236157;
const LINE: u32 = 0xc5d2ca;

mod studio_lighting;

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
        ("", 0.25),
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

#[derive(Default)]
struct Studio {
    lighting: studio_lighting::Lighting,
    selected: Option<(&'static str, usize)>,
    function_layer: bool,
    keymaps: Option<[Result<Keymap, String>; 2]>,
    config: Option<Config>,
    draft: Option<u8>,
    key_edit: Option<KeyEdit>,
    busy: bool,
    status: String,
}

enum KeyEdit {
    Remap(Option<(&'static str, u8)>),
    Macro(Vec<(&'static str, u8)>),
}

fn key_usage(label: &str) -> Option<u8> {
    if let [key] = label.as_bytes() {
        return Some(match key {
            b'A'..=b'Z' => key - b'A' + 4,
            b'1'..=b'9' => key - b'1' + 30,
            b'0' => 39,
            b'-' => 45,
            b'=' => 46,
            b'[' => 47,
            b']' => 48,
            b'\\' => 49,
            b';' => 51,
            b'\'' => 52,
            b'`' => 53,
            b',' => 54,
            b'.' => 55,
            b'/' => 56,
            _ => return None,
        });
    }
    if let Some(function) = label.strip_prefix('F').and_then(|s| s.parse::<u8>().ok())
        && (1..=12).contains(&function)
    {
        return Some(57 + function);
    }
    Some(match label {
        "Enter" => 40,
        "Esc" => 41,
        "Backspace" => 42,
        "Tab" => 43,
        "Space" => 44,
        "Caps" => 57,
        "PgUp" => 75,
        "Del" => 76,
        "End" => 77,
        "PgDn" => 78,
        "→" => 79,
        "←" => 80,
        "↓" => 81,
        "↑" => 82,
        _ => return None,
    })
}

fn save_backup(kind: &str, data: &[u8]) -> Result<(), Error> {
    let folder = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable.")?;
    let folder = std::path::PathBuf::from(folder)
        .join("F75 Studio")
        .join("Backups");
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

impl Studio {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        self.status = "Reading keyboard…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async {
            let (device, config) = connect(|_| {})?;
            let maps = [
                read_keymap(&device, false).map_err(|error| error.to_string()),
                read_keymap(&device, true).map_err(|error| error.to_string()),
            ];
            let palette =
                f75_probe::lighting::read_palette(&device).map_err(|error| error.to_string());
            Ok::<_, Error>((config, maps, palette))
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                this.draft = None;
                this.key_edit = None;
                match result {
                    Ok((config, maps, palette)) => {
                        this.config = Some(config);
                        this.keymaps = Some(maps);
                        this.lighting.load(config, palette);
                        this.status = "Connected over USB".into();
                    }
                    Err(error) => {
                        this.config = None;
                        this.keymaps = None;
                        this.lighting.clear();
                        this.status = error.to_string();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let (Some(original), Some(brightness)) = (self.config, self.draft) else {
            return;
        };
        let Ok(slot) = brightness_slot(&original) else {
            return;
        };
        self.busy = true;
        self.status = "Applying brightness…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let (device, current) = connect(|_| {})?;
            if current != original {
                return Err("The keyboard settings changed. Read from keyboard and try again.".into());
            }
            save_backup("lighting", &original)?;
            let mut changed = original;
            changed[slot] = brightness;
            if let Err(error) = write_and_verify(&device, &changed) {
                write_and_verify(&device, &original).map_err(|restore| {
                    format!("Apply failed ({error}). Restoration failed ({restore}). See the local backup.")
                })?;
                return Err(format!("Apply failed ({error}). Original brightness restored.").into());
            }
            Ok::<_, Error>(changed)
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(config) => {
                        this.config = Some(config);
                        this.lighting.update_config(config);
                        this.draft = None;
                        this.status = "Brightness applied and verified".into();
                    }
                    Err(error) => {
                        this.config = None;
                        this.draft = None;
                        this.status = error.to_string();
                    }
                }
                cx.notify();
            });
        })
        .detach();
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
        let Some(edit) = self.key_edit.take() else {
            return;
        };
        self.busy = true;
        self.status = "Applying key assignment…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let (device, _) = connect(|_| {})?;
            if read_keymap(&device, layer)? != original {
                return Err("The keymap changed. Read from keyboard and try again.".into());
            }
            save_backup(if layer { "fn" } else { "base" }, &original)?;
            let mut macro_backup = None;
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
            Ok::<_, Error>(changed)
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(map) => {
                        if let Some(maps) = &mut this.keymaps {
                            maps[usize::from(layer)] = Ok(map);
                        }
                        this.status = "Key assignment applied and verified".into();
                    }
                    Err(error) => {
                        this.keymaps = None;
                        this.status = error.to_string();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn button(id: &'static str, label: &'static str, filled: bool, enabled: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_3()
        .h(px(34.))
        .rounded_md()
        .border_1()
        .border_color(rgb(if filled { TEAL } else { LINE }))
        .bg(rgb(if filled { TEAL } else { PAPER }))
        .text_color(rgb(if filled { 0xffffff } else { INK }))
        .text_sm()
        .opacity(if enabled { 1. } else { 0.42 })
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(|s| s.border_color(rgb(TEAL)).opacity(0.85))
        })
        .child(label)
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.lighting.open {
            return self.render_lighting(window, cx).into_any_element();
        }
        let active = !self.busy;
        let saved = self
            .config
            .as_ref()
            .and_then(|c| brightness_slot(c).ok().map(|slot| c[slot]));
        let level = self.draft.or(saved);
        let dirty = self.draft.is_some();
        let keys = ROWS.iter().enumerate().map(|(row, keys)| {
            div()
                .flex()
                .gap(px(4.))
                .children(keys.iter().enumerate().map(|(col, &(label, width))| {
                    let position = POSITIONS[row][col];
                    let selected = self.selected == Some((label, position));
                    div()
                        .id(("key", row * 20 + col))
                        .w(px(42. * width + 4. * (width - 1.)))
                        .h(px(39.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(if label == "Knob" { 18. } else { 5. }))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .when(!label.is_empty(), |el| {
                            let modifier = label.len() > 1;
                            el.border_1()
                                .border_color(rgb(if selected { 0x91c3b6 } else { 0xaabeb5 }))
                                .bg(rgb(if selected {
                                    0x94c7b4
                                } else if modifier {
                                    0xc2d0c9
                                } else {
                                    0xf4f5ed
                                }))
                                .text_color(rgb(INK))
                                .shadow_sm()
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(0xaed9c8)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.busy {
                                        return;
                                    }
                                    match &mut this.key_edit {
                                        Some(KeyEdit::Remap(target)) => {
                                            if let Some(usage) = key_usage(label) {
                                                *target = Some((label, usage));
                                            }
                                        }
                                        Some(KeyEdit::Macro(taps)) => {
                                            if let Some(usage) = key_usage(label)
                                                && taps.len() < 32
                                            {
                                                taps.push((label, usage));
                                            }
                                        }
                                        None => this.selected = Some((label, position)),
                                    }
                                    cx.notify();
                                }))
                                .child(label)
                        })
                }))
        });
        let layer = if self.function_layer {
            "Fn layer"
        } else {
            "Base layer"
        };
        let assignment = self
            .selected
            .and_then(|(_, position)| {
                let map = match &self.keymaps.as_ref()?[usize::from(self.function_layer)] {
                    Ok(map) => map,
                    Err(error) => return Some(error.clone()),
                };
                let slot = map.get(position * 4..position * 4 + 4)?;
                Some(match slot {
                    [0, 0, 0, 0] => "No custom assignment".to_string(),
                    [0, 0, 0, usage @ 4..=29] => format!("Sends {}", char::from(b'A' + usage - 4)),
                    [3, _, _, index] => format!("Runs onboard macro {}", u16::from(*index) + 1),
                    [kind, modifiers, high, low] => {
                        format!("Assignment {kind:02X} {modifiers:02X} {high:02X} {low:02X}")
                    }
                    _ => return None,
                })
            })
            .unwrap_or_else(|| {
                if self.selected.is_none() {
                    "Click a key to inspect its assignment."
                } else {
                    "Keymap unavailable."
                }
                .into()
            });
        let editable = active
            && self.selected.is_some_and(|(label, position)| {
                position != 0
                    && key_usage(label).is_some()
                    && !label.starts_with('F')
                    && self
                        .keymaps
                        .as_ref()
                        .is_some_and(|maps| maps[usize::from(self.function_layer)].is_ok())
            });
        let editor = match &self.key_edit {
            None => div()
                .flex()
                .gap_2()
                .child(
                    button("remap", "Remap", false, editable).when(editable, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| {
                            this.key_edit = Some(KeyEdit::Remap(None));
                            cx.notify();
                        }))
                    }),
                )
                .child(
                    button("macro", "Build macro", false, editable).when(editable, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| {
                            this.key_edit = Some(KeyEdit::Macro(Vec::new()));
                            cx.notify();
                        }))
                    }),
                )
                .child(
                    button("default-key", "Default", false, editable).when(editable, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| {
                            if let Some((label, _)) = this.selected {
                                let target = if this.function_layer {
                                    Some(("No custom assignment", 0))
                                } else {
                                    key_usage(label).map(|usage| (label, usage))
                                };
                                this.key_edit = Some(KeyEdit::Remap(target));
                                cx.notify();
                            }
                        }))
                    }),
                ),
            Some(edit) => {
                let (description, ready) = match edit {
                    KeyEdit::Remap(target) => (
                        target.map_or("Click an output key above.".into(), |(key, _)| {
                            format!("New output: {key}")
                        }),
                        target.is_some(),
                    ),
                    KeyEdit::Macro(taps) => (
                        if taps.is_empty() {
                            "Click keys above to build a sequence of taps.".into()
                        } else {
                            format!(
                                "{} · 100 ms per tap",
                                taps.iter()
                                    .map(|&(key, _)| key)
                                    .collect::<Vec<_>>()
                                    .join(" → ")
                            )
                        },
                        !taps.is_empty(),
                    ),
                };
                let ready = ready && editable;
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_sm().text_color(rgb(MUTED)).child(description))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("cancel-key", "Cancel", false, true).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.key_edit = None;
                                    cx.notify();
                                }),
                            ))
                            .when(
                                matches!(edit, KeyEdit::Macro(taps) if !taps.is_empty()),
                                |row| {
                                    row.child(button("undo-tap", "Undo tap", false, true).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            if let Some(KeyEdit::Macro(taps)) = &mut this.key_edit {
                                                taps.pop();
                                            }
                                            cx.notify();
                                        }),
                                    ))
                                },
                            )
                            .child(
                                button("apply-key", "Apply key", true, ready).when(ready, |b| {
                                    b.on_click(cx.listener(|this, _, _, cx| this.apply_key(cx)))
                                }),
                            ),
                    )
            }
        };
        div()
            .id("studio")
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(PAPER))
            .text_color(rgb(INK))
            .font_family("Segoe UI")
            .px_8()
            .py_6()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(32.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("F75 Studio"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(MUTED))
                                    .child(self.status.clone()),
                            ),
                    )
                    .child(
                        button("read", "Read from keyboard", false, active).when(active, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        button("lighting-tab", "Lighting", false, active).when(active, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| {
                                this.lighting.open = true;
                                cx.notify();
                            }))
                        }),
                    )
                    .child(
                        button("base", "Base layer", !self.function_layer, true).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.function_layer = false;
                                this.key_edit = None;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button("fn", "Fn layer", self.function_layer, true).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.function_layer = true;
                                this.key_edit = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(5.))
                    .py_4()
                    .px_3()
                    .bg(rgb(0x344c47))
                    .border_1()
                    .border_color(rgb(0x29403b))
                    .rounded(px(13.))
                    .shadow_md()
                    .children(keys),
            )
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                                    self.selected.map_or("Key assignments", |(label, _)| label),
                                ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(MUTED))
                                    .child(format!("{layer} · {assignment}")),
                            )
                            .child(editor),
                    )
                    .child(
                        div()
                            .w(px(350.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("Backlight brightness"),
                                    )
                                    .child(
                                        div().text_color(rgb(MUTED)).child(
                                            level.map_or("—".into(), |n| format!("{n} / 9")),
                                        ),
                                    ),
                            )
                            .child(div().flex().gap_1().children((0..=9u8).map(|n| {
                                let enabled = active && saved.is_some();
                                div()
                                    .id(("brightness", n as usize))
                                    .flex_1()
                                    .h(px(28.))
                                    .rounded_sm()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .border_1()
                                    .border_color(rgb(LINE))
                                    .bg(rgb(if level == Some(n) { TEAL } else { 0xdce6dd }))
                                    .text_color(rgb(if level == Some(n) { 0xffffff } else { INK }))
                                    .opacity(if enabled { 1. } else { 0.45 })
                                    .when(enabled, |b| {
                                        b.cursor_pointer()
                                            .hover(|s| s.border_color(rgb(TEAL)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.draft = (Some(n) != saved).then_some(n);
                                                cx.notify();
                                            }))
                                    })
                                    .child(n.to_string())
                            })))
                            .child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .gap_2()
                                    .child(button("revert", "Revert", false, active && dirty).when(
                                        active && dirty,
                                        |b| {
                                            b.on_click(cx.listener(|this, _, _, cx| {
                                                this.draft = None;
                                                cx.notify();
                                            }))
                                        },
                                    ))
                                    .child(button("apply", "Apply", true, active && dirty).when(
                                        active && dirty,
                                        |b| {
                                            b.on_click(cx.listener(|this, _, _, cx| this.apply(cx)))
                                        },
                                    )),
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(866.), px(650.)), cx);
        let result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(838.), px(540.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("F75 Studio".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    let mut studio = Studio::default();
                    studio.refresh(cx);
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
