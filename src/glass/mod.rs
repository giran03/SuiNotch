//! Sui-family glass: the settings, the four styles, presets and sliders, and how they resolve
//! into the optics the shader draws. Drawing lives in `gpu`, what sits behind the glass in
//! `backdrop` and `live`, and `host` ties them to the notch.
//!
//! Ported from SuiDock (MIT, same author); names, ranges and rules follow the Sui-family glass spec.

pub mod backdrop;
pub mod gpu;
pub mod host;
pub mod live;
pub mod song_tint;

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

use serde::{Deserialize, Serialize};

use crate::gfx::C;

pub const DEFAULT_LIGHT_ANGLE: f32 = -35.0;
pub const CAPTURE_FPS: [u32; 3] = [15, 30, 60];
/// Dark and light tints of the Liquid Glass style, and the choices "Dark" and "Light" stand for.
pub const DARK_TINT: u32 = 0x101114;
pub const LIGHT_TINT: u32 = 0xffffff;
/// Text on light glass.
pub const DARK_INK: u32 = 0x14161a;
/// What Liquid Glass is painted with when Windows asks for no transparency.
pub const SURFACE_SOLID: u32 = 0x1c1d22;
pub const SWATCHES: [u32; 8] = [0x101114, 0xffffff, 0x3ba7ff, 0x06b6d4, 0x8b5cf6, 0xec4899, 0x10b981, 0xf59e0b];
pub const TEXT_SWATCHES: [u32; 8] = [0xffffff, 0x14161a, 0x3ba7ff, 0xbae6fd, 0xfde68a, 0xa7f3d0, 0xfecdd3, 0xd8b4fe];

/// An enum stored as a lowercase string, where a value this version does not know reads as the default.
macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $($variant:ident = $key:literal, $label:literal;)+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum $name {
            #[default]
            $($variant,)+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub const LABELS: &'static [&'static str] = &[$($label),+];
            pub fn index(self) -> usize {
                Self::ALL.iter().position(|v| *v == self).unwrap_or(0)
            }
            pub fn at(i: usize) -> Self {
                Self::ALL.get(i).copied().unwrap_or_default()
            }
        }
        impl From<String> for $name {
            fn from(s: String) -> Self {
                match s.as_str() {
                    $($key => $name::$variant,)+
                    _ => $name::default(),
                }
            }
        }
        impl From<$name> for String {
            fn from(v: $name) -> String {
                match v {
                    $($name::$variant => $key.to_string(),)+
                }
            }
        }
    };
}

choice!(Style {
    LiquidGlass = "liquid_glass", "Liquid Glass";
    Midnight = "midnight", "Midnight";
    Black = "black", "Black";
    White = "white", "White";
});

choice!(Preset {
    None = "", "Style";
    Clear = "clear", "Clear";
    Frost = "frost", "Frost";
    Prism = "prism", "Prism";
    Smoked = "smoked", "Smoked";
    Custom = "custom", "Custom";
});

choice!(LiveMode {
    Off = "off", "Off";
    Auto = "auto", "Auto";
    Always = "always", "Always";
});

choice!(Contrast {
    Auto = "auto", "Auto";
    Light = "light", "Light";
    Dark = "dark", "Dark";
});

/// Optional per-parameter overrides on top of the style. `None` inherits from the style, so
/// switching styles keeps untouched optics.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overrides {
    pub frost: Option<f32>,
    pub ior: Option<f32>,
    pub dispersion: Option<f32>,
    pub thickness: Option<f32>,
    pub bezel: Option<f32>,
    pub rim: Option<f32>,
    pub saturation: Option<f32>,
    pub tint_opacity: Option<f32>,
    /// "dark", "light", "accent" or "#rrggbb"; None is the style's own.
    pub tint_color: Option<String>,
    /// A second tint, blended across the notch.
    pub tint_color2: Option<String>,
    pub tint_gradient_angle: Option<f32>,
    pub shadow: Option<f32>,
    pub smooth_k: Option<f32>,
    pub reflection: Option<f32>,
    pub grain: Option<f32>,
    pub hover_lift: Option<f32>,
}

