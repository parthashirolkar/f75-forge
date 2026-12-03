use std::time::Instant;

use f75_probe::lighting::{self, EFFECTS, Effect, Palette};

use super::*;

pub(super) struct Lighting {
    pub open: bool,
    original: Option<Config>,
    config: Config,
    original_palette: Option<Palette>,
    palette: Palette,
    palette_error: Option<String>,
    running: bool,
    started: Instant,
    elapsed: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        let mut config = [0; 128];
        for &effect in EFFECTS {
            lighting::set_parameters(&mut config, effect, 8, 2, 7);
        }
        lighting::select(&mut config, EFFECTS[9]);
        Self {
            open: false,
            original: None,
            config,
            original_palette: None,
            palette: [0; 512],
            palette_error: None,
            running: true,
            started: Instant::now(),
            elapsed: 0.,
        }
    }
}

impl Lighting {
    pub fn load(&mut self, config: Config, palette: Result<Palette, String>) {
        self.update_config(config);
        match palette {
            Ok(palette) => {
                self.original_palette = Some(palette);
                self.palette = palette;
                self.palette_error = None;
            }
            Err(error) => {
                self.original_palette = None;
                self.palette_error = Some(error);
            }
        }
    }

    pub fn update_config(&mut self, config: Config) {
        self.original = Some(config);
        self.config = config;
    }

    pub fn clear(&mut self) {
        self.original = None;
        self.original_palette = None;
    }

    fn dirty(&self) -> bool {
        self.original.is_some_and(|c| c != self.config)
            || self.original_palette.is_some_and(|p| p != self.palette)
    }

    fn revert(&mut self) {
        if let Some(config) = self.original {
            self.config = config;
        }
        if let Some(palette) = self.original_palette {
            self.palette = palette;
        }
    }

    fn color(&mut self, effect: Effect, color: [u8; 3]) {
        let (brightness, speed, index) = lighting::parameters(&self.config, effect);
        let index = if index < 7 { index } else { 0 };
        lighting::set_color(&mut self.palette, effect, index, color);
        lighting::set_parameters(&mut self.config, effect, brightness, speed, index);
    }

    fn time(&self) -> f32 {
        self.elapsed
            + if self.running {
                self.started.elapsed().as_secs_f32()
            } else {
                0.
            }
    }
}

const SWATCHES: &[u32] = &[
    0xff434f, 0xff7f39, 0xffcc52, 0xb2eb5e, 0x49d98c, 0x37dedb, 0x47a5ff, 0x7468ef, 0xa45bf0,
    0xf360ae, 0xffeee1, 0xffffff,
];

fn rgb_bytes(color: u32) -> [u8; 3] {
    [(color >> 16) as u8, (color >> 8) as u8, color as u8]
}

fn rainbow(hue: f32) -> [u8; 3] {
    [0., 4., 2.].map(|offset| {
        let channel = ((6. * hue + offset).rem_euclid(6.) - 3.).abs() - 1.;
        (60. + 195. * channel.clamp(0., 1.)) as u8
    })
}

