//! The Glass page: style, live capture, presets, optics, tint, text colour and effects, with the
//! sliders and swatches only this page uses. Rows the current choices cannot draw are dimmed and
//! say why.

use windows::Win32::Foundation::COLORREF;
use windows::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};

use super::*;
use crate::glass::{self, Contrast, Knob, LiveMode, Preset, Style, GRADIENTS, SWATCHES, TEXT_SWATCHES};

/// A row with a slider at its right.
const ROW_SLIDER: f32 = 58.0;
const ROW_SWATCHES: f32 = 56.0;
const TRACK_W: f32 = 190.0;
const VALUE_W: f32 = 62.0;
/// The slider's click area reaches this far past each end of its track.
const REACH: f32 = 8.0;
/// Segment springs for this page are keyed from here, clear of field-address keys.
const CHOICE_SPRINGS: usize = 100;

/// The segmented choices of this page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Choice {
    Style,
    Live,
    Fps,
    Preset,
    Gradient,
    Tint,
    Tint2,
    Contrast,
    TextMode,
}

/// A row of colour swatches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    Tint,
    Tint2,
    Text,
}

impl Paint {
    fn swatches(self) -> &'static [u32; 8] {
        match self {
            Paint::Text => &TEXT_SWATCHES,
            _ => &SWATCHES,
        }
    }

    /// The stored value this row edits.
    fn value(self, s: &glass::Settings) -> Option<String> {
        match self {
            Paint::Tint => s.overrides.tint_color.clone(),
            Paint::Tint2 => s.overrides.tint_color2.clone(),
            Paint::Text => (!s.text_color.is_empty()).then(|| s.text_color.clone()),
        }
    }

    pub fn set(self, s: &mut glass::Settings, value: String) {
        match self {
            Paint::Tint => s.set_tint(false, Some(value)),
            Paint::Tint2 => s.set_tint(true, Some(value)),
            Paint::Text => s.text_color = value,
        }
    }

    pub fn pick(self, s: &mut glass::Settings, i: usize) {
        self.set(s, glass::hex(self.swatches()[i.min(7)]));
    }
}

const PRESETS: [Preset; 5] = [Preset::Clear, Preset::Frost, Preset::Prism, Preset::Smoked, Preset::Custom];
const TINTS: [Option<&str>; 4] = [None, Some("dark"), Some("light"), Some("accent")];

impl Choice {
    fn labels(self) -> Vec<&'static str> {
        match self {
            Choice::Style => Style::LABELS.to_vec(),
            Choice::Live => LiveMode::LABELS.to_vec(),
            Choice::Fps => vec!["15 fps", "30 fps", "60 fps"],
            Choice::Preset => PRESETS.iter().map(|p| Preset::LABELS[p.index()]).collect(),
            Choice::Gradient => GRADIENTS.iter().map(|g| g.0).collect(),
            Choice::Tint => vec!["Auto", "Dark", "Light", "Accent"],
            Choice::Tint2 => vec!["Off", "Dark", "Light", "Accent"],
            Choice::Contrast => Contrast::LABELS.to_vec(),
            Choice::TextMode => vec!["Auto", "Accent"],
        }
    }

    /// The segment that is on; None when the setting is something no segment stands for.
    fn selected(self, s: &glass::Settings) -> Option<usize> {
        let tint = |v: &Option<String>| TINTS.iter().position(|t| *t == v.as_deref());
        match self {
            Choice::Style => Some(s.style.index()),
            Choice::Live => Some(s.live.index()),
            Choice::Fps => glass::CAPTURE_FPS.iter().position(|f| *f == s.capture_fps),
            Choice::Preset => PRESETS.iter().position(|p| *p == s.preset),
            Choice::Gradient => s.gradient_index(),
            Choice::Tint => tint(&s.overrides.tint_color),
            Choice::Tint2 => tint(&s.overrides.tint_color2),
            Choice::Contrast => Some(s.contrast.index()),
            Choice::TextMode => match s.text_color.as_str() {
                "" => Some(0),
                "accent" => Some(1),
                _ => None,
            },
        }
    }

    pub fn apply(self, s: &mut glass::Settings, i: usize) {
        let tint = || TINTS.get(i).copied().flatten().map(str::to_string);
        match self {
            Choice::Style => s.style = Style::at(i),
            Choice::Live => s.live = LiveMode::at(i),
            Choice::Fps => s.capture_fps = glass::CAPTURE_FPS[i.min(2)],
            Choice::Preset => s.apply_preset(PRESETS[i.min(PRESETS.len() - 1)]),
            Choice::Gradient => s.apply_gradient(i),
            Choice::Tint => s.set_tint(false, tint()),
            Choice::Tint2 => s.set_tint(true, tint()),
            Choice::Contrast => {
                s.contrast = Contrast::at(i);
                // Picking a contrast clears a text colour that would override it.
                s.text_color.clear();
            }
            Choice::TextMode => s.text_color = if i == 1 { "accent".into() } else { String::new() },
        }
    }
}