impl Overrides {
    /// Stored values are outside input: clamp numbers and drop colours we do not understand.
    pub fn sanitize(&mut self) {
        for k in Knob::ALL {
            let (lo, hi, _) = k.range();
            if let Some(slot) = k.slot(self) {
                *slot = slot.filter(|v| v.is_finite()).map(|v| v.clamp(lo, hi));
            }
        }
        for c in [&mut self.tint_color, &mut self.tint_color2] {
            if c.as_deref().is_some_and(|s| !matches!(s, "dark" | "light" | "accent") && parse_hex(s).is_none()) {
                *c = None;
            }
        }
    }
}

/// Everything the Glass page stores.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub style: Style,
    pub preset: Preset,
    pub overrides: Overrides,
    /// The user's own set, kept while other presets are tried.
    pub custom: Option<Overrides>,
    pub light_angle: f32,
    pub live: LiveMode,
    pub capture_fps: u32,
    pub contrast: Contrast,
    /// "" follows the contrast setting; "accent" or "#rrggbb" colours the notch's text.
    pub text_color: String,
    pub spotlight: bool,
    pub liquid_press: bool,
    pub droplet: bool,
    pub prism_hover: bool,
    pub accent_bleed: bool,
    #[serde(default = "default_true")]
    pub gradient_from_music: bool,
    #[serde(default = "default_one")]
    pub song_gradient_intensity: f32,
    #[serde(default = "default_true")]
    pub song_gradient_animate: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            style: Style::LiquidGlass,
            preset: Preset::Prism,
            overrides: preset_overrides(Preset::Prism),
            custom: None,
            light_angle: DEFAULT_LIGHT_ANGLE,
            live: LiveMode::Always,
            capture_fps: 60,
            contrast: Contrast::Auto,
            text_color: String::new(),
            spotlight: false,
            liquid_press: false,
            droplet: false,
            prism_hover: false,
            accent_bleed: false,
            gradient_from_music: true,
            song_gradient_intensity: 1.0,
            song_gradient_animate: true,
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        self.overrides.sanitize();
        if let Some(c) = &mut self.custom {
            c.sanitize();
        }
        if !self.light_angle.is_finite() {
            self.light_angle = DEFAULT_LIGHT_ANGLE;
        }
        self.light_angle = self.light_angle.clamp(-180.0, 180.0);
        if !CAPTURE_FPS.contains(&self.capture_fps) {
            self.capture_fps = 60;
        }
        if !self.text_color.is_empty() && self.text_color != "accent" && parse_hex(&self.text_color).is_none() {
            self.text_color.clear();
        }
        if !self.song_gradient_intensity.is_finite() {
            self.song_gradient_intensity = 1.0;
        }
        self.song_gradient_intensity = self.song_gradient_intensity.clamp(0.2, 2.0);
    }

    pub fn is_glass(&self) -> bool {
        self.style == Style::LiquidGlass
    }

    /// A preset replaces the whole override set. Custom restores the saved set, or saves this one.
    pub fn apply_preset(&mut self, preset: Preset) {
        match preset {
            Preset::Custom => match &self.custom {
                Some(c) => self.overrides = c.clone(),
                None => self.custom = Some(self.overrides.clone()),
            },
            p => self.overrides = preset_overrides(p),
        }
        self.preset = preset;
    }

    /// Any hand edit makes the set the user's own.
    pub fn edit(&mut self, f: impl FnOnce(&mut Settings)) {
        f(self);
        self.preset = Preset::Custom;
        self.custom = Some(self.overrides.clone());
    }

    pub fn is_default_glass(&self) -> bool {
        self.preset == Preset::None && self.overrides == Overrides::default() && self.light_angle == DEFAULT_LIGHT_ANGLE
    }

    /// Back to the style's own optics. The saved Custom set stays.
    pub fn reset_optics(&mut self) {
        self.preset = Preset::None;
        self.overrides = Overrides::default();
        self.light_angle = DEFAULT_LIGHT_ANGLE;
    }

    /// One slider back to the last named preset's value, else the style's.
    pub fn reset_knob(&mut self, k: Knob) {
        if k == Knob::LightAngle {
            self.edit(|s| s.light_angle = DEFAULT_LIGHT_ANGLE);
            return;
        }
        let mut base = preset_overrides(self.preset);
        let value = k.slot(&mut base).and_then(|v| *v);
        if self.preset != Preset::Custom && self.preset != Preset::None {
            // Already on a named preset: going back to its value keeps it that preset.
            if let Some(slot) = k.slot(&mut self.overrides) {
                *slot = value;
            }
            return;
        }
        self.edit(|s| {
            if let Some(slot) = k.slot(&mut s.overrides) {
                *slot = None;
            }
        });
    }

    pub fn knob_value(&self, k: Knob, dark: bool) -> f32 {
        if k == Knob::LightAngle {
            return self.light_angle;
        }
        let mut o = self.overrides.clone();
        k.slot(&mut o).and_then(|v| *v).unwrap_or_else(|| k.style_value(&optics(self.style, dark)))
    }

    pub fn knob_changed(&self, k: Knob) -> bool {
        if k == Knob::LightAngle {
            return self.light_angle != DEFAULT_LIGHT_ANGLE;
        }
        let mut o = self.overrides.clone();
        k.slot(&mut o).is_some_and(|v| v.is_some())
    }

    pub fn set_knob(&mut self, k: Knob, v: f32) {
        let (lo, hi, step) = k.range();
        let v = ((v / step).round() * step).clamp(lo, hi);
        if (self.knob_value(k, true) - v).abs() < step * 0.25 {
            return;
        }
        self.edit(|s| {
            if k == Knob::LightAngle {
                s.light_angle = v;
            } else if let Some(slot) = k.slot(&mut s.overrides) {
                *slot = Some(v);
            }
        });
    }

    /// A two-tone pick, or Default to clear both tints.
    pub fn apply_gradient(&mut self, i: usize) {
        self.edit(|s| match GRADIENTS.get(i).and_then(|g| g.1) {
            Some((a, b)) => {
                let o = &mut s.overrides;
                o.tint_color = Some(hex(a));
                o.tint_color2 = Some(hex(b));
                o.tint_opacity = Some(o.tint_opacity.unwrap_or(0.28).max(0.22));
            }
            None => {
                s.overrides.tint_color = None;
                s.overrides.tint_color2 = None;
            }
        });
    }

    pub fn gradient_index(&self) -> Option<usize> {
        let now = (self.overrides.tint_color.clone(), self.overrides.tint_color2.clone());
        GRADIENTS.iter().position(|(_, pair)| now == pair.map_or((None, None), |(a, b)| (Some(hex(a)), Some(hex(b)))))
    }

    /// Sets the primary (`second` false) or second tint. A picked colour also gets an opacity that shows it.
    pub fn set_tint(&mut self, second: bool, value: Option<String>) {
        self.edit(|s| {
            if value.as_deref().is_some_and(|v| v.starts_with('#')) && s.overrides.tint_opacity.is_none() {
                s.overrides.tint_opacity = Some(0.24);
            }
            if second {
                s.overrides.tint_color2 = value;
            } else {
                s.overrides.tint_color = value;
            }
        });
    }
}

