use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use f75_forge::lighting::{self, EFFECTS, Effect, Palette};

use super::*;

static WHEEL: LazyLock<Arc<Image>> =
    LazyLock::new(|| png(include_bytes!("../../../assets/wheel.png")));

// Draggable controls, indexing `Lighting::bounds`.
const BRIGHTNESS: usize = 0;
const SPEED: usize = 1;
const HUE_WHEEL: usize = 2;
const CHANNEL: usize = 3;

pub(super) struct Lighting {
    pub open: bool,
    pub drag: Option<usize>,
    bounds: Rc<RefCell<[Bounds<Pixels>; 6]>>,
    original: Option<Config>,
    config: Config,
    original_palette: Option<Palette>,
    palette: Palette,
    palette_error: Option<String>,
    running: bool,

    /// Effect phase, advanced each frame at the current speed so speed changes never jump.
    phase: f32,
    last_frame: Instant,
}

impl Default for Lighting {
    fn default() -> Self {
        // Offline preview: Solid shows a fixed amber, other effects cycle colors.
        let mut config = [0; 128];
        let mut palette = [0; 512];
        for &effect in EFFECTS {
            if effect.color {
                lighting::set_color(&mut palette, effect, 0, [255, 176, 48]);
            }
            lighting::set_parameters(
                &mut config,
                effect,
                8,
                2,
                if effect.id == 1 { 0 } else { 7 },
            );
        }
        lighting::select(&mut config, EFFECTS[9]);
        Self {
            open: false,
            drag: None,
            bounds: Rc::default(),
            original: None,
            config,
            original_palette: None,
            palette,
            palette_error: None,
            running: true,

            phase: 0.,
            last_frame: Instant::now(),
        }
    }
}

impl Lighting {
    /// Returns true when a pending draft was dropped because the keyboard changed under it.
    pub fn load(&mut self, config: Config, palette: Result<Palette, String>) -> bool {
        // A pending draft survives a read only while the keyboard still matches its baseline;
        // otherwise it was drafted against stale settings and is dropped whole.
        let unchanged = self.original == Some(config)
            && palette
                .as_ref()
                .map_or(true, |p| self.original_palette.is_none_or(|o| o == *p));
        let discarded = self.dirty();
        if unchanged && discarded {
            match palette {
                // Colors weren't known before, so the draft can't have touched them.
                Ok(palette) => {
                    if self.original_palette.is_none() {
                        self.original_palette = Some(palette);
                        self.palette = palette;
                    }
                    self.palette_error = None;
                }
                Err(error) => self.palette_error = Some(error),
            }
            return false;
        }
        self.update_config(config);
        match palette {
            Ok(palette) => {
                self.original_palette = Some(palette);
                self.palette = palette;
                self.palette_error = None;
            }
            // Keep the last known palette; Apply re-checks it on the device.
            Err(error) => {
                if let Some(original) = self.original_palette {
                    self.palette = original;
                }
                self.palette_error = Some(error);
            }
        }
        discarded
    }

    pub fn update_config(&mut self, config: Config) {
        self.original = Some(config);
        self.config = config;
    }

    /// Forgets the device baseline once the keyboard no longer matches it.
    pub fn clear(&mut self) {
        self.original = None;
        self.original_palette = None;
        self.palette_error = None;
    }

    /// Whether the draft changes the color shown on the keyboard.
    fn shows_new_color(&self) -> bool {
        // The palette slot a config shows as a fixed color, if any.
        let fixed = |c: &Config| {
            lighting::current(c)
                .filter(|e| e.color)
                .map(|e| (e.id, lighting::parameters(c, e).2))
                .filter(|&(_, index)| index < 7)
        };
        fixed(&self.config).is_some_and(|f| Some(f) != self.original.as_ref().and_then(fixed))
    }