/// The slider value under the pointer at `x`, for a click area `r`.
pub(super) fn knob_at(k: Knob, r: R, x: f32) -> f32 {
    let (lo, hi, _) = k.range();
    let t = ((x - r.x - REACH) / (r.w - 2.0 * REACH).max(1.0)).clamp(0.0, 1.0);
    lo + (hi - lo) * t
}

/// Opens Windows' colour dialog. It runs its own message loop, so the app must not be borrowed.
pub fn pick_color(paint: Paint) {
    use std::cell::RefCell;
    thread_local! {
        static CUSTOM: RefCell<[COLORREF; 16]> = const { RefCell::new([COLORREF(0x00FF_FFFF); 16]) };
    }
    let Some((owner, start)) = crate::app::with(|app| {
        let current = paint.value(&app.cfg.liquid).and_then(|v| glass::parse_hex(&v));
        let fallback = C::hex(match paint {
            Paint::Tint => 0x3ba7ff,
            Paint::Tint2 => 0x8b5cf6,
            Paint::Text => 0xffffff,
        });
        app.settings.as_ref().map(|s| (s.hwnd, current.unwrap_or(fallback)))
    })
    .flatten() else {
        return;
    };
    let channel = |v: f32| (v * 255.0).round() as u32;
    let mut custom = CUSTOM.with(|c| *c.borrow());
    let mut choose = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        // COLORREF is 0x00BBGGRR.
        rgbResult: COLORREF(channel(start.0) | channel(start.1) << 8 | channel(start.2) << 16),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    if !unsafe { ChooseColorW(&mut choose) }.as_bool() {
        return;
    }
    CUSTOM.with(|c| *c.borrow_mut() = custom);
    let bgr = choose.rgbResult.0;
    let rgb = (bgr & 0xff) << 16 | (bgr & 0xff00) | (bgr >> 16) & 0xff;
    crate::app::with(|app| {
        let mut cfg = app.cfg.clone();
        paint.set(&mut cfg.liquid, glass::hex(rgb));
        app.set_config(cfg);
        crate::settings::refresh(app);
    });
}

/// What the notch's own state means for this page.
pub(super) struct Status {
    pub transparency: bool,
    pub animations: bool,
    pub no_hardware: bool,
    pub pill_is_capsule: bool,
}

impl Status {
    pub fn of(app: &App) -> Status {
        let look = app.cfg.lyric_look();
        Status {
            transparency: app.notch.glass.transparency,
            animations: app.notch.glass.animations,
            no_hardware: app.notch.glass.no_hardware,
            pill_is_capsule: app.cfg.lyrics_pill && look.below_notch() && look.has_pill() && look.backdrop != crate::lyric_style::Backdrop::Tint,
        }
    }
}