fn preview_key(
    effect: Effect,
    bright: u8,
    speed: u8,
    color: Option<[u8; 3]>,
    t: f32,
    (x, y): (f32, f32),
) -> u32 {
    let t = t * (0.55 + f32::from(speed) * 0.29);
    let wave = |phase: f32| (0.5 + 0.5 * phase.sin()).powi(2);
    let center = ((x - 7.5).powi(2) + (y - 2.5).powi(2)).sqrt();
    let angle = (y - 2.5).atan2((x - 7.5) * 0.55);
    let (level, hue) = match effect.id {
        0 => (0., 0.),
        1 => (1., 0.),
        2 => (0.07 + 0.93 * wave(t * 3.), t * 0.06),
        3 => (1., x / 18. - t * 0.27),
        4 => (wave(t * 12. - x), x / 12. + t * 0.1),
        5 => (
            wave(y * 1.4 - t * 6. + (x * 7.).sin() * 4.).powi(4),
            x / 12.,
        ),
        6 => (
            0.3 + 0.7 * wave(angle * 2. - t * 5.),
            angle / std::f32::consts::TAU + t * 0.16,
        ),
        7 => (wave(center * 2.1 - t * 6.).powi(3), center / 10. - t * 0.1),
        8 => (
            wave(t * 4. + (x * 19. + y * 13.).sin() * 8.).powi(6),
            x / 19. + y / 5.,
        ),
        10 => (wave(x * 0.54 + y * 2.1 - t * 5.).powi(6), x / 16.),
        11 => (0.6 + 0.4 * wave(x - t * 5.), x / 17. + y / 21. - t * 0.23),
        12 => (
            wave(x * 0.86 + y * 3. - t * 3.).powi(12),
            t * 0.25 + x / 20.,
        ),
        13 => (
            wave(y * 1.5 - (x * 0.48 - t * 4.).sin() * 2.),
            x / 18. + t * 0.1,
        ),
        15 => (
            0.45 + 0.55 * wave(angle * 3. - t * 5.),
            angle / std::f32::consts::TAU - t * 0.13,
        ),
        16 => (0.4 + 0.6 * wave(y * 1.8 - t * 6.), y / 6. - t * 0.22),
        _ => (
            0.27 + 0.73 * wave(center * 1.8 - t * 5.),
            center / 10. - t * 0.2,
        ),
    };
    let factor = level * f32::from(bright) / 9.;
    let [r, g, b] = color.unwrap_or_else(|| rainbow(hue));
    let blend = |channel: u8, base: f32| (base + (f32::from(channel) - base) * factor) as u32;
    (blend(r, 41.) << 16) | (blend(g, 55.) << 8) | blend(b, 51.)
}