/// The gradient quick picks: name and the two colours, None for no tint of our own.
pub const GRADIENTS: [(&str, Option<(u32, u32)>); 5] = [
    ("Default", None),
    ("Ocean", Some((0x0ea5e9, 0x6366f1))),
    ("Sunset", Some((0xf97316, 0xec4899))),
    ("Aurora", Some((0x10b981, 0x3b82f6))),
    ("Berry", Some((0x8b5cf6, 0xec4899))),
];

pub fn preset_overrides(p: Preset) -> Overrides {
    let base = Overrides::default();
    match p {
        Preset::Clear => Overrides { frost: Some(0.4), ior: Some(1.65), dispersion: Some(0.015), tint_opacity: Some(0.06), reflection: Some(1.2), ..base },
        Preset::Frost => Overrides { frost: Some(4.2), ior: Some(1.25), dispersion: Some(0.0), tint_opacity: Some(0.32), grain: Some(0.02), ..base },
        Preset::Prism => Overrides { frost: Some(1.2), ior: Some(1.80), dispersion: Some(0.050), rim: Some(1.0), saturation: Some(1.7), ..base },
        Preset::Smoked => Overrides { frost: Some(2.6), ior: Some(1.40), tint_opacity: Some(0.45), tint_color: Some("dark".into()), saturation: Some(1.0), ..base },
        Preset::None | Preset::Custom => base,
    }
}