impl Ui<'_, '_> {
    pub(super) fn glass_sections(&mut self, c: &mut Config, status: Status) {
        let s = &c.liquid;
        if !status.transparency {
            self.banner("Windows transparency effects are off, so glass renders as a solid surface.", None);
        }
        if !status.animations {
            self.banner("Windows animation effects are off, so motion effects are paused.", None);
        }
        if !s.is_glass() {
            self.banner("Solid style active. Switch to Liquid Glass to customize optics.", Some(("Switch to Liquid Glass", Act::Choice(Choice::Style, 0))));
        }
        // Why a control that only glass can draw is off, if it is.
        let no_glass = if !s.is_glass() { Some("Requires the Liquid Glass style") } else { None };
        let no_surface = no_glass.or((!status.transparency).then_some("Windows transparency effects are off"));

        let is_glass = s.style == Style::LiquidGlass;
        self.section("Surface & glass");
        if is_glass {
            let r = self.card(&[ROW_SEG, ROW_SEG, ROW_SEG]);
            self.choice(c, r[0], "Surface style", "Liquid Glass bends what is behind the notch; the others are solid", Choice::Style, None);
            let no_live = no_surface.or(status.no_hardware.then_some("No graphics device: live capture is unavailable"));
            self.choice(c, r[1], "Live capture", "Off uses the wallpaper. Auto goes live while the notch is open", Choice::Live, no_live);
            let no_rate = no_live.or((s.live == LiveMode::Off).then_some("Turn on Live capture first"));
            self.choice(c, r[2], "Capture rate", "On battery, capture is limited to 30 fps", Choice::Fps, no_rate);
            self.note("Live capture uses the graphics card and stays on this PC. While it runs, the notch is left out of screenshots and recordings.", 36.0);

            self.section("Optical presets");
            let r = self.card(&[ROW_SEG, ROW_SUB]);
            self.choice(c, r[0], "Optical presets", "Quick starting points; changing a slider switches to Custom", Choice::Preset, no_glass);
            let spare = s.is_default_glass();
            self.dimmed(no_glass.is_some() || spare, |ui| {
                let sub = no_glass.unwrap_or(if spare { "Already using the default glass settings" } else { "Put the sliders back to the style's own values" });
                ui.button(r[1], "Reset glass", Some(sub), "Reset to style", Act::GlassReset, false);
            });

            self.section("Tint and gradient");
            let r = self.card(&[ROW_SEG, ROW_SEG, ROW_SWATCHES, ROW_SEG, ROW_SWATCHES, ROW_SLIDER, ROW_SLIDER, ROW_SLIDER]);
            self.choice(c, r[0], "Gradient presets", "Quick two-tone glass tints", Choice::Gradient, no_glass);
            self.choice(c, r[1], "Primary tint", "Auto follows the style", Choice::Tint, no_glass);
            self.swatches(c, r[2], "Primary tint colour", Paint::Tint, no_glass);
            self.choice(c, r[3], "Gradient colour 2", "Blends across the notch with the primary tint", Choice::Tint2, no_glass);
            self.swatches(c, r[4], "Second tint colour", Paint::Tint2, no_glass);
            let no_angle = no_glass.or(s.overrides.tint_color2.is_none().then_some("Pick a Gradient colour 2 first"));
            self.slider(c, r[5], Knob::GradientAngle, no_angle);
            self.slider(c, r[6], Knob::TintOpacity, no_glass);
            self.slider(c, r[7], Knob::Saturation, no_glass);
            self.note("The tint is raised a little while the notch is open, and over bright or dark backdrops, so text stays readable.", 22.0);

            self.section("Fine-tuning");
            let fine_open = self.s.glass_fine_tuning;
            let r = self.card(&[ROW_SUB]);
            self.button(
                r[0],
                "Show fine-tuning",
                Some("Refraction, frost, bezel, reflection, depth and grain sliders"),
                if fine_open { "Hide" } else { "Show" },
                Act::ToggleGlassFine,
                false,
            );
            if fine_open {
                self.section("Refraction and optics");
                let knobs = [Knob::Frost, Knob::Ior, Knob::Dispersion, Knob::Thickness, Knob::Bezel, Knob::Rim, Knob::LightAngle, Knob::Reflection, Knob::HoverLift];
                let r = self.card(&[ROW_SLIDER; 9]);
                for (row, k) in r.into_iter().zip(knobs) {
                    let off = no_glass.or((k == Knob::HoverLift && !status.animations).then_some("Windows animation effects are off"));
                    self.slider(c, row, k, off);
                }

                self.section("Surface and depth");
                let r = self.card(&[ROW_SLIDER; 3]);
                let no_shadow = (!c.shadow).then_some("Turn on Shadow under Appearance");
                self.slider(c, r[0], Knob::Shadow, no_shadow);
                let no_merge = no_glass.or((!status.pill_is_capsule).then_some("Needs a lyric pill below the notch, not album tinted"));
                self.slider(c, r[1], Knob::SmoothK, no_merge);
                self.slider(c, r[2], Knob::Grain, no_glass);
            }
        } else {
            let r = self.card(&[ROW_SEG]);
            self.choice(c, r[0], "Surface style", "Liquid Glass bends what is behind the notch; the others are solid", Choice::Style, None);
        }

        self.section("Text on the notch");
        let r = self.card(&[ROW_SEG, ROW_SEG, ROW_SWATCHES]);
        let no_contrast = (!s.text_color.is_empty()).then_some("A text colour is set; choose Auto below to use contrast");
        self.contrast_row(c, r[0], no_contrast);
        self.choice(c, r[1], "Text colour mode", "Accent colours the notch's text and icons", Choice::TextMode, None);
        self.swatches(c, r[2], "Custom text colour", Paint::Text, None);

        self.section("Effects");
        let r = self.card(&[ROW_SUB; 8]);
        self.effect(c, r[0], "Spotlight", "A soft accent glow that follows the pointer", None, |c| &mut c.liquid.spotlight);
        let no_motion = no_surface.or((!status.animations).then_some("Windows animation effects are off"));
        self.effect(c, r[1], "Liquid press", "The glass dips where you click", no_motion, |c| &mut c.liquid.liquid_press);
        let no_droplet = no_motion.or((!status.pill_is_capsule).then_some("Needs a lyric pill below the notch, not album tinted"));
        self.effect(c, r[2], "Droplet split and merge", "The lyric pill flows out of the notch and melts back", no_droplet, |c| &mut c.liquid.droplet);
        self.effect(c, r[3], "Prism hover", "More colour fringing while the pointer is on the notch", no_motion, |c| &mut c.liquid.prism_hover);
        self.effect(c, r[4], "Colors from the playing song", "The glass gradient takes its colours from the cover art while music plays", no_surface, |c| &mut c.liquid.gradient_from_music);
        let no_song = no_surface.or((!c.liquid.gradient_from_music).then_some("Turn on Colors from the playing song first"));
        self.effect(c, r[5], "Animate song gradient", "Gently drifts the gradient angle while music plays", no_motion.or(no_song), |c| &mut c.liquid.song_gradient_animate);
        self.dimmed(no_song.is_some(), |ui| {
            let pct = |v: f32| format!("{}%", (v * 100.0).round() as u32);
            ui.label_fit(r[6], "Song tint intensity", Some(no_song.unwrap_or("Strength of the cover-art gradient on the glass")), 160.0);
            let minus = R::new(r[6].right() - 144.0, r[6].cy() - 14.0, 28.0, 28.0);
            let plus = R::new(r[6].right() - 44.0, r[6].cy() - 14.0, 28.0, 28.0);
            let val_r = R::new(minus.right(), r[6].y, plus.x - minus.right(), r[6].h);
            let mut tmp = (c.liquid.song_gradient_intensity * 10.0).round() as u32;
            for (btn, d, g, ok) in [(minus, -1i8, '\u{E738}', tmp > 2), (plus, 1i8, icon::ADD, tmp < 20)] {
                if ok {
                    ui.s.hits.push((btn, Act::SongIntensity(d)));
                }
                let bg = if ok { C::WHITE.a(0.10) } else { C::WHITE.a(0.04) };
                ui.cv.fill_rrect(btn, 8.0, bg);
                ui.cv.glyph(g, btn.cx(), btn.cy(), 10.0, if ok { C::WHITE } else { DIM });
                let _ = &mut tmp;
            }
            ui.cv.text(&pct(c.liquid.song_gradient_intensity), val_r, 12.5, 650, C::WHITE, Align::Center);
        });
        self.effect(c, r[7], "Accent bleed", "The tint picks up the album cover's colour", no_surface, |c| &mut c.liquid.accent_bleed);
    }