impl Studio {
    fn apply_lighting(&mut self, cx: &mut Context<Self>) {
        let Some(original) = self.lighting.original else {
            return;
        };
        let config = self.lighting.config;
        let palette = self.lighting.palette;
        let palette_change = self.lighting.original_palette.filter(|p| *p != palette);
        self.busy = true;
        self.status = "Applying lighting…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let (device, current) = connect(|_| {})?;
            if current != original {
                return Err("Lighting changed on the keyboard. Read it again before applying.".into());
            }
            if let Some(previous) = palette_change {
                if lighting::read_palette(&device)? != previous {
                    return Err("The color palette changed. Read it again before applying.".into());
                }
                save_backup("palette", &previous)?;
            }
            save_backup("lighting", &original)?;
            let result = (|| {
                if palette_change.is_some() {
                    lighting::write_palette(&device, &palette)?;
                }
                write_and_verify(&device, &config)
            })();
            if let Err(error) = result {
                let restored = palette_change.map(|p| lighting::write_palette(&device, &p)).transpose();
                let restored_config = write_and_verify(&device, &original);
                return match (restored, restored_config) {
                    (Ok(_), Ok(())) => Err(format!("Lighting apply failed ({error}). Original settings restored.").into()),
                    (palette, config) => Err(format!("Lighting apply failed ({error}). Restore results: palette {palette:?}, settings {config:?}. See backups.").into()),
                };
            }
            Ok::<_, Error>(())
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        this.config = Some(config);
                        this.draft = None;
                        this.lighting.update_config(config);
                        if palette_change.is_some() {
                            this.lighting.original_palette = Some(palette);
                        }
                        this.status = "Lighting applied and verified".into();
                    }
                    Err(error) => {
                        this.lighting.clear();
                        this.config = None;
                        this.status = error.to_string();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_lighting(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = !self.busy;
        let effect = lighting::current(&self.lighting.config);
        let display = effect.unwrap_or(EFFECTS[EFFECTS.len() - 1]);
        let (brightness, speed, index) = lighting::parameters(&self.lighting.config, display);
        let color = (display.color && index < 7)
            .then(|| lighting::color_at(&self.lighting.palette, display, index));
        let time = self.lighting.time();
        if self.lighting.running && display.speed && brightness > 0 {
            window.request_animation_frame();
        }
        let keys = ROWS.iter().enumerate().map(|(row, keys)| {
            let mut x = 0.;
            div()
                .flex()
                .gap(px(4.))
                .children(keys.iter().map(|&(label, width)| {
                    let face = preview_key(
                        display,
                        brightness,
                        speed,
                        color,
                        time,
                        (x + width / 2., row as f32),
                    );
                    x += width;
                    let [r, g, b] = rgb_bytes(face);
                    let ink =
                        if 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) > 139_000 {
                            INK
                        } else {
                            0xf4f5ed
                        };
                    div()
                        .w(px(42. * width + 4. * (width - 1.)))
                        .h(px(34.))
                        .when(!label.is_empty(), |el| {
                            el.flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(if label == "Knob" { 16. } else { 5. }))
                                .bg(rgb(if label == "Knob" { 0x405850 } else { face }))
                                .text_color(rgb(ink))
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label)
                        })
                }))
        });
        let apply = active && self.lighting.dirty();
        let editable_color = active
            && display.color
            && (self.lighting.original.is_none() || self.lighting.original_palette.is_some());
        let selected = color.unwrap_or(rgb_bytes(SWATCHES[0]));
        let status = self
            .lighting
            .palette_error
            .as_deref()
            .filter(|_| display.color);
        div()
            .flex()
            .flex_col()
            .size_full()
            .id("lighting-page")
            .overflow_y_scroll()
            .bg(rgb(PAPER))
            .text_color(rgb(INK))
            .font_family("Segoe UI")
            .px_8()
            .py_5()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(30.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Lighting"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(MUTED))
                                    .child(self.status.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("keys-tab", "Key assignments", false, active).when(
                                active,
                                |b| {
                                    b.on_click(cx.listener(|this, _, _, cx| {
                                        this.lighting.open = false;
                                        cx.notify();
                                    }))
                                },
                            ))
                            .child(
                                button("lighting-read", "Read from keyboard", false, active)
                                    .when(active, |b| {
                                        b.on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                                    }),
                            ),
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
                    .bg(rgb(0x263c37))
                    .rounded(px(13.))
                    .shadow_md()
                    .children(keys),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child("On-screen preview"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                button(
                                    "preview-toggle",
                                    if self.lighting.running {
                                        "Pause preview"
                                    } else {
                                        "Play preview"
                                    },
                                    false,
                                    true,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.lighting.elapsed = this.lighting.time();
                                        this.lighting.started = Instant::now();
                                        this.lighting.running = !this.lighting.running;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(button("lighting-revert", "Revert", false, apply).when(
                                apply,
                                |b| {
                                    b.on_click(cx.listener(|this, _, _, cx| {
                                        this.lighting.revert();
                                        cx.notify();
                                    }))
                                },
                            ))
                            .child(
                                button("lighting-apply", "Apply lighting", true, apply).when(
                                    apply,
                                    |b| {
                                        b.on_click(
                                            cx.listener(|this, _, _, cx| this.apply_lighting(cx)),
                                        )
                                    },
                                ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("Effects"))
                            .child(div().flex().flex_wrap().gap_1().children(
                                EFFECTS.iter().copied().map(|preset| {
                                    let selected = effect.is_some_and(|e| e.id == preset.id);
                                    div()
                                        .id(("effect", usize::from(preset.id)))
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(rgb(LINE))
                                        .text_sm()
                                        .bg(rgb(if selected { TEAL } else { PAPER }))
                                        .text_color(rgb(if selected { 0xffffff } else { INK }))
                                        .when(active, |el| {
                                            el.cursor_pointer()
                                                .hover(|s| s.border_color(rgb(TEAL)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    lighting::select(
                                                        &mut this.lighting.config,
                                                        preset,
                                                    );
                                                    cx.notify();
                                                }))
                                        })
                                        .child(preset.name)
                                }),
                            )),
                    )
                    .child(
                        div()
                            .w(px(326.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(self.level_controls(
                                display,
                                "Brightness",
                                brightness,
                                9,
                                active && display.id != 0,
                                cx,
                            ))
                            .when(display.speed, |el| {
                                el.child(
                                    self.level_controls(display, "Speed", speed, 4, active, cx),
                                )
                            })
                            .when_some(status, |el, message| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(MUTED))
                                        .child(message.to_owned()),
                                )
                            })
                            .when(display.color, |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div().font_weight(FontWeight::SEMIBOLD).child("Color"),
                                        )
                                        .child(
                                            button(
                                                "colorful",
                                                "Multicolor",
                                                color.is_none(),
                                                editable_color && display.id != 1,
                                            )
                                            .when(
                                                editable_color && display.id != 1,
                                                |b| {
                                                    b.on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            lighting::set_parameters(
                                                                &mut this.lighting.config,
                                                                display,
                                                                brightness,
                                                                speed,
                                                                7,
                                                            );
                                                            cx.notify();
                                                        },
                                                    ))
                                                },
                                            ),
                                        ),
                                )
                                .child(div().flex().gap_1().children(
                                    SWATCHES.iter().enumerate().map(|(i, &value)| {
                                        let swatch = rgb_bytes(value);
                                        div()
                                            .id(("swatch", i))
                                            .size(px(22.))
                                            .rounded_sm()
                                            .bg(rgb(value))
                                            .border_2()
                                            .border_color(rgb(if color == Some(swatch) {
                                                INK
                                            } else {
                                                LINE
                                            }))
                                            .when(editable_color, |el| {
                                                el.cursor_pointer()
                                                    .hover(|s| s.border_color(rgb(INK)))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.lighting.color(display, swatch);
                                                        cx.notify();
                                                    }))
                                            })
                                    }),
                                ))
                                .child(
                                    div().flex().gap_2().children(
                                        ["R", "G", "B"].into_iter().enumerate().map(
                                            |(channel, name)| {
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .text_xs()
                                                    .child(format!("{name} {}", selected[channel]))
                                                    .children([false, true].map(|up| {
                                                        div()
                                                            .id((
                                                                "rgb",
                                                                channel * 2 + usize::from(up),
                                                            ))
                                                            .px_1()
                                                            .border_1()
                                                            .border_color(rgb(LINE))
                                                            .rounded_sm()
                                                            .when(editable_color, |el| {
                                                                el.cursor_pointer().on_click(
                                                                    cx.listener(
                                                                        move |this, _, _, cx| {
                                                                            let mut color =
                                                                                selected;
                                                                            color[channel] = if up {
                                                                                color[channel]
                                                                                    .saturating_add(
                                                                                        16,
                                                                                    )
                                                                            } else {
                                                                                color[channel]
                                                                                    .saturating_sub(
                                                                                        16,
                                                                                    )
                                                                            };
                                                                            this.lighting.color(
                                                                                display, color,
                                                                            );
                                                                            cx.notify();
                                                                        },
                                                                    ),
                                                                )
                                                            })
                                                            .child(if up { "+" } else { "−" })
                                                    }))
                                            },
                                        ),
                                    ),
                                )
                            }),
                    ),
            )
    }

    fn level_controls(
        &self,
        effect: Effect,
        label: &'static str,
        current: u8,
        max: u8,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{label}  {current} / {max}")),
            )
            .child(div().flex().gap_1().children((0..=max).map(|value| {
                div()
                    .id((label, usize::from(value)))
                    .flex_1()
                    .h(px(23.))
                    .rounded_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(if current == value { TEAL } else { 0xdce6dd }))
                    .text_color(rgb(if current == value { 0xffffff } else { INK }))
                    .when(active, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.border_color(rgb(TEAL)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let (brightness, speed, index) =
                                    lighting::parameters(&this.lighting.config, effect);
                                let (brightness, speed) = if max == 9 {
                                    (value, speed)
                                } else {
                                    (brightness, value)
                                };
                                lighting::set_parameters(
                                    &mut this.lighting.config,
                                    effect,
                                    brightness,
                                    speed,
                                    index,
                                );
                                cx.notify();
                            }))
                    })
                    .child(value.to_string())
            })))
    }
}