/// The sliders of the Glass page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Knob {
    Frost,
    Ior,
    Dispersion,
    Thickness,
    Bezel,
    Rim,
    LightAngle,
    Reflection,
    HoverLift,
    GradientAngle,
    TintOpacity,
    Saturation,
    Shadow,
    SmoothK,
    Grain,
}

impl Knob {
    pub const ALL: [Knob; 15] = [
        Knob::Frost, Knob::Ior, Knob::Dispersion, Knob::Thickness, Knob::Bezel, Knob::Rim, Knob::LightAngle, Knob::Reflection,
        Knob::HoverLift, Knob::GradientAngle, Knob::TintOpacity, Knob::Saturation, Knob::Shadow, Knob::SmoothK, Knob::Grain,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Knob::Frost => "Blur / Frost",
            Knob::Ior => "Refractiveness (IOR)",
            Knob::Dispersion => "Dispersion",
            Knob::Thickness => "Glass thickness",
            Knob::Bezel => "Bezel width",
            Knob::Rim => "Rim highlight",
            Knob::LightAngle => "Light angle",
            Knob::Reflection => "Fresnel reflection",
            Knob::HoverLift => "Hover swell",
            Knob::GradientAngle => "Gradient angle",
            Knob::TintOpacity => "Tint opacity",
            Knob::Saturation => "Backdrop vibrancy",
            Knob::Shadow => "Drop shadow",
            Knob::SmoothK => "Liquid merge",
            Knob::Grain => "Frosted grain",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Knob::Frost => "Backdrop blur level",
            Knob::Ior => "1.00 is flat, 1.50 is glass",
            Knob::Dispersion => "Colour split at the curved edge",
            Knob::Thickness => "Optical depth of the lens",
            Knob::Bezel => "Width of the curved refracting edge",
            Knob::Rim => "Edge outline and shading",
            Knob::LightAngle => "Rim shading; 0 is from the top",
            Knob::Reflection => "Glossy reflection on the curved edge",
            Knob::HoverLift => "Swell under the pointer",
            Knob::GradientAngle => "0 blends from left to right",
            Knob::TintOpacity => "Tint over the backdrop",
            Knob::Saturation => "Saturation of light passing through",
            Knob::Shadow => "Soft shadow beneath the open notch",
            Knob::SmoothK => "Melts the lyric pill into it",
            Knob::Grain => "Subtle etched-glass texture",
        }
    }

    /// (lowest, highest, step)
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Knob::Frost => (0.0, 5.0, 0.1),
            Knob::Ior => (1.0, 2.0, 0.01),
            Knob::Dispersion => (0.0, 0.06, 0.002),
            Knob::Thickness => (4.0, 40.0, 1.0),
            Knob::Bezel => (4.0, 32.0, 1.0),
            Knob::Rim => (0.0, 1.5, 0.05),
            Knob::LightAngle | Knob::GradientAngle => (-180.0, 180.0, 5.0),
            Knob::Reflection => (0.0, 1.5, 0.05),
            Knob::HoverLift => (0.5, 2.0, 0.05),
            Knob::TintOpacity => (0.0, 0.85, 0.02),
            Knob::Saturation => (0.5, 2.2, 0.05),
            Knob::Shadow => (0.0, 0.5, 0.02),
            Knob::SmoothK => (0.0, 20.0, 1.0),
            Knob::Grain => (0.0, 0.08, 0.005),
        }
    }

    pub fn format(self, v: f32) -> String {
        match self {
            Knob::Frost => format!("{v:.1}"),
            Knob::Ior | Knob::Saturation | Knob::Rim | Knob::Reflection => format!("{v:.2}"),
            Knob::Dispersion | Knob::Grain => format!("{v:.3}"),
            Knob::Thickness | Knob::Bezel | Knob::SmoothK => format!("{v:.0} px"),
            Knob::LightAngle | Knob::GradientAngle => format!("{v:.0}\u{b0}"),
            Knob::HoverLift => format!("{v:.2}x"),
            Knob::TintOpacity | Knob::Shadow => format!("{:.0}%", v * 100.0),
        }
    }

    /// Where this slider is stored among the overrides; the light angle is stored on its own.
    fn slot(self, o: &mut Overrides) -> Option<&mut Option<f32>> {
        Some(match self {
            Knob::Frost => &mut o.frost,
            Knob::Ior => &mut o.ior,
            Knob::Dispersion => &mut o.dispersion,
            Knob::Thickness => &mut o.thickness,
            Knob::Bezel => &mut o.bezel,
            Knob::Rim => &mut o.rim,
            Knob::LightAngle => return None,
            Knob::Reflection => &mut o.reflection,
            Knob::HoverLift => &mut o.hover_lift,
            Knob::GradientAngle => &mut o.tint_gradient_angle,
            Knob::TintOpacity => &mut o.tint_opacity,
            Knob::Saturation => &mut o.saturation,
            Knob::Shadow => &mut o.shadow,
            Knob::SmoothK => &mut o.smooth_k,
            Knob::Grain => &mut o.grain,
        })
    }

    fn style_value(self, g: &Optics) -> f32 {
        match self {
            Knob::Frost => g.frost,
            Knob::Ior => g.ior,
            Knob::Dispersion => g.dispersion,
            Knob::Thickness => g.thickness,
            Knob::Bezel => g.bezel,
            Knob::Rim => g.rim,
            Knob::LightAngle => DEFAULT_LIGHT_ANGLE,
            Knob::Reflection => g.reflection,
            Knob::HoverLift => g.hover_lift,
            Knob::GradientAngle => g.grad_angle,
            Knob::TintOpacity => g.tint.3,
            Knob::Saturation => g.saturation,
            Knob::Shadow => g.shadow,
            Knob::SmoothK => g.smooth_k,
            Knob::Grain => g.grain,
        }
    }
}