    fn banner(&mut self, text: &str, action: Option<(&str, Act)>) {
        let h = if action.is_some() { 52.0 } else { 44.0 };
        let r = R::new(self.x, self.y, self.w, h);
        self.cv.fill_rrect(r, 12.0 * self.round, C::hex(0xFFB340).a(0.12));
        let button_w = action.map_or(0.0, |(label, _)| self.cv.gfx.text_width(label, 12.5, 600) + 30.0);
        self.cv.wrapped(text, R::new(r.x + 16.0, r.y + 6.0, r.w - 40.0 - button_w, h - 8.0), 12.0, 550, C::WHITE, Align::Left);
        if let Some((label, act)) = action {
            let b = R::new(r.right() - 12.0 - button_w, r.cy() - 14.0, button_w, 28.0);
            self.s.hits.push((b, act));
            self.cv.fill_rrect(b, 14.0, C::WHITE.a(if hovered(self.s, act) { 0.2 } else { 0.12 }));
            self.cv.text(label, b, 12.5, 600, C::WHITE, Align::Center);
        }
        self.y += h + 12.0;
    }

    /// Small print under a card.
    fn note(&mut self, text: &str, h: f32) {
        self.cv.wrapped(text, R::new(self.x + 4.0, self.y - 12.0, self.w - 8.0, h), 11.5, 500, DIM, Align::Left);
        self.y += h - 4.0;
    }

    fn choice(&mut self, c: &Config, r: R, label: &str, sub: &str, which: Choice, off: Option<&str>) {
        let labels = which.labels();
        let selected = which.selected(&c.liquid);
        self.dimmed(off.is_some(), |ui| {
            ui.label_fit(R::new(r.x, r.y, r.w, 50.0), label, Some(off.unwrap_or(sub)), 16.0);
            let bar = R::new(r.x + 16.0, r.bottom() - 42.0, r.w - 32.0, 30.0);
            ui.segments(bar, &labels, selected, CHOICE_SPRINGS + which as usize, |i| Act::Choice(which, i));
        });
    }