    /// A color change can't be verified until the keyboard's palette has been read.
    fn needs_palette_read(&self) -> bool {
        self.original.is_some() && self.original_palette.is_none() && self.shows_new_color()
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

    pub fn tick(&mut self) {
        let now = Instant::now();
        // Cap the step so returning to the page resumes instead of skipping ahead.
        let step = (now - self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        if self.running {
            let (_, speed, _) = lighting::parameters(&self.config, self.display());
            self.phase += step * (0.45 + f32::from(speed) * 0.3);
        }
    }

    fn display(&self) -> Effect {
        lighting::current(&self.config).unwrap_or(EFFECTS[EFFECTS.len() - 1])
    }

    fn color_editable(&self, effect: Effect) -> bool {
        effect.color && (self.original.is_none() || self.original_palette.is_some())
    }

    fn fixed_color(&self, effect: Effect) -> Option<[u8; 3]> {
        let (_, _, index) = lighting::parameters(&self.config, effect);
        (effect.color && index < 7).then(|| lighting::color_at(&self.palette, effect, index))
    }
}

const SWATCHES: &[u32] = &[
    0xff2a1f, 0xff7a00, 0xffd400, 0x18e04a, 0x00e1ff, 0x1f5bff, 0x8a2bff, 0xff2bd0, 0xffffff,
];

fn rgb_bytes(color: u32) -> [u8; 3] {
    [(color >> 16) as u8, (color >> 8) as u8, color as u8]
}

/// Fully saturated hue, as an LED renders it.
fn hue(h: f32) -> [f32; 3] {
    [0., 4., 2.].map(|offset| (((6. * h + offset).rem_euclid(6.) - 3.).abs() - 1.).clamp(0., 1.))
}

fn to_hsv([r, g, b]: [u8; 3]) -> (f32, f32) {
    let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.);
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    if delta == 0. {
        return (0., 0.);
    }
    let h = if max == r {
        ((g - b) / delta).rem_euclid(6.)
    } else if max == g {
        (b - r) / delta + 2.
    } else {
        (r - g) / delta + 4.
    };
    (h / 6., delta / max)
}

fn from_hs(h: f32, s: f32) -> [u8; 3] {
    hue(h).map(|c| ((1. - s + s * c) * 255.).round() as u8)
}

fn noise(seed: f32) -> f32 {
    ((seed * 12.9898).sin() * 43_758.547).fract().abs()
}

/// Backlight for one key at effect phase `t`, returned as color with level in alpha.
fn preview_key(
    effect: Effect,
    bright: u8,
    color: Option<[u8; 3]>,
    t: f32,
    seed: f32,
    (x, y): (f32, f32),
) -> Rgba {
    let wave = |phase: f32| 0.5 + 0.5 * phase.sin();
    let (cx, cy) = (7.8, 2.5);
    let center = ((x - cx).powi(2) + ((y - cy) * 1.4).powi(2)).sqrt();
    let angle = ((y - cy) * 1.4).atan2(x - cx);
    let mut white = 0.;
    let (level, h) = match effect.id {
        0 => (0., 0.),
        1 => (1., x / 16.),
        // Breathing: smooth inhale and exhale with a short dark rest.
        2 => (((1. - (t * 1.9).cos()) / 2.).powf(1.8), t * 0.04),
        3 => (1., x / 16. - t * 0.3),
        // Flash away: a burst at the center that rushes outward and fades.
        4 => {
            let cycle = t * 0.8;
            let since = cycle.fract() - center / 18.;
            (
                if since >= 0. {
                    (1. - since * 1.6).max(0.).powi(3)
                } else {
                    0.
                },
                noise(cycle.floor()),
            )
        }
        // Raindrops: random keys catch a drop and fade.
        5 => {
            let p = t * 0.6 + noise(seed);
            let hit = noise(seed * 7. + p.floor()) < 0.3;
            (
                if hit { (-p.fract() * 4.5).exp() } else { 0. },
                noise(seed + p.floor() * 3.),
            )
        }
        6 => (
            0.25 + 0.75 * wave(angle - t * 3.).powi(3),
            angle / TAU + t * 0.1,
        ),
        // Ripple: rings spread from a new point each cycle.
        7 => {
            let p = t * 0.55;
            let (k, f) = (p.floor(), p.fract());
            let (ox, oy) = (noise(k) * 15., noise(k + 0.5) * 5.);
            let d = ((x - ox).powi(2) + ((y - oy) * 1.4).powi(2)).sqrt();
            (
                (-(d - f * 15.).powi(2) * 0.7).exp() * (1. - f).powf(0.7),
                k * 0.37 + d / 24.,
            )
        }
        // Twinkle: dim field with stars fading in and out.
        8 => {
            let p = t * 0.4 + noise(seed);
            let on = noise(seed * 3. + p.floor()) < 0.45;
            (
                0.06 + if on {
                    0.94 * (p.fract() * PI).sin().powi(3)
                } else {
                    0.
                },
                noise(seed * 5. + p.floor()),
            )
        }
        // Snake: a fading tail winds through the rows.
        10 => {
            let path = y * 17. + if y as usize % 2 == 1 { 16. - x } else { x };
            let head = (t * 16.).rem_euclid(102.);
            let d = (head - path).rem_euclid(102.);
            (
                if d < 16. {
                    (1. - d / 16.).powf(1.6)
                } else {
                    0.
                },
                head / 102.,
            )
        }
        11 => (1., x / 14. + y / 28. - t * 0.3),
        // Reaction: simulated typing, each press glows and fades.
        12 => {
            let p = t * 0.5 + noise(seed * 1.7);
            let hit = noise(seed * 11. + p.floor()) < 0.22;
            // Presses strike white, then cool into their color.
            white = if hit { (-p.fract() * 14.).exp() } else { 0. };
            (
                if hit { (-p.fract() * 7.).exp() } else { 0. },
                noise(seed * 13. + p.floor()),
            )
        }
        13 => {
            let crest = 2.5 + 2.8 * (x * 0.5 - t * 2.4).sin();
            ((-(y - crest).powi(2) * 0.9).exp(), x / 16. - t * 0.08)
        }
        15 => (
            0.3 + 0.7 * wave(angle * 3. - t * 3.).powi(2),
            angle / TAU - t * 0.12,
        ),
        16 => (1., y / 7. + x / 60. - t * 0.28),
        _ => (
            0.3 + 0.7 * wave(center * 1.3 - t * 3.).powi(2),
            center / 9. - t * 0.15,
        ),
    };
    let base = color.map_or_else(|| hue(h), |c| c.map(|c| f32::from(c) / 255.));
    // Intensity comes from the base color, so black stays dark even under the flash.
    let intensity = base[0].max(base[1]).max(base[2]);
    let [r, g, b] = base.map(|c| c + (1. - c) * white);
    Rgba {
        r,
        g,
        b,
        a: (level * f32::from(bright) / 9. * intensity).clamp(0., 1.),
    }
}

impl Studio {
    fn apply_lighting(&mut self, cx: &mut Context<Self>) {
        let Some(original) = self.lighting.original else {
            return;
        };
        let config = self.lighting.config;
        let palette = self.lighting.palette;
        let known_palette = self.lighting.original_palette;
        let palette_change = known_palette.filter(|p| *p != palette);
        if self.lighting.needs_palette_read() {
            return;
        }
        let needs_palette = palette_change.is_some() || self.lighting.shows_new_color();
        self.busy = true;
        self.failed = false;
        self.status = "Writing lighting…".into();
        cx.notify();
        // Errors carry whether the keyboard may no longer match the baseline. When it
        // still does (nothing written, or the original restored), the draft stays
        // ready to apply again.
        let reached = Arc::new(AtomicBool::new(false));
        let reached_task = reached.clone();
        let task = cx.background_executor().spawn(async move {
            let kept = |error: Error| (error, false);
            let (device, current) = connect(|_| {}).map_err(kept)?;
            reached_task.store(true, Ordering::Relaxed);
            if current != original {
                return Err(("Lighting changed on the keyboard. Read it again before applying.".into(), true));
            }
                                    // Check the palette even for setting-only edits, so a color changed elsewhere is
                        // caught. Only an edit that changes the shown color needs the read to succeed.
            let mut verified = false;
            let mut unread = None;
            if let Some(previous) = known_palette {
                match lighting::read_palette(&device) {
                    Ok(current) if current != previous => {
                        return Err(("The color palette changed. Read it again before applying.".into(), true));
                    }
                    Ok(_) => verified = true,
                                        Err(error) if needs_palette => return Err(kept(error)),
                    Err(error) => unread = Some(error.to_string()),
                }
            }
            if let Some(previous) = palette_change {
                save_backup("palette", &previous).map_err(kept)?;
            }
            save_backup("lighting", &original).map_err(kept)?;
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
                                        (Ok(_), Ok(())) => Err((format!("Lighting apply failed ({error}). Original settings restored; your changes are kept.").into(), false)),
                    (palette, config) => Err((format!("Lighting apply failed ({error}). Restore results: palette {palette:?}, settings {config:?}. See backups.").into(), true)),
                };
            }
                                    Ok::<_, (Error, bool)>((verified, unread, device.wired()))
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok((verified, unread, wired)) => {
                        this.detected = true;
                        this.set_link(wired);
                        this.lighting.update_config(config);
                        if verified {
                            // Apply just read and verified the palette.
                            this.lighting.palette_error = None;
                        } else if unread.is_some() {
                            this.lighting.palette_error = unread;
                        }
                        if palette_change.is_some() {
                            this.lighting.original_palette = Some(palette);
                        }
                        this.status = "Lighting written and verified".into();
                    }
                    Err((error, stale)) => {
                        if stale {
                            this.lighting.clear();
                        }
                        if !reached.load(Ordering::Relaxed) {
                            this.detected = false;
                        }
                        this.failed = true;
                        this.status = error.to_string();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn drag_control(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        match (self.lighting.drag, event.pressed_button) {
            (Some(control), Some(MouseButton::Left)) => {
                self.set_control(control, event.position, cx)
            }
            (Some(_), _) => self.lighting.drag = None,
            _ => {}
        }
    }

    fn set_control(&mut self, control: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let bounds = self.lighting.bounds.borrow()[control];
        if self.busy || bounds.size.width <= px(0.) {
            return;
        }
        let effect = self.lighting.display();
        let fraction = ((position.x - bounds.origin.x) / bounds.size.width).clamp(0., 1.);
        let (brightness, speed, index) = lighting::parameters(&self.lighting.config, effect);
        match control {
            BRIGHTNESS if effect.id != 0 => {
                let value = (fraction * 9.).round() as u8;
                lighting::set_parameters(&mut self.lighting.config, effect, value, speed, index);
            }
            SPEED if effect.speed => {
                let value = (fraction * 4.).round() as u8;
                lighting::set_parameters(
                    &mut self.lighting.config,
                    effect,
                    brightness,
                    value,
                    index,
                );
            }
            HUE_WHEEL if self.lighting.color_editable(effect) => {
                let center = bounds.center();
                let radius = bounds.size.width / 2.;
                let dx = (position.x - center.x) / radius;
                let dy = (position.y - center.y) / radius;
                let h = dy.atan2(dx).rem_euclid(TAU) / TAU;
                // Keep the color's brightness; the wheel only sets hue and saturation.
                let value = self
                    .lighting
                    .fixed_color(effect)
                    .unwrap_or_else(|| lighting::color_at(&self.lighting.palette, effect, 0))
                    .into_iter()
                    .max()
                    .unwrap_or(0);
                // Only pure black needs a visible starting value.
                let value = if value == 0 { 255 } else { value };
                let color = from_hs(h, dx.hypot(dy).min(1.))
                    .map(|c| (u16::from(c) * u16::from(value) / 255) as u8);
                self.lighting.color(effect, color);
            }
            CHANNEL.. if self.lighting.color_editable(effect) => {
                let mut color = self.lighting.fixed_color(effect).unwrap_or([255; 3]);
                color[control - CHANNEL] = (fraction * 255.).round() as u8;
                self.lighting.color(effect, color);
            }
            _ => return,
        }
        cx.notify();
    }

    /// Records the control's on-screen bounds and starts a drag on press.
    fn control(&self, control: usize, enabled: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let bounds = self.lighting.bounds.clone();
        div()
            .id(("control", control))
            .relative()
            .child(
                canvas(
                    move |b, _, _| bounds.borrow_mut()[control] = b,
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .when(enabled, |el| {
                el.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.lighting.drag = Some(control);
                        this.set_control(control, event.position, cx);
                    }),
                )
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn slider(
        &self,
        control: usize,
        label: &'static str,
        value: u8,
        max: u8,
        track: Option<Background>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let fraction = f32::from(value) / f32::from(max);
        let stepped = track.is_none();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .opacity(if enabled { 1. } else { 0.35 })
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(12.))
                    .child(div().text_color(rgb(MUTED)).child(label))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(if stepped {
                        format!("{value} / {max}")
                    } else {
                        value.to_string()
                    })),
            )
            .child(
                self.control(control, enabled, cx)
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(if stepped { 6. } else { 10. }))
                            .rounded_full()
                            .bg(track.unwrap_or_else(|| rgb(RAISED).into()))
                            .when(stepped, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .h_full()
                                        .w(relative(fraction))
                                        .rounded_full()
                                        .bg(rgb(AMBER)),
                                )
                                .children((1..max).map(|step| {
                                    div()
                                        .absolute()
                                        .top(px(1.5))
                                        .left(relative(f32::from(step) / f32::from(max)))
                                        .ml(px(-1.5))
                                        .size(px(3.))
                                        .rounded_full()
                                        .bg(rgb(if step <= value { AMBER_INK } else { FAINT }))
                                }))
                            })
                            .child(
                                div()
                                    .absolute()
                                    .top(px(if stepped { -5. } else { -3. }))
                                    .left(relative(fraction))
                                    .ml(px(-8.))
                                    .size(px(16.))
                                    .rounded_full()
                                    .bg(rgb(TEXT))
                                    .border_2()
                                    .border_color(rgb(BG))
                                    .shadow(vec![BoxShadow {
                                        color: hsla(0., 0., 0., 0.5),
                                        offset: point(px(0.), px(1.)),
                                        blur_radius: px(3.),
                                        spread_radius: px(0.),
                                    }]),
                            ),
                    ),
            )
    }

    pub(super) fn render_lighting(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = !self.busy;
        let effect = lighting::current(&self.lighting.config);
        let display = self.lighting.display();
        let (brightness, speed, _) = lighting::parameters(&self.lighting.config, display);
        let color = self.lighting.fixed_color(display);
        let time = self.lighting.phase;
        let animated = display.speed && brightness > 0;
        if self.lighting.running && animated {
            window.request_animation_frame();
        }
        let board = self.keyboard(
            "lit",
            false,
            |row, col, center| KeyLook {
                led: Some(preview_key(
                    display,
                    brightness,
                    color,
                    time,
                    (row * 32 + col) as f32,
                    center,
                )),
                ..KeyLook::default()
            },
            cx,
        );
        let effects = EFFECTS
            .iter()
            .copied()
            .map(|preset| {
                let on = effect.is_some_and(|e| e.id == preset.id);
                let (b, _, _) = lighting::parameters(&self.lighting.config, preset);
                let fixed = self.lighting.fixed_color(preset);
                div()
                    .id(("effect", usize::from(preset.id)))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(7.))
                    .bg(rgb(if on { RAISED } else { PANEL }))
                    .when(active, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(rgb(if on { RAISED } else { 0x252320 })))
                            .active(|s| s.bg(rgb(RAISED)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                lighting::select(&mut this.lighting.config, preset);
                                cx.notify();
                            }))
                    })
                    // A live five-key strip of the effect, sampled along the board.
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .gap(px(2.))
                            .p(px(3.))
                            .rounded(px(5.))
                            .bg(rgb(0x050506))
                            .children((0..5).map(|i| {
                                // Brightest of a few keys, so sparse effects still read.
                                let led = (0..4)
                                    .map(|k| {
                                        preview_key(
                                            preset,
                                            if b == 0 { 9 } else { b },
                                            fixed,
                                            time,
                                            f32::from((i * 4 + k) as u8) * 9.,
                                            (1.5 + i as f32 * 3.2, (i + k) as f32 % 5.),
                                        )
                                    })
                                    .max_by(|a, b| a.a.total_cmp(&b.a))
                                    .unwrap_or_default();
                                div().size(px(7.)).rounded(px(1.5)).bg(mix(
                                    rgb(0x2a2b2e),
                                    Rgba { a: 1., ..led },
                                    led.a,
                                ))
                            })),
                    )
                    .child(
                        div().flex_1().min_w_0().flex().flex_col().child(
                            div()
                                .text_size(px(13.))
                                .font_weight(if on {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(rgb(if on { AMBER } else { MUTED }))
                                .child(preset.name),
                        ),
                    )
            })
            .collect::<Vec<_>>();
        let editable_color = active && self.lighting.color_editable(display);
        let multicolor_allowed = editable_color && display.id != 1;
        let current =
            color.unwrap_or_else(|| lighting::color_at(&self.lighting.palette, display, 0));
        let (h, s) = to_hsv(current);
        let synced = self.lighting.original.is_some();
        let dirty = active && self.lighting.dirty();
        let can_apply = dirty && !(synced && !self.detected) && !self.lighting.needs_palette_read();
        let color_panel = if !display.color {
            div()
                .flex_1()
                .text_size(px(13.))
                .text_color(rgb(FAINT))
                                .child(if effect.is_none() && self.lighting.original.is_some() {
                    "The keyboard is in a mode F75 Studio can't preview. Pick an effect to replace it."
                } else if display.id == 0 {
                    "The backlight is off."
                } else {
                    "This effect cycles through its own colors."
                })
        } else {
            let swatches = SWATCHES
                .iter()
                .enumerate()
                .map(|(i, &value)| {
                    let swatch = rgb_bytes(value);
                    let on = color == Some(swatch);
                    div()
                        .id(("swatch", i))
                        .size(px(22.))
                        .rounded(px(6.))
                        .bg(rgb(value))
                        .border_2()
                        .border_color(rgb(if on { TEXT } else { PANEL }))
                        .when(editable_color, |el| {
                            el.cursor_pointer()
                                .hover(|s| s.border_color(rgb(MUTED)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.lighting.color(display, swatch);
                                    cx.notify();
                                }))
                        })
                })
                .collect::<Vec<_>>();
            let channels = ["Red", "Green", "Blue"]
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    let mut low = current;
                    let mut high = current;
                    low[i] = 0;
                    high[i] = 255;
                    let [low, high] = [low, high].map(|[r, g, b]| {
                        rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
                    });
                    self.slider(
                        CHANNEL + i,
                        name,
                        current[i],
                        255,
                        Some(linear_gradient(
                            90.,
                            linear_color_stop(low, 0.),
                            linear_color_stop(high, 1.),
                        )),
                        editable_color && color.is_some(),
                        cx,
                    )
                })
                .collect::<Vec<_>>();
            // The wheel stacks above the sliders when the panel is narrow.
            div()
                .flex_1()
                .flex()
                .flex_wrap()
                .gap(px(26.))
                .child(
                    self.control(HUE_WHEEL, editable_color, cx)
                        .flex_shrink_0()
                        .size(px(140.))
                        .opacity(if !editable_color {
                            0.4
                        } else if color.is_some() {
                            1.
                        } else {
                            0.75
                        })
                        .child(img(WHEEL.clone()).size_full())
                        .when(color.is_some(), |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .left(px(70. + 70. * s * (h * TAU).cos() - 8.))
                                    .top(px(70. + 70. * s * (h * TAU).sin() - 8.))
                                    .size(px(16.))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(rgb(0xffffff))
                                    .bg(rgb(u32::from(current[0]) << 16
                                        | u32::from(current[1]) << 8
                                        | u32::from(current[2])))
                                    .shadow(vec![BoxShadow {
                                        color: hsla(0., 0., 0., 0.6),
                                        offset: point(px(0.), px(1.)),
                                        blur_radius: px(4.),
                                        spread_radius: px(0.),
                                    }]),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(12.))
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(match color {
                                            Some([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
                                            None => "Cycling board colors".into(),
                                        }),
                                )
                                .child(
                                    div()
                                        .id("multicolor")
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_size(px(12.))
                                        .text_color(rgb(MUTED))
                                        .opacity(if multicolor_allowed { 1. } else { 0.35 })
                                        .child("Multicolor")
                                        .child(
                                            div()
                                                .w(px(32.))
                                                .h(px(18.))
                                                .p(px(2.))
                                                .rounded_full()
                                                .flex()
                                                .when(color.is_none(), |el| el.justify_end())
                                                .bg(rgb(if color.is_none() {
                                                    AMBER
                                                } else {
                                                    RAISED
                                                }))
                                                .child(div().size(px(14.)).rounded_full().bg(rgb(
                                                    if color.is_none() { AMBER_INK } else { MUTED },
                                                ))),
                                        )
                                        .when(multicolor_allowed, |el| {
                                            el.cursor_pointer().on_click(cx.listener(
                                                move |this, _, _, cx| {
                                                    if this.lighting.fixed_color(display).is_some()
                                                    {
                                                        lighting::set_parameters(
                                                            &mut this.lighting.config,
                                                            display,
                                                            brightness,
                                                            speed,
                                                            7,
                                                        );
                                                    } else {
                                                        // Back to the keyboard's own fixed slot, else the first.
                                                        let slot = this
                                                            .lighting
                                                            .original
                                                            .map(|c| {
                                                                lighting::parameters(&c, display).2
                                                            })
                                                            .filter(|&i| i < 7)
                                                            .unwrap_or(0);
                                                        lighting::set_parameters(
                                                            &mut this.lighting.config,
                                                            display,
                                                            brightness,
                                                            speed,
                                                            slot,
                                                        );
                                                    }
                                                    cx.notify();
                                                },
                                            ))
                                        }),
                                ),
                        )
                        .children(channels)
                        .child(div().flex().flex_wrap().gap(px(6.)).children(swatches)),
                )
        };
        let status = self
            .lighting
            .palette_error
            .as_deref()
            .filter(|_| display.color);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(
                div()
                    .id("effects")
                    .w(px(208.))
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p(px(12.))
                    .bg(rgb(PANEL))
                    .border_r_1()
                    .border_color(rgb(LINE))
                    .child(
                        div()
                            .px(px(10.))
                            .pt(px(6.))
                            .pb(px(8.))
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(FAINT))
                            .child("EFFECTS"),
                    )
                    .children(effects),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("lighting-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(14.))
                                    .px(px(24.))
                                    .pt(px(26.))
                                    .pb(px(24.))
                                                                        .bg(rgb(0x0f0e0d))
                                    .child(
                                        div()
                                            .id("stage-scroll")
                                            .w_full()
                                            .overflow_x_scroll()
                                            .flex()
                                            .child(board),
                                    )
                                    .child(
                                        button(
                                            "preview-toggle",
                                            if self.lighting.running { "Pause preview" } else { "Play preview" },
                                                                                        Tone::Ghost,
                                            animated,
                                        )
                                        .when(animated, |b| {
                                            b.on_click(cx.listener(|this, _, _, cx| {
                                                this.lighting.running = !this.lighting.running;
                                                cx.notify();
                                            }))
                                        }),
                                    ),
                            )
                            .child(
                                                                // The color panel drops below the sliders in narrow windows.
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_x(px(40.))
                                    .gap_y(px(28.))
                                    .px(px(28.))
                                    .py(px(22.))
                                    .border_t_1()
                                    .border_color(rgb(LINE))
                                    .child(
                                        div()
                                            .w(px(240.))
                                            .flex_shrink_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(20.))
                                            .child(self.slider(
                                                BRIGHTNESS,
                                                "Brightness",
                                                brightness,
                                                9,
                                                None,
                                                active && display.id != 0,
                                                cx,
                                            ))
                                            .child(self.slider(
                                                SPEED,
                                                "Speed",
                                                speed,
                                                4,
                                                None,
                                                active && display.speed,
                                                cx,
                                            ))
                                            .when_some(status, |el, message| {
                                                el.child(
                                                    div()
                                                        .text_size(px(12.))
                                                        .text_color(rgb(DANGER))
                                                        .child(message.to_owned()),
                                                )
                                            }),
                                    )
                                    .child(color_panel.min_w(px(240.))),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                                                        .justify_between()
                            .gap_4()
                            .px(px(28.))
                            .py(px(10.))
                            .min_h(px(60.))
                            .border_t_1()
                            .border_color(rgb(LINE))
                            .bg(rgb(PANEL))
                            .child(
                                                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .text_color(rgb(if dirty { AMBER } else { FAINT }))
                                                                                                            .child(if self.busy {
                                        "Syncing with the keyboard…"
                                    } else if synced && !self.detected {
                                        "Keyboard not detected. Read it again before applying."
                                                                        } else if dirty && self.lighting.needs_palette_read() {
                                        "The keyboard's colors couldn't be read. Read it again before applying this color."
                                    } else if dirty {
                                        "Unsaved changes. The keyboard keeps its current lighting until you apply."
                                    } else if self.failed && self.detected && !synced {
                                        "Read the keyboard again before applying."
                                                                                                            } else if synced && self.lighting.palette_error.is_some() {
                                        "Effect settings match. Colors couldn't be read from the keyboard."
                                    } else if synced {
                                        "Matches the keyboard."
                                    } else {
                                        "Preview only. Connect the keyboard to edit its lighting."
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .gap_2()
                                    .child(button("lighting-revert", "Revert", Tone::Quiet, dirty).when(
                                        dirty,
                                        |b| {
                                            b.on_click(cx.listener(|this, _, _, cx| {
                                                this.lighting.revert();
                                                cx.notify();
                                            }))
                                        },
                                    ))
                                    .child(
                                        button("lighting-apply", "Apply to keyboard", Tone::Primary, can_apply)
                                            .when(can_apply, |b| {
                                                b.on_click(cx.listener(|this, _, _, cx| {
                                                    this.apply_lighting(cx)
                                                }))
                                            }),
                                    ),
                            ),
                    ),
            )
    }
}