/// Resolved optics, in DIPs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optics {
    pub solid: bool,
    pub ior: f32,
    pub dispersion: f32,
    pub frost: f32,
    /// Tint colour; alpha is how much of it is mixed in.
    pub tint: C,
    pub tint2: Option<C>,
    pub grad_angle: f32,
    pub rim: f32,
    pub saturation: f32,
    pub thickness: f32,
    pub bezel: f32,
    pub shadow: f32,
    pub smooth_k: f32,
    pub reflection: f32,
    pub grain: f32,
    pub hover_lift: f32,
}

fn rgba(rgb: u32, a: f32) -> C {
    let c = C::hex(rgb);
    C(c.0, c.1, c.2, a)
}

/// A style's own optics, before any override.
pub fn optics(style: Style, dark: bool) -> Optics {
    let base = Optics {
        solid: false,
        ior: 1.5,
        dispersion: 0.02,
        frost: 2.0,
        tint: if dark { rgba(DARK_TINT, 0.12) } else { rgba(LIGHT_TINT, 0.10) },
        tint2: None,
        grad_angle: 0.0,
        rim: 0.7,
        saturation: 1.4,
        thickness: 24.0,
        bezel: 18.0,
        shadow: 0.22,
        smooth_k: 8.0,
        reflection: 1.0,
        grain: 0.0,
        hover_lift: 1.0,
    };
    match style {
        Style::LiquidGlass => base,
        Style::Midnight => Optics { solid: true, tint: rgba(0x0d0e12, 1.0), rim: 0.45, ..base },
        Style::Black => Optics { solid: true, tint: rgba(0x000000, 1.0), rim: 0.15, shadow: 0.22, ..base },
        Style::White => Optics { solid: true, tint: rgba(0xf6f7f9, 1.0), rim: 0.2, shadow: 0.12, ..base },
    }
}