    fn contrast_row(&mut self, c: &Config, r: R, off: Option<&str>) {
        self.choice(c, r, "Text contrast", "Auto follows the backdrop; Light is white text, Dark is dark text", Choice::Contrast, None);
        // The reason shows, but the buttons stay usable: picking one is how the text colour is cleared.
        if let Some(why) = off {
            self.cv.text(why, R::new(r.x + 150.0, r.y + 6.0, r.w - 166.0, 20.0), 11.0, 600, C::hex(0xFFB340), Align::Right);
        }
    }

    fn effect(&mut self, c: &mut Config, r: R, label: &str, sub: &str, off: Option<&str>, field: BoolField) {
        self.dimmed(off.is_some(), |ui| ui.toggle(c, r, label, Some(off.unwrap_or(sub)), field));
    }

    fn slider(&mut self, c: &Config, r: R, k: Knob, off: Option<&str>) {
        let value = c.liquid.knob_value(k, true);
        let changed = c.liquid.knob_changed(k);
        self.dimmed(off.is_some(), |ui| {
            let track = R::new(r.right() - 16.0 - VALUE_W - TRACK_W, r.cy() - 2.0, TRACK_W, 4.0);
            ui.label_fit(r, k.label(), Some(off.unwrap_or(k.hint())), r.right() - track.x + 36.0);
            let (lo, hi, _) = k.range();
            let t = ((value - lo) / (hi - lo)).clamp(0.0, 1.0);
            let act = Act::Slider(k);
            let area = R::new(track.x - REACH, r.cy() - 14.0, track.w + 2.0 * REACH, 28.0);
            ui.s.hits.push((area, act));
            let active = hovered(ui.s, act) || ui.s.drag.as_ref().is_some_and(|d| d.0 == k);
            ui.cv.fill_rrect(track, 2.0, C::WHITE.a(0.16));
            ui.cv.fill_rrect(R::new(track.x, track.y, track.w * t, track.h), 2.0, Self::accent(c));
            ui.cv.fill_circle(track.x + track.w * t, r.cy(), if active { 9.0 } else { 7.5 }, C::WHITE);
            ui.cv.text(&k.format(value), R::new(track.right() + 10.0, r.y, VALUE_W - 10.0, r.h), 12.0, 600, C::WHITE, Align::Right);
            if changed {
                let reset = R::centered(track.x - 22.0, r.cy(), 24.0, 24.0);
                let act = Act::KnobReset(k);
                ui.s.hits.push((reset, act));
                ui.cv.glyph(icon::UNDO, reset.cx(), reset.cy(), 11.0, if hovered(ui.s, act) { C::WHITE } else { DIM });
            }
        });
    }

    fn swatches(&mut self, c: &Config, r: R, label: &str, paint: Paint, off: Option<&str>) {
        let current = paint.value(&c.liquid);
        self.dimmed(off.is_some(), |ui| {
            ui.label_fit(r, label, off, 330.0);
            let step = 30.0;
            let first = r.right() - 28.0 - step * 8.0;
            for (i, rgb) in paint.swatches().iter().enumerate() {
                let cx = first + i as f32 * step;
                let act = Act::Swatch(paint, i);
                ui.s.hits.push((R::centered(cx, r.cy(), 28.0, 28.0), act));
                let grow = if hovered(ui.s, act) { 1.0 } else { 0.0 };
                ui.cv.fill_circle(cx, r.cy(), 9.0 + grow, C::hex(*rgb));
                ui.cv.stroke_circle(cx, r.cy(), 9.0 + grow, C::WHITE.a(0.25), 1.0);
                if current.as_deref() == Some(glass::hex(*rgb).as_str()) {
                    ui.cv.stroke_circle(cx, r.cy(), 13.0, C::WHITE, 1.6);
                }
            }
            // The last circle opens the colour dialog, and shows a colour picked there.
            let cx = first + 8.0 * step + 2.0;
            let act = Act::PickColor(paint);
            ui.s.hits.push((R::centered(cx, r.cy(), 28.0, 28.0), act));
            let own = current.as_deref().filter(|v| !paint.swatches().iter().any(|s| glass::hex(*s) == *v)).and_then(glass::parse_hex);
            ui.cv.fill_circle(cx, r.cy(), 10.0, own.unwrap_or(C::WHITE.a(if hovered(ui.s, act) { 0.22 } else { 0.12 })));
            if own.is_some() {
                ui.cv.stroke_circle(cx, r.cy(), 13.0, C::WHITE, 1.6);
            } else {
                ui.cv.glyph(icon::ADD, cx, r.cy(), 9.0, C::WHITE);
            }
        });
    }
}
