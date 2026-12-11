//! The glass gradient in the colours of the playing song's cover art. While there is no
//! cover to take them from, the glass keeps the colours the user chose.

use std::time::Instant;

use crate::gfx::C;
use super::Optics;

/// How long a cross-fade between two songs (or back to the user's glass) takes.
const FADE_SECS: f32 = 0.65;
/// How much of the cover shows through when the user has not set a tint strength: the
/// default tint is too faint to tell one song from another.
const MIN_OPACITY: f32 = 0.30;
/// Share of the cover's colour in a solid style, so that black stays dark and white light.
const SOLID_SHARE: f32 = 0.3;

fn deep(c: C, depth: f32) -> C {
    let k = 1.0 - depth;
    C(c.0 * k, c.1 * k, c.2 * k, c.3)
}

fn pale(c: C, t: f32) -> C {
    let f = |v: f32| v + (1.0 - v) * t;
    C(f(c.0), f(c.1), f(c.2), c.3)
}

struct Fade {
    from: [C; 2],
    to: Option<[C; 2]>,
    start: Option<Instant>,
}

impl Default for Fade {
    fn default() -> Self {
        Fade { from: [C::CLEAR; 2], to: None, start: None }
    }
}

impl Fade {
    fn toward(&mut self, target: [C; 2], instant: bool, now: Instant) -> [C; 2] {
        match self.to {
            Some(to) if !instant => {
                if to != target {
                    self.from = self.at(now);
                    self.to = Some(target);
                    self.start = Some(now);
                }
            }
            _ => {
                self.from = target;
                self.to = Some(target);
                self.start = None;
            }
        }
        let shown = self.at(now);
        if self.start.is_some_and(|s| now.saturating_duration_since(s).as_secs_f32() >= FADE_SECS) {
            self.start = None;
        }
        shown
    }

    fn fading(&self) -> bool {
        self.start.is_some()
    }

    fn at(&self, now: Instant) -> [C; 2] {
        let to = self.to.unwrap_or(self.from);
        let Some(start) = self.start else { return to };
        let t = (now.saturating_duration_since(start).as_secs_f32() / FADE_SECS).clamp(0.0, 1.0);
        [self.from[0].mix(to[0], t), self.from[1].mix(to[1], t)]
    }
}

/// Cross-fading two-stop gradient from the playing song's cover art.
#[derive(Default)]
pub struct SongTint {
    fade: Fade,
    tinted: bool,
}

fn own_pair(g: &Optics) -> [C; 2] {
    let a = g.tint;
    let b = g.tint2.map_or(a, |c| C(c.0, c.1, c.2, a.3));
    [a, b]
}

fn song_pair(g: &Optics, own: [C; 2], [a, b]: [C; 2], dark: bool, own_opacity: bool, intensity: f32) -> [C; 2] {
    let intensity = intensity.clamp(0.2, 2.0);
    if g.solid {
        let share = (SOLID_SHARE * intensity).clamp(0.05, 0.75);
        return [
            C(own[0].mix(a, share).0, own[0].mix(a, share).1, own[0].mix(a, share).2, g.tint.3),
            C(own[1].mix(b, share).0, own[1].mix(b, share).1, own[1].mix(b, share).2, g.tint.3),
        ];
    }
    let fit = |c: C| {
        let c = if dark { deep(c, 0.2) } else { pale(c, 0.35) };
        let base_a = if own_opacity { g.tint.3 } else { g.tint.3.max(MIN_OPACITY) };
        let alpha = (base_a * intensity).clamp(0.08, 0.92);
        C(c.0, c.1, c.2, alpha)
    };
    [fit(a), fit(b)]
}

impl SongTint {
    /// Colours `g` for `song`, fading from what was shown before unless `instant`.
    /// Returns `true` while the fade needs more frames.
    pub fn apply(&mut self, g: &mut Optics, song: Option<[C; 2]>, dark: bool, own_opacity: bool, intensity: f32, instant: bool, now: Instant) -> bool {
        let own = own_pair(g);
        let resting = song.is_none() && !self.tinted;
        let target = song.map_or(own, |pair| song_pair(g, own, pair, dark, own_opacity, intensity));
        let [a, b] = self.fade.toward(target, instant || resting, now);
        let fading = self.fade.fading();
        self.tinted = song.is_some() || fading;
        if self.tinted {
            g.tint = a;
            g.tint2 = Some(C(b.0, b.1, b.2, 1.0));
        }
        fading
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::glass::{optics, Style};

    #[test]
    fn glass_fades_to_cover_gradient_and_back() {
        let t0 = Instant::now();
        let at = |s: f32| t0 + Duration::from_secs_f32(s);
        let plain = optics(Style::LiquidGlass, true);
        let cover = [C(1.0, 0.0, 0.0, 1.0), C(0.0, 0.0, 1.0, 1.0)];
        let mut tint = SongTint::default();

        let mut g = plain;
        assert!(!tint.apply(&mut g, None, true, false, 1.0, false, t0));
        assert!(g.tint2.is_none());

        let mut g = plain;
        assert!(tint.apply(&mut g, Some(cover), true, false, 1.0, false, at(0.1)));
        let mut g = plain;
        assert!(!tint.apply(&mut g, Some(cover), true, false, 1.0, false, at(1.0)));
        assert!((g.tint.3 - MIN_OPACITY).abs() < 1e-4);
        assert!(g.tint.0 > 0.7 && g.tint.2 < 0.05);
        let t2 = g.tint2.unwrap();
        assert!(t2.2 > 0.7 && t2.0 < 0.05);

        let mut g = plain;
        assert!(tint.apply(&mut g, None, true, false, 1.0, false, at(1.2)));
        let mut g = plain;
        assert!(!tint.apply(&mut g, None, true, false, 1.0, false, at(2.5)));
        assert!(g.tint2.is_none());
    }
}