/// The optics to draw: the style with the user's overrides. Solid styles take only the shadow.
pub fn resolve(s: &Settings, dark: bool, accent: C) -> Optics {
    let mut g = optics(s.style, dark);
    let o = &s.overrides;
    if let Some(v) = o.shadow {
        g.shadow = v;
    }
    if g.solid {
        return g;
    }
    for (value, slot) in [
        (o.frost, &mut g.frost),
        (o.ior, &mut g.ior),
        (o.dispersion, &mut g.dispersion),
        (o.thickness, &mut g.thickness),
        (o.bezel, &mut g.bezel),
        (o.rim, &mut g.rim),
        (o.saturation, &mut g.saturation),
        (o.smooth_k, &mut g.smooth_k),
        (o.reflection, &mut g.reflection),
        (o.grain, &mut g.grain),
        (o.hover_lift, &mut g.hover_lift),
        (o.tint_gradient_angle, &mut g.grad_angle),
    ] {
        if let Some(v) = value {
            *slot = v;
        }
    }
    let pick = |v: &str| match v {
        "dark" => Some(C::hex(DARK_TINT)),
        "light" => Some(C::hex(LIGHT_TINT)),
        "accent" => Some(accent),
        other => parse_hex(other),
    };
    if let Some(rgb) = o.tint_color.as_deref().and_then(pick) {
        g.tint = C(rgb.0, rgb.1, rgb.2, g.tint.3);
    }
    g.tint2 = o.tint_color2.as_deref().and_then(pick);
    if let Some(a) = o.tint_opacity {
        g.tint.3 = a;
    }
    g
}

/// Whether Liquid Glass should be dark, judged from the brightness (0..1, sRGB) behind it, with
/// hysteresis so a mid-grey backdrop does not make the notch flicker.
pub fn backdrop_is_dark(luma: f32, was_dark: bool) -> bool {
    if was_dark {
        luma < 0.55
    } else {
        luma < 0.45
    }
}

/// The least tint that keeps text readable over a backdrop of brightness `luma`: enough dark tint
/// to bring it down to where white text passes 4.5:1, or enough white to lift it for dark text.
pub fn readable_tint_floor(luma: f32, dark: bool) -> f32 {
    const WHITE_TEXT_MAX: f32 = 0.46;
    const DARK_TEXT_MIN: f32 = 0.60;
    let tint = if dark { 0.066 } else { 1.0 };
    let limit = if dark { WHITE_TEXT_MAX } else { DARK_TEXT_MIN };
    let over = if dark { luma > limit } else { luma < limit };
    if !over {
        return 0.0;
    }
    ((luma - limit) / (luma - tint)).clamp(0.0, 0.85)
}

pub fn parse_hex(s: &str) -> Option<C> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok().map(C::hex)
}

pub fn hex(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_settings_are_live_prism() {
        let s = Settings::default();
        assert_eq!((s.live, s.preset), (LiveMode::Always, Preset::Prism));
        assert_eq!(s.overrides, preset_overrides(Preset::Prism));
    }

    #[test]
    fn a_preset_replaces_the_set_and_custom_comes_back() {
        let mut s = Settings::default();
        s.set_knob(Knob::Bezel, 30.0);
        assert_eq!(s.preset, Preset::Custom);
        s.apply_preset(Preset::Frost);
        assert_eq!(s.overrides.bezel, None);
        assert_eq!(s.overrides.frost, Some(4.2));
        s.apply_preset(Preset::Custom);
        assert_eq!(s.overrides.bezel, Some(30.0));
    }

    #[test]
    fn choosing_custom_first_saves_the_current_set() {
        let mut s = Settings::default();
        s.apply_preset(Preset::Prism);
        s.apply_preset(Preset::Custom);
        assert_eq!(s.custom, Some(preset_overrides(Preset::Prism)));
    }

    #[test]
    fn reset_goes_back_to_the_style_and_keeps_custom() {
        let mut s = Settings::default();
        s.set_knob(Knob::LightAngle, 40.0);
        s.set_knob(Knob::Frost, 1.0);
        s.reset_optics();
        assert!(s.is_default_glass());
        assert!(s.custom.is_some());
    }

    #[test]
    fn resetting_a_slider_returns_to_the_presets_value() {
        let mut s = Settings::default();
        s.apply_preset(Preset::Frost);
        s.reset_knob(Knob::Frost);
        assert_eq!((s.preset, s.overrides.frost), (Preset::Frost, Some(4.2)));
        s.set_knob(Knob::Ior, 1.9);
        s.reset_knob(Knob::Ior);
        assert_eq!(s.overrides.ior, None);
    }

    #[test]
    fn sliders_snap_to_steps_and_clamp() {
        let mut s = Settings::default();
        s.set_knob(Knob::Thickness, 99.0);
        assert_eq!(s.overrides.thickness, Some(40.0));
        s.set_knob(Knob::LightAngle, 12.0);
        assert_eq!(s.light_angle, 10.0);
    }

    #[test]
    fn stored_values_are_clamped_and_bad_colours_dropped() {
        let mut s: Settings = serde_json::from_str(
            r##"{"style":"ios_glass","preset":"nonsense","light_angle":900,"capture_fps":240,"text_color":"red",
                 "overrides":{"frost":99,"ior":-1,"tint_color":"url(x)","tint_color2":"#00ff00"}}"##,
        )
        .unwrap();
        s.sanitize();
        assert_eq!((s.style, s.preset), (Style::LiquidGlass, Preset::None));
        assert_eq!((s.light_angle, s.capture_fps, s.text_color.as_str()), (180.0, 60, ""));
        assert_eq!((s.overrides.frost, s.overrides.ior), (Some(5.0), Some(1.0)));
        assert_eq!((s.overrides.tint_color, s.overrides.tint_color2.as_deref()), (None, Some("#00ff00")));
    }

    #[test]
    fn solid_styles_ignore_optics_but_take_the_shadow() {
        let mut s = Settings::default();
        s.set_knob(Knob::Frost, 5.0);
        s.set_knob(Knob::Shadow, 0.4);
        s.style = Style::Black;
        let g = resolve(&s, true, C::WHITE);
        assert!(g.solid);
        assert_eq!(g.frost, optics(Style::Black, true).frost);
        assert!((g.shadow - 0.4).abs() < 1e-5);
    }

    #[test]
    fn gradient_picks_set_both_tints_and_a_visible_opacity() {
        let mut s = Settings::default();
        s.apply_gradient(2);
        assert_eq!(s.gradient_index(), Some(2));
        assert_eq!(s.overrides.tint_opacity, Some(0.28));
        s.apply_gradient(0);
        assert_eq!((s.overrides.tint_color.clone(), s.overrides.tint_color2.clone()), (None, None));
    }

    #[test]
    fn polarity_has_hysteresis_and_the_tint_floor_follows_brightness() {
        assert!(backdrop_is_dark(0.5, true));
        assert!(!backdrop_is_dark(0.5, false));
        assert_eq!(readable_tint_floor(0.2, true), 0.0);
        let a = readable_tint_floor(1.0, true);
        assert!((1.0 * (1.0 - a) + 0.066 * a - 0.46).abs() < 0.001);
        assert!(readable_tint_floor(0.2, false) > 0.0);
    }
}
