//! Drawing of the notch body, its closed states, HUDs, alerts, the lyrics pill and the
//! page bar, plus click dispatch. Page contents live in `pages.rs`.

use std::time::Instant;

use crate::app::{App, Deferred};
use crate::gfx::{icon, Align, Canvas, C, R};
use crate::media::{self, Command};
use crate::notch::{self, EditTarget, Hit, Hud, Page, TextField};
use crate::pages;
use crate::pomodoro::Phase;
use crate::store;

pub const DIM: C = C(1.0, 1.0, 1.0, 0.56);
pub const FAINT: C = C(1.0, 1.0, 1.0, 0.1);
pub const SUBTLE: C = C(1.0, 1.0, 1.0, 0.18);

pub fn accent(app: &App) -> C {
    C::hex(app.cfg.accent_rgb())
}

/// The notch body's fill when no glass is drawn: the solid style's colour, or the opaque surface
/// Liquid Glass falls back to.
pub fn surface(app: &App) -> C {
    if app.cfg.liquid.is_glass() {
        C::hex(crate::glass::SURFACE_SOLID)
    } else {
        crate::glass::optics(app.cfg.liquid.style, true).tint
    }
}

pub fn hit(app: &mut App, r: R, h: Hit) {
    app.notch.hits.push((r, h));
}

pub fn hovered(app: &App, h: Hit) -> bool {
    app.notch.hover == Some(h)
}

pub fn pressed(app: &App, h: Hit) -> bool {
    app.notch.pressed.is_some_and(|(p, _, _)| p == h) && hovered(app, h)
}

pub fn icon_button(cv: &Canvas, app: &mut App, cx: f32, cy: f32, size: f32, glyph: char, h: Hit, color: C) {
    icon_button_with(cv, app, cx, cy, size, h, |cv, s| cv.glyph(glyph, cx, cy, s, color));
}

/// An icon button whose picture is drawn by `draw` (given the size, which dips a little while pressed),
/// for icons the icon font doesn't have.
pub fn icon_button_with(cv: &Canvas, app: &mut App, cx: f32, cy: f32, size: f32, h: Hit, draw: impl FnOnce(&Canvas, f32)) {
    let r = R::centered(cx, cy, size * 2.1, size * 2.1);
    hit(app, r, h);
    if hovered(app, h) {
        cv.fill_circle(cx, cy, size * 1.05, if pressed(app, h) { SUBTLE } else { FAINT });
    }
    draw(cv, if pressed(app, h) { size * 0.92 } else { size });
}

/// A speech bubble with two lines of text in it: the lyrics icon. `size` matches an icon-font glyph of that size.
pub fn lyrics_glyph(cv: &Canvas, cx: f32, cy: f32, size: f32, color: C) {
    // Sized to match the icon-font glyphs beside it (about `size` across). The body sits a little above
    // the centre so that, with the tail, the whole bubble is centred on `cy` like they are.
    let stroke = (size * 0.11).max(1.1);
    let body = R::centered(cx, cy - size * 0.14, size * 1.15, size * 0.92);
    cv.stroke_rrect(body, size * 0.26, color, stroke);
    // The tail, at the bottom left, drawn solid so it joins the outline.
    if let Some(mut p) = cv.path() {
        let base = body.bottom() - stroke * 0.5;
        p.move_to(body.x + size * 0.24, base).line_to(body.x + size * 0.17, base + size * 0.27).line_to(body.x + size * 0.46, base);
        cv.fill_path(&p.finish(true), color);
    }
    let (left, right) = (body.x + size * 0.26, body.right() - size * 0.26);
    cv.line(left, body.cy() - size * 0.12, right, body.cy() - size * 0.12, color, stroke);
    cv.line(left, body.cy() + size * 0.14, left + (right - left) * 0.62, body.cy() + size * 0.14, color, stroke);
}

/// Show whether lyric lines sit below or inside the little notch; a slash means off.
pub fn lyrics_mode_glyph(cv: &Canvas, cx: f32, cy: f32, size: f32, color: C, mode: crate::lyric_style::LyricsMode) {
    use crate::lyric_style::LyricsMode;
    let stroke = (size * 0.11).max(1.1);
    if mode == LyricsMode::Off {
        lyrics_glyph(cv, cx, cy, size, color);
        cv.line(cx - size * 0.6, cy + size * 0.6, cx + size * 0.6, cy - size * 0.6, color, stroke);
        return;
    }
    if mode == LyricsMode::Custom {
        lyrics_glyph(cv, cx, cy, size, color);
        return;
    }
    let outside = matches!(mode, LyricsMode::Outside | LyricsMode::Both);
    let body = R::centered(cx, cy - if outside { size * 0.2 } else { 0.0 }, size * 1.2, size * 0.8);
    cv.stroke_rrect(body, size * 0.22, color, stroke);
    let y = if outside { body.bottom() + size * 0.3 } else { body.cy() - size * 0.15 };
    let half = size * if outside { 0.45 } else { 0.32 };
    cv.line(cx - half, y, cx + half, y, color, stroke);
    cv.line(cx - half, y + size * 0.28, cx + half * 0.4, y + size * 0.28, color, stroke);
    if mode == LyricsMode::Both {
        cv.line(cx - size * 0.32, body.cy() - size * 0.15, cx + size * 0.32, body.cy() - size * 0.15, color, stroke);
        cv.line(cx - size * 0.32, body.cy() + size * 0.13, cx + size * 0.13, body.cy() + size * 0.13, color, stroke);
    }
}

pub fn pill_button(cv: &Canvas, app: &mut App, r: R, label: &str, h: Hit, primary: bool) {
    hit(app, r, h);
    let base = if primary { accent(app) } else { C::WHITE.a(0.12) };
    let fill = if pressed(app, h) {
        base.mix(C::BLACK, 0.2)
    } else if hovered(app, h) {
        base.mix(C::WHITE, 0.14)
    } else {
        base
    };
    cv.fill_rrect(r, r.h / 2.0, fill);
    let fg = if primary { readable_on(base) } else { C::WHITE };
    cv.text(label, r, 12.5, 600, fg, Align::Center);
}

pub fn readable_on(bg: C) -> C {
    let lum = 0.299 * bg.0 + 0.587 * bg.1 + 0.114 * bg.2;
    if lum > 0.62 {
        C(0.04, 0.05, 0.07, 1.0)
    } else {
        // Not quite pure white: text on a coloured fill stays light when the notch's ink is dark.
        C(0.998, 0.998, 0.998, 1.0)
    }
}

pub fn bar(cv: &Canvas, r: R, frac: f32, fg: C) {
    cv.fill_rrect(r, r.h / 2.0, C::WHITE.a(0.16));
    let w = (r.w * frac.clamp(0.0, 1.0)).max(r.h);
    if frac > 0.0 {
        cv.fill_rrect(R::new(r.x, r.y, w, r.h), r.h / 2.0, fg);
    }
}

pub fn fmt_ms(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

// ------------------------------------------------------------------ frame

pub fn draw_notch(cv: &mut Canvas, app: &mut App) {
    let body = app.notch.body();
    let open = app.notch.open.value.clamp(0.0, 1.0);
    let radius = app.notch.radius.value;
    let raised = app.notch.alert.is_some() || app.notch.hud.is_some();
    let style = app.cfg.style();
    // How visible the drop shadow is: it belongs to the open notch and to popups.
    let lifted = if !app.cfg.shadow { 0.0 } else if raised { 0.7 } else if open > 0.02 { open } else { 0.0 };
    let glass_drawn = prepare_glass(cv, app, body, radius, lifted);
    // A floating notch gets its shadow all round; the others hide its top edge off screen.
    let shadow_top = if style == crate::config::NotchStyle::Floating { -2.0 } else { -20.0 };
    if !glass_drawn && lifted > 0.0 {
        let own = crate::glass::resolve(&app.cfg.liquid, true, accent(app)).shadow;
        let strength = own / crate::glass::optics(crate::glass::Style::LiquidGlass, true).shadow;
        for i in 1..=7 {
            let g = i as f32 * 2.6;
            cv.fill_rrect(R::new(body.x - g * 0.5, shadow_top, body.w + g, body.h - shadow_top + g * 0.9), radius + g, C::BLACK.a(lifted * 0.045 * strength));
        }
    }
    if app.notch.gap.value > 0.5 {
        // Nearly invisible, but not fully transparent: it keeps the screen edge above a floating
        // notch hoverable.
        let gap = app.notch.gap.value;
        cv.fill_rect(R::new(body.x - notch::FLARE, -gap, body.w + 2.0 * notch::FLARE, gap + 1.0), C::BLACK.a(0.006));
    }
    let Some(path) = notch::outline(cv, body, radius, style) else { return };
    if !glass_drawn {
        cv.fill_path(&path, surface(app));
        // Solid styles keep a fine edge, except where a docked notch's shoulders meet the screen.
        // Black stays as plain as the screen's bezel.
        if style != crate::config::NotchStyle::Docked && app.cfg.liquid.style != crate::glass::Style::Black {
            cv.ink = app.notch.glass.ink;
            cv.stroke_path(&path, C::WHITE.a(0.07), 1.0);
            cv.ink = None;
        }
    }
    if app.cfg.liquid.spotlight && app.notch.hovering {
        let (x, y) = app.notch.mouse;
        cv.fill_path_glow(&path, x, y, 1.3 * body.h.min(90.0), accent(app).a(0.24));
    }
    let music_visible = open < 0.5 || app.notch.shown_page() == Page::Music;
    if app.cfg.artwork_glow && app.media.is_some() && !raised && music_visible {
        if let Some(col) = app.art_color {
            // A soft halo centred behind the cover, closed or open.
            let gx = crate::anim::lerp(body.x + 22.0, body.x + 74.0, open);
            let gy = crate::anim::lerp(body.h * 0.5, 92.0, open);
            let radius = crate::anim::lerp(40.0, 190.0, open);
            cv.fill_path_glow(&path, gx, gy, radius, col.a(0.16));
        }
    }
    // Content sits well inside the rounded corners, so a rectangle clip is enough and far cheaper
    // than clipping to the outline.
    cv.push_clip_rect(body);
    hit(app, body, Hit::Body);
    cv.ink = app.notch.glass.ink;
    if app.notch.alert.is_some() {
        crate::alerts::draw(cv, app, body);
    } else if let Some((h, _)) = app.notch.hud.clone() {
        draw_hud(cv, app, body, &h);
    } else {
        let closed = (1.0 - open * 2.4).clamp(0.0, 1.0);
        if closed > 0.01 && body.h > 12.0 {
            cv.push_opacity(closed);
            let keep = app.notch.hits.len();
            draw_closed(cv, app, body);
            if open > 0.3 {
                app.notch.hits.truncate(keep);
            }
            cv.pop();
        }
        if open > 0.2 {
            cv.push_opacity(((open - 0.2) / 0.8).clamp(0.0, 1.0));
            draw_expanded(cv, app, body);
            cv.pop();
        }
    }
    // Tooltips and notices bring their own backgrounds, so they keep their own colours.
    cv.ink = None;
    draw_tooltip(cv, app, body);
    cv.pop();
    // Notices temporarily take the outside lyric slot, independent of lyric visibility.
    if let Some((text, since)) = app.notch.notice.as_ref() {
        let a = (1.0 - (since.elapsed().as_secs_f32() - 1.1).max(0.0) / 0.4).clamp(0.0, 1.0);
        let (w, h) = notice_size(app).unwrap();
        let r = R::new(body.cx() - w / 2.0, body.bottom() + 8.0, w, h);
        cv.fill_rrect(r, 12.0, accent(app).a(a));
        cv.text(text, r, 12.0, 600, readable_on(accent(app)).a(a), Align::Center);
    } else {
        draw_pill(cv, app, body);
    }
}

/// The outside notice must fit the layered window even with lyrics Off or inside-only.
pub(crate) fn notice_size(app: &App) -> Option<(f32, f32)> {
    app.notch.notice.as_ref().map(|(text, _)| {
        ((app.gfx.text_width(text, 12.0, 600) + 28.0).min(crate::lyric_style::MAX_LINE_W), 24.0)
    })
}

/// The hint for the button under the pointer, fading in just above it and sliding between buttons.
fn draw_tooltip(cv: &mut Canvas, app: &App, body: R) {
    let n = &app.notch;
    let a = n.tip_alpha.value.clamp(0.0, 1.0);
    if a < 0.01 || n.tip_text.is_empty() {
        return;
    }
    let (w, h) = (app.gfx.text_width(&n.tip_text, 11.5, 600) + 22.0, 24.0);
    let x = (n.tip_x.value - w / 2.0).clamp(body.x + 8.0, (body.right() - 8.0 - w).max(body.x + 8.0));
    // It drifts a few pixels toward its resting place as it fades in.
    let rise = (1.0 - a) * 5.0;
    let y = if n.tip_below { n.tip_y.value - rise } else { n.tip_y.value - h + rise };
    let r = R::new(x, y, w, h);
    cv.push_opacity(a);
    cv.fill_rrect(r, 8.0, C(0.2, 0.21, 0.25, 1.0));
    cv.stroke_rrect(r, 8.0, C::WHITE.a(0.1), 1.0);
    cv.text(&n.tip_text, r, 11.5, 600, C::WHITE, Align::Center);
    cv.pop();
}

// ------------------------------------------------------------------ closed states

fn draw_closed(cv: &mut Canvas, app: &mut App, body: R) {
    let cy = body.h / 2.0;
    let accent = accent(app);
    app.notch.marquee = false;
    if notch::mascot_visible(app) || notch::sui_reacting(app) {
        let body_color = C::hex(0xEAF6FF).mix(accent, 0.25);
        app.notch.mascot.draw(cv, body.cx(), cy - 1.0, 19.0, body_color);
        return;
    }
    if let Some(playing) = app.media.as_ref().map(|m| m.info.playing) {
        let art = R::new(body.x + 12.0, cy - 10.0, 20.0, 20.0);
        pages::draw_art(cv, app, art, 5.0);
        let color = app.art_color.unwrap_or(accent);
        let ex = body.right() - 30.0;
        if playing && app.cfg.equalizer {
            let t = app.notch.eq_phase;
            for i in 0..4 {
                let f = [5.3f32, 7.1, 4.4, 6.2][i];
                let h = 4.0 + 10.0 * (0.5 + 0.5 * (t * f + i as f32 * 1.7).sin()).powf(1.4);
                let x = ex + i as f32 * 4.6;
                cv.fill_rrect(R::new(x, cy - h / 2.0, 2.6, h), 1.3, color);
            }
        } else {
            cv.glyph(if playing { icon::PLAY } else { icon::PAUSE }, ex + 7.0, cy, 10.0, DIM);
        }
        // A title goes round from its start whenever it changes or the music starts again.
        let title = app.media.as_ref().map(|m| m.info.title.clone()).unwrap_or_default();
        if !playing || app.notch.title_shown != title {
            app.notch.title_shown = title;
            app.notch.title_since = std::time::Instant::now();
        }
        let track = R::new(art.right() + 10.0, 0.0, ex - 12.0 - (art.right() + 10.0), body.h);
        app.notch.marquee = closed_track(cv, app, track);
        return;
    }
    if app.pomo.is_running() {
        let d = app.durations();
        let left = app.pomo.remaining(app.now_ms());
        let frac = 1.0 - left as f32 / app.pomo.length(&d).max(1) as f32;
        if notch::sui_napping(app) {
            // Sui naps through the long break beside the countdown.
            let body_color = C::hex(0xEAF6FF).mix(accent, 0.25);
            app.notch.mascot.draw_dozing(cv, app.started.elapsed().as_secs_f32(), body.x + 24.0, cy - 1.0, 16.0, body_color);
            cv.text(&fmt_ms(left + 999), R::new(body.right() - 80.0, 0.0, 64.0, body.h), 13.0, 650, C::WHITE, Align::Right);
        } else {
            closed_clock(cv, body, cy, Some(frac), phase_color(app, app.pomo.phase), &fmt_ms(left + 999));
        }
        return;
    }
    if app.timer.is_running() {
        let left = app.timer.remaining(app.now_ms());
        let frac = 1.0 - left as f32 / app.timer.length_ms.max(1) as f32;
        closed_clock(cv, body, cy, Some(frac), accent, &fmt_ms(left + 999));
        return;
    }
    if app.stopwatch.is_running() {
        let ms = app.stopwatch.elapsed(app.now_ms());
        closed_clock(cv, body, cy, None, accent, &fmt_ms(ms));
        return;
    }
    let now = chrono::Local::now();
    let time = crate::sys::format_time(&now, app.cfg.clock_format);
    cv.display(&time, R::new(body.x, 0.0, body.w, body.h), 13.5, 650, C::WHITE, Align::Center);
}

/// The song title in the closed notch, then the artist in the space that's left. With the In the notch
/// lyric style, the current lyric line fades in over the title while there is one. Returns whether the
/// title or the line is scrolling, and so needs a steady stream of frames.
fn closed_track(cv: &mut Canvas, app: &App, r: R) -> bool {
    let look = app.cfg.lyric_look();
    let lyric = look.in_notch()
        .then(|| app.notch.pill_line.and_then(|i| app.lyrics.get(i).map(|l| (i, l.text.clone()))))
        .flatten();
    let shown = if lyric.is_some() { app.notch.pill_alpha.value.clamp(0.0, 1.0) } else { 0.0 };
    let mut moving = false;
    if shown < 0.99 {
        cv.push_opacity(1.0 - shown);
        moving |= title_and_artist(cv, app, r);
        cv.pop();
    }
    if let (Some((i, text)), true) = (lyric, shown > 0.01 && r.w >= 24.0) {
        let second = if app.has_second_line() { app.second_line(i) } else { None };
        let frame = lyric_frame(app, look, &text, second.as_deref(), i);
        cv.push_opacity(shown * paused_dim(app));
        moving |= crate::lyric_draw::draw_in_notch(cv, r, &frame);
        cv.pop();
    }
    moving
}

/// Opacity of the lyric line: dimmed while the music is paused and the line is kept on show.
fn paused_dim(app: &App) -> f32 {
    if app.media.as_ref().is_some_and(|m| m.info.playing) {
        1.0
    } else {
        0.55
    }
}

/// Everything the lyric drawing needs to know about line `i` of the song on screen.
fn lyric_frame<'a>(app: &App, look: crate::lyric_style::Look, text: &'a str, second: Option<&'a str>, i: usize) -> crate::lyric_draw::Frame<'a> {
    crate::lyric_draw::Frame {
        text,
        second,
        look,
        fade: app.notch.line_fade.value,
        fill: if look.words {
            crate::lyric_draw::Fill::Chars(app.sung_chars(i))
        } else {
            crate::lyric_draw::Fill::Even(crate::lyric_style::progress(&app.lyrics, i, app.lyric_pos().unwrap_or(0)))
        },
        secs: app.notch.line_since.elapsed().as_secs_f32(),
        sung_s: crate::lyric_style::sing_ms(&app.lyrics, i) as f32 / 1000.0,
        art: app.art_color,
        accent: accent(app),
        surface: C::BLACK,
        ink: app.notch.glass.ink,
    }
}

/// The song title, and the artist after it when there is room. A title too wide for the notch goes
/// round while the music plays. Returns whether it is moving.
fn title_and_artist(cv: &mut Canvas, app: &App, r: R) -> bool {
    let Some(info) = app.media.as_ref().map(|m| &m.info) else { return false };
    if r.w < 24.0 {
        return false;
    }
    let (title, artist) = if info.title.trim().is_empty() { (info.artist.as_str(), "") } else { (info.title.as_str(), info.artist.as_str()) };
    let secs = info.playing.then(|| app.notch.title_since.elapsed().as_secs_f32());
    let moving = crate::lyric_draw::draw_marquee(cv, r, title, 12.5, 600, C::WHITE, secs);
    let title_w = app.gfx.text_width(title, 12.5, 600).min(r.w);
    let rest = r.w - title_w - 8.0;
    if !artist.is_empty() && rest > 40.0 {
        cv.text(artist, R::new(r.x + title_w + 8.0, r.y, rest, r.h), 12.0, 500, DIM, Align::Left);
    }
    moving
}

/// A small progress ring (or a stopwatch glyph without progress) and the time, in the closed notch.
fn closed_clock(cv: &Canvas, body: R, cy: f32, frac: Option<f32>, color: C, time: &str) {
    let x = body.x + 22.0;
    match frac {
        Some(f) => {
            cv.stroke_circle(x, cy, 7.5, C::WHITE.a(0.16), 2.4);
            cv.arc(x, cy, 7.5, 0.0, f * std::f32::consts::TAU, color, 2.4);
        }
        None => cv.glyph(icon::TIMER, x, cy, 12.0, color),
    }
    cv.text(time, R::new(body.right() - 80.0, 0.0, 64.0, body.h), 13.0, 650, C::WHITE, Align::Right);
}

pub fn phase_color(app: &App, phase: Phase) -> C {
    match phase {
        Phase::Focus => C::hex(0xFF6B5A),
        Phase::ShortBreak => accent(app),
        Phase::LongBreak => C::hex(0x34C759),
    }
}

// ------------------------------------------------------------------ HUD

fn draw_hud(cv: &mut Canvas, app: &mut App, body: R, hud: &Hud) {
    let wide = app.cfg.hud_style == 1;
    let cy = body.h / 2.0;
    let ix = body.x + if wide { 26.0 } else { 22.0 };
    let accent = accent(app);
    let label_r = R::new(ix + 18.0, 0.0, body.w * 0.48, body.h);
    let right_r = R::new(body.right() - 128.0, 0.0, 108.0, body.h);
    let bar_r = R::new(body.right() - 124.0, cy - 2.5, 100.0, 5.0);
    let size = if wide { 13.0 } else { 12.5 };
    match hud {
        Hud::Volume { level, muted } => {
            let g = if *muted || *level <= 0.001 { icon::MUTE } else { icon::VOLUME };
            cv.glyph(g, ix, cy, 14.0, C::WHITE);
            if wide {
                cv.text("Volume", label_r, size, 600, C::WHITE, Align::Left);
            }
            let r = if wide { bar_r } else { R::new(ix + 22.0, cy - 2.5, body.w - 100.0, 5.0) };
            bar(cv, r, if *muted { 0.0 } else { *level }, if *muted { DIM } else { C::WHITE });
            let pct = if *muted { "Muted".to_string() } else { format!("{}", (level * 100.0).round() as u32) };
            cv.text(&pct, R::new(body.right() - 58.0, 0.0, 42.0, body.h), 12.0, 600, DIM, Align::Right);
        }
        Hud::Brightness(v) => {
            cv.glyph(icon::BRIGHTNESS, ix, cy, 14.0, C::WHITE);
            if wide {
                cv.text("Brightness", label_r, size, 600, C::WHITE, Align::Left);
            }
            let r = if wide { bar_r } else { R::new(ix + 22.0, cy - 2.5, body.w - 100.0, 5.0) };
            bar(cv, r, *v as f32 / 100.0, C::hex(0xFFD54A));
            cv.text(&format!("{v}"), R::new(body.right() - 58.0, 0.0, 42.0, body.h), 12.0, 600, DIM, Align::Right);
        }
        Hud::Caps(on) => {
            cv.glyph(icon::UP, ix, cy, 13.0, if *on { accent } else { DIM });
            cv.text(if *on { "Caps Lock on" } else { "Caps Lock off" }, label_r, size, 600, C::WHITE, Align::Left);
            cv.fill_circle(body.right() - 26.0, cy, 4.0, if *on { accent } else { SUBTLE });
        }
        Hud::Language { short, name } => {
            cv.glyph(icon::KEYBOARD, ix, cy, 14.0, C::WHITE);
            cv.text(if name.is_empty() { "Keyboard language" } else { name }, R::new(ix + 18.0, 0.0, body.w - 110.0, body.h), size, 600, C::WHITE, Align::Left);
            let w = app.gfx.text_width(short, 11.5, 700) + 14.0;
            let b = R::new(body.right() - 18.0 - w, cy - 10.0, w, 20.0);
            cv.fill_rrect(b, 6.0, accent);
            cv.text(short, b, 11.5, 700, readable_on(accent), Align::Center);
        }
        Hud::Battery { percent, charging } => {
            battery_icon(cv, ix, cy, *percent, *charging, accent);
            let label = if *charging { "Charging" } else { "On battery" };
            cv.text(label, R::new(ix + 22.0, 0.0, body.w * 0.5, body.h), size, 600, C::WHITE, Align::Left);
            let col = if *charging { C::hex(0x34C759) } else if *percent <= 20 { C::hex(0xFF6B5A) } else { DIM };
            cv.text(&format!("{percent}%"), right_r, 12.5, 650, col, Align::Right);
        }
        Hud::Wifi { connected, name } => {
            cv.glyph(if *connected { icon::WIFI } else { icon::WIFI_OFF }, ix, cy, 14.0, if *connected { C::WHITE } else { C::hex(0xFF6B5A) });
            cv.text(if *connected { "Connected" } else { "No internet" }, label_r, size, 600, C::WHITE, Align::Left);
            cv.text(name, right_r, 12.0, 500, DIM, Align::Right);
        }
        Hud::Headphones { name, connected } => {
            cv.glyph(icon::HEADPHONE, ix, cy, 14.0, if *connected { accent } else { DIM });
            cv.text(name, R::new(ix + 20.0, 0.0, body.w - 130.0, body.h), size, 600, C::WHITE, Align::Left);
            cv.text(if *connected { "Connected" } else { "Disconnected" }, right_r, 12.0, 500, DIM, Align::Right);
        }
        Hud::Clipboard { image, preview } => {
            cv.glyph(if *image { icon::IMAGE } else { icon::CLIPBOARD }, ix, cy, 13.0, accent);
            let label = if *image { "Image copied" } else { "Copied" };
            let lw = app.gfx.text_width(label, size, 600) + 12.0;
            cv.text(label, R::new(ix + 18.0, 0.0, lw, body.h), size, 600, C::WHITE, Align::Left);
            let px = ix + 18.0 + lw;
            cv.text(preview, R::new(px, 0.0, body.right() - 18.0 - px, body.h), 12.0, 500, DIM, Align::Left);
        }
    }
}

pub fn battery_icon(cv: &Canvas, cx: f32, cy: f32, percent: u8, charging: bool, accent: C) {
    let r = R::centered(cx - 1.0, cy, 20.0, 10.0);
    cv.stroke_rrect(r, 3.0, C::WHITE.a(0.8), 1.2);
    cv.fill_rrect(R::new(r.right() + 0.8, cy - 2.0, 1.8, 4.0), 0.9, C::WHITE.a(0.8));
    let col = if charging { C::hex(0x34C759) } else if percent <= 20 { C::hex(0xFF6B5A) } else { accent.mix(C::WHITE, 0.6) };
    let inner = r.inset(2.0, 2.0);
    cv.fill_rrect(R::new(inner.x, inner.y, (inner.w * percent as f32 / 100.0).max(1.5), inner.h), 1.5, col);
}

// ------------------------------------------------------------------ lyrics pill

/// Where the lyric line under the notch goes, and how far it has faded in; None while it is not shown.
fn pill_place(app: &App, body: R) -> Option<(R, f32)> {
    let a = app.notch.pill_alpha.value.clamp(0.0, 1.0);
    let look = app.cfg.lyric_look();
    if a < 0.01 || !look.below_notch() || app.notch.notice.is_some() || app.notch.pill_line.is_none() {
        return None;
    }
    let h = app.notch.pill_h.value.max(look.one_line_height());
    let w = app.notch.pill_w.value.max(40.0);
    Some((R::centered(body.cx(), body.bottom() + 8.0 + h / 2.0 - (1.0 - a) * 8.0, w, h), a))
}

/// The lyric pill is a second glass capsule when the notch is glass and the pill is not tinted.
fn pill_is_glass(app: &App) -> bool {
    let look = app.cfg.lyric_look();
    app.notch.glass.active(&app.cfg.liquid) && look.has_pill() && look.backdrop != crate::lyric_style::Backdrop::Tint
}

/// Draws the glass behind the notch and its lyric pill, and picks the text colour for this frame.
/// False when the notch is to be filled solid.
fn prepare_glass(cv: &mut Canvas, app: &mut App, body: R, radius: f32, shade: f32) -> bool {
    use crate::glass::host::{self, Capsule};
    cv.ink = None;
    let pill = pill_place(app, body).filter(|_| pill_is_glass(app)).map(|(r, a)| {
        // It swells out of a short capsule at its centre.
        let (w, h) = (crate::anim::lerp(r.h, r.w, a), r.h * (0.5 + 0.5 * a));
        (Capsule { rect: R::centered(r.cx(), r.cy(), w, h), radius: (h / 2.0).min(16.0) }, a)
    });
    let scale = app.notch.scale;
    let (w, h) = ((app.notch.win.0 * scale).ceil() as i32, (app.notch.win.1 * scale).ceil() as i32);
    host::prepare(app, Capsule { rect: body, radius }, pill, shade, w, h);
    let gap = app.notch.gap.value.max(0.0);
    app.notch.glass.paint(cv, gap, scale)
}

/// The current lyric line under the closed notch, in the chosen style (see `lyric_style`).
fn draw_pill(cv: &mut Canvas, app: &mut App, body: R) {
    let Some((r, a)) = pill_place(app, body) else { return };
    let look = app.cfg.lyric_look();
    let Some(i) = app.notch.pill_line else { return };
    let Some(line) = app.lyrics.get(i).map(|l| l.text.clone()) else { return };
    let second = if app.has_second_line() { app.second_line(i) } else { None };
    let mut frame = lyric_frame(app, look, &line, second.as_deref(), i);
    if pill_is_glass(app) {
        frame.surface = C::CLEAR;
    } else {
        // A solid pill keeps light text, unless it takes the White style's colour.
        let white = app.cfg.liquid.style == crate::glass::Style::White;
        frame.ink = app.notch.glass.ink.filter(|_| white && look.has_pill() && look.backdrop != crate::lyric_style::Backdrop::Tint);
        if frame.ink.is_some() {
            frame.surface = surface(app);
        }
    }
    cv.ink = frame.ink;
    cv.push_opacity(a * paused_dim(app));
    crate::lyric_draw::draw_under(cv, r, &frame);
    cv.pop();
    cv.ink = None;
}

// ------------------------------------------------------------------ expanded

fn draw_expanded(cv: &mut Canvas, app: &mut App, body: R) {
    let pages = notch::visible_pages(app);
    let page = app.notch.shown_page();
    draw_page_bar(cv, app, body, &pages, page);
    let pos = app.notch.page_pos.value;
    for (i, p) in pages.iter().enumerate() {
        let d = i as f32 - pos;
        if d.abs() >= 1.0 && *p != page {
            continue;
        }
        // While something is dragged over the notch, only the Shelf's drop zone shows, in place.
        if app.notch.drag_over && *p != page {
            continue;
        }
        let d = if app.notch.drag_over { 0.0 } else { d };
        let alpha = (1.0 - d.abs() * 1.4).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }
        let area = R::new(body.x + 24.0 + d * 70.0, 40.0, body.w - 48.0, body.h - 40.0 - 18.0);
        let keep = app.notch.hits.len();
        cv.push_opacity(alpha);
        match p {
            Page::Music => pages::music(cv, app, area),
            Page::Timer => pages::timer(cv, app, area),
            Page::Water => pages::water(cv, app, area),
            Page::Shelf => pages::shelf(cv, app, area),
            Page::Clipboard => pages::clipboard(cv, app, area),
            Page::Todo => pages::todo(cv, app, area),
            Page::Calendar => pages::calendar(cv, app, area),
            Page::Stats => pages::stats(cv, app, area),
            Page::Updates => pages::updates(cv, app, area),
        }
        cv.pop();
        if d.abs() > 0.45 {
            app.notch.hits.truncate(keep);
        }
    }
}

fn draw_page_bar(cv: &mut Canvas, app: &mut App, body: R, pages: &[Page], current: Page) {
    let cy = 19.0;
    let (mx, my) = app.notch.mouse;
    let bar_hover = app.notch.hovering && my < 34.0 && (mx - body.cx()).abs() < 140.0;
    let accent = accent(app);
    let n = pages.len() as f32;
    let spacing = if bar_hover { 30.0 } else { 13.0 };
    let x0 = body.cx() - spacing * (n - 1.0) / 2.0;
    for (i, p) in pages.iter().enumerate() {
        let x = x0 + i as f32 * spacing;
        let active = *p == current;
        hit(app, R::centered(x, cy, spacing.max(22.0), 26.0), Hit::PageDot(*p));
        if bar_hover {
            if active {
                cv.fill_circle(x, cy, 12.0, accent.a(0.22));
            } else if hovered(app, Hit::PageDot(*p)) {
                cv.fill_circle(x, cy, 12.0, FAINT);
            }
            let col = if active { accent } else { DIM };
            if *p == Page::Water {
                crate::pages::water_icon(cv, x, cy, 13.0, col);
            } else {
                cv.glyph(p.icon(), x, cy, 12.0, col);
            }
        } else if active {
            cv.fill_rrect(R::centered(x, cy, 14.0, 5.0), 2.5, accent);
        } else {
            cv.fill_circle(x, cy, 2.5, C::WHITE.a(0.35));
            if *p == Page::Updates {
                cv.stroke_circle(x, cy, 5.0, accent, 1.5);
            }
        }
    }
    cv.text(current.label(), R::new(body.x + 26.0, cy - 9.0, 120.0, 18.0), 12.0, 650, DIM, Align::Left);
    icon_button(cv, app, body.right() - 30.0, cy, 11.0, icon::SETTINGS, Hit::Settings, DIM);
}

pub fn draw_field(cv: &Canvas, app: &App, r: R, field: &TextField, placeholder: &str) {
    cv.fill_rrect(r, 9.0, C::WHITE.a(0.1));
    cv.stroke_rrect(r, 9.0, accent(app).a(0.7), 1.2);
    let inner = r.inset(12.0, 0.0);
    if field.text.is_empty() {
        cv.text(placeholder, inner, 12.5, 500, C::WHITE.a(0.35), Align::Left);
    }
    let before: String = field.text.chars().take(field.caret).collect();
    let caret_x = app.gfx.text_width(&before, 12.5, 500);
    let shift = (caret_x - inner.w + 6.0).max(0.0);
    if field.target == EditTarget::ReminderTime && app.notch.time_select_all {
        let width = app.gfx.text_width(&field.text, 12.5, 500).min(inner.w);
        cv.fill_rrect(R::new(inner.x, r.cy() - 9.0, width, 18.0), 2.0, accent(app).a(0.35));
    }
    cv.text(&field.text, R::new(inner.x - shift, inner.y, inner.w + shift, inner.h), 12.5, 500, C::WHITE, Align::Left);
    let blink = (app.started.elapsed().as_millis() / 530) % 2 == 0;
    if blink {
        let x = inner.x + caret_x - shift;
        cv.line(x, r.cy() - 7.0, x, r.cy() + 7.0, accent(app), 1.4);
    }
}

// ------------------------------------------------------------------ geometry queries for input

pub fn seek_bar_rect(app: &App) -> Option<R> {
    app.notch.hits.iter().find(|(_, h)| *h == Hit::Seek).map(|(r, _)| r.inset(0.0, 6.0))
}

pub fn volume_bar_rect(app: &App) -> Option<R> {
    app.notch.hits.iter().rev().find(|(_, h)| *h == Hit::VolumeBar).map(|(r, _)| volume_track(*r))
}

#[derive(Clone, Copy)]
pub(crate) struct VolumeLayout {
    pub hit: R,
    pub pill: R,
    pub track: R,
}

/// Fit beside the volume icon only when it clears the transport controls; otherwise open upward.
pub(crate) fn volume_layout(x: f32, cy: f32, available: f32, lyrics_open: bool) -> VolumeLayout {
    let (hit, pill) = if !lyrics_open && available >= 132.0 {
        (R::new(x - 126.0, cy - 14.0, 126.0, 28.0), R::new(x - 126.0, cy - 14.0, 108.0, 28.0))
    } else {
        (R::new(x - 14.0, cy - 86.0, 28.0, 82.0), R::new(x - 14.0, cy - 86.0, 28.0, 72.0))
    };
    VolumeLayout { hit, pill, track: volume_track(hit) }
}

fn volume_track(hit: R) -> R {
    if hit.w > hit.h { R::new(hit.x + 12.0, hit.cy() - 2.5, hit.w - 42.0, 5.0) }
    else { R::new(hit.cx() - 2.5, hit.y + 10.0, 5.0, hit.h - 30.0) }
}

pub(crate) fn volume_fraction(track: R, x: f32, y: f32) -> f32 {
    if track.w > track.h { ((x - track.x) / track.w).clamp(0.0, 1.0) }
    else { (1.0 - (y - track.y) / track.h).clamp(0.0, 1.0) }
}

pub fn todo_overflow(app: &App) -> f32 {
    let rows = pages::visible_todos(app).len() as f32;
    let (_, h) = Page::Todo.size(false);
    let header = if app.notch.task_day.is_some() { 28.0 } else { 0.0 };
    let editing = app.notch.due_edit.is_some() || app.notch.field.as_ref()
        .is_some_and(|f| matches!(f.target, EditTarget::NewTask | EditTarget::ReminderTime));
    let bottom = if app.notch.task_error.is_some() { 96.0 } else if editing { 72.0 } else { 36.0 };
    let list_h = (h - 40.0 - 18.0 - header - 26.0 - bottom).max(0.0);
    (rows * pages::TODO_ROW - list_h).max(0.0)
}

pub fn shelf_overflow(app: &App) -> f32 {
    let (w, _) = Page::Shelf.size(false);
    let total = app.shelf.items.len() as f32 * (pages::TILE_W + 10.0);
    (total - (w - 48.0)).max(0.0)
}

pub fn clip_overflow(app: &App) -> f32 {
    let (w, _) = Page::Clipboard.size(false);
    let total = app.clips.items.len() as f32 * (pages::TILE_W + 10.0);
    (total - (w - 48.0)).max(0.0)
}

// ------------------------------------------------------------------ clicks

/// Direct selection and the quick cycle share persistence and loaded-lyrics behavior.
pub fn select_lyrics_mode(app: &mut App, mode: crate::lyric_style::LyricsMode) {
    use crate::lyric_style::LyricsMode;
    let mut cfg = app.cfg.clone();
    cfg.lyrics_pill = mode != LyricsMode::Off;
    match mode {
        LyricsMode::Custom => {
            // The look as the user set it in Settings, whatever quick modes changed since.
            if let Some(look) = cfg.lyrics_custom {
                look.apply(&mut cfg);
            }
        }
        LyricsMode::Outside => cfg.lyrics_place = 0,
        LyricsMode::Inside => cfg.lyrics_place = 1,
        LyricsMode::Both => cfg.lyrics_place = 2,
        LyricsMode::Off => {}
    }
    cfg.lyrics_custom_mode = mode == LyricsMode::Custom;
    app.notch.lyrics_view = matches!(cfg.lyrics_place, 1 | 2) && cfg.lyrics_pill;
    app.notch.recent_view &= !app.notch.lyrics_view;
    app.set_config(cfg);
    crate::settings::refresh(app);
}

pub fn click(app: &mut App, h: Hit, (ctrl, shift): (bool, bool)) {
    let now = store::now();
    match h {
        Hit::Body | Hit::TodoRow(_) => {}
        Hit::PageDot(p) => notch::set_page(app, p),
        Hit::DebugUpdateNext => notch::debug::next_update(app),
        Hit::DebugUpdateClose => notch::debug::close_updates(app),
        Hit::UpdateAction if app.notch.update_preview.is_some() => {},
        Hit::UpdateAction => match app.update.clone() {
            crate::update::Status::Available(release) | crate::update::Status::InstallFailed { release, .. } => crate::update::download(release),
            crate::update::Status::Ready(download) => crate::update::install_ready(download),
            _ => {},
        },
        Hit::UpdateNotes => crate::sys::open_url(&format!("https://github.com/{}/releases", crate::update::REPO)),
        Hit::Settings => {
            notch::collapse(app);
            crate::app::defer(Deferred::OpenSettings(None));
        }
        Hit::Prev => media::command(Command::Previous),
        Hit::PlayPause => {
            if let Some(m) = app.media.as_mut() {
                let pos = m.position_ms();
                m.info.position_ms = pos;
                m.at = Instant::now();
                m.info.playing = !m.info.playing;
            }
            media::command(Command::PlayPause);
        }
        Hit::Next => media::command(Command::Next),
        Hit::Source => media::command(Command::NextSource),
        Hit::Seek | Hit::VolumeBar => {}
        Hit::LyricsToggle => {
            let mut cfg = app.cfg.clone();
            let mode = cfg.cycle_lyrics_mode();
            select_lyrics_mode(app, mode);
        }
        Hit::LyricsAlt => {
            // Steps through off, romaji and translation, skipping what this song doesn't have.
            let has = [true, !app.lyrics_romaji.is_empty(), !app.lyrics_translation.is_empty()];
            let mut c = app.cfg.clone();
            let mut next = c.lyrics_panel_alt;
            for _ in 0..has.len() {
                next = (next + 1) % has.len();
                if has[next] {
                    break;
                }
            }
            c.lyrics_panel_alt = next;
            app.set_config(c);
        }
        Hit::RecentToggle => {
            app.notch.recent_view = !app.notch.recent_view;
            app.notch.lyrics_view &= !app.notch.recent_view;
        }
        Hit::Recent(i) => {
            if let Some(p) = app.recent.items.get(i) {
                let text = if p.artist.is_empty() { p.title.clone() } else { format!("{} - {}", p.artist, p.title) };
                if crate::sys::copy_text(app.notch.hwnd, &text) {
                    notch::notice(app, "Copied");
                }
            }
        }
        Hit::LyricsEarlier | Hit::LyricsLater => {
            if let Some(key) = app.media.as_ref().map(|m| m.info.track_key()) {
                let step = if h == Hit::LyricsLater { crate::lyrics::SHIFT_STEP_MS } else { -crate::lyrics::SHIFT_STEP_MS };
                app.shifts.nudge(key, step);
                app.save_shifts();
            }
        }
        Hit::LyricsRetry => {
            crate::lyric_filter::request(app, true, false);
        }
        Hit::LyricsWrong => {
            if crate::lyric_filter::reject(app) {
                notch::notice(app, "Looking for other lyrics");
            }
        }
        Hit::LyricsKeep => {
            let text = match crate::lyric_filter::toggle_keep(app) {
                Some(true) => "Keeping these lyrics for this song",
                Some(false) => "No longer keeping these lyrics",
                None => "These lyrics can't be kept",
            };
            notch::notice(app, text);
        }
        Hit::FocusMode(_)
        | Hit::TimerPreset(_)
        | Hit::TimerStep(_)
        | Hit::TimerToggle
        | Hit::TimerReset
        | Hit::WatchToggle
        | Hit::WatchLap
        | Hit::WatchReset => pages::focus::click(app, h),
        Hit::Volume => {
            if let Some(a) = app.audio.as_ref() {
                a.toggle_mute();
            }
        }
        Hit::LyricLine(ms) => {
            media::command(Command::Seek(ms));
            if let Some(m) = app.media.as_mut() {
                m.info.position_ms = ms;
                m.at = Instant::now();
            }
        }
        Hit::PomoToggle => {
            let (n, d) = (app.now_ms(), app.durations());
            app.pomo.toggle(n, &d);
            notch::schedule(app);
        }
        Hit::PomoReset => {
            // On a previewed phase this button reads "Back" and leaves the timer alone.
            if app.pomo.preview().is_some() {
                app.pomo.back();
            } else {
                let d = app.durations();
                app.pomo.reset(&d);
            }
            notch::schedule(app);
        }
        Hit::PomoSkip => {
            let (n, d) = (app.now_ms(), app.durations());
            let running = app.pomo.is_running();
            app.pomo.advance(n, &d, running);
            notch::schedule(app);
        }
        Hit::PomoPhase(i) => {
            let d = app.durations();
            let phase = [Phase::Focus, Phase::ShortBreak, Phase::LongBreak][i as usize % 3];
            app.pomo.select(phase, &d);
            notch::schedule(app);
        }
        Hit::Drink => drink(app, now),
        Hit::WaterUndo => {
            if app.water.undo_today(now) {
                app.save_water();
                notch::schedule(app);
            }
        }
        Hit::ShelfItem(i) => shelf_click(app, i, ctrl, shift),
        Hit::ClipItem(i) => {
            if let Some(clip) = app.clips.items.get(i).cloned() {
                if crate::clips::copy_back(app.notch.hwnd, &clip) {
                    notch::notice(app, "Copied");
                }
            }
        }
        Hit::ClipClear => {
            app.clips.clear();
            app.notch.bitmaps.clear();
            app.notch.clip_scroll.snap(0.0);
        }
        Hit::ShelfSelect => {
            app.notch.shelf_selecting = !app.notch.shelf_selecting;
            app.notch.shelf_sel.clear();
        }
        Hit::ShelfRemove => {
            let sel: Vec<usize> = app.notch.shelf_sel.iter().copied().collect();
            app.shelf.remove_indices(&sel);
            app.notch.shelf_sel.clear();
            app.notch.shelf_selecting = false;
            app.notch.bitmaps.clear();
            app.save_shelf();
        }
        Hit::ShelfClear => {
            if !app.shelf.items.is_empty() {
                app.notch.shelf_clear.set(0.0);
            }
        }
        Hit::TodoCheck(id) => {
            app.toggle_task(id, now);
            notch::schedule(app);
        }
        Hit::TodoTitle(id) => {
            if let Some(t) = app.todos.get(id) {
                let text = t.title.clone();
                let caret = text.chars().count();
                notch::cancel_time_edit(app);
                if app.notch.field.as_ref().is_some_and(|f| f.target == EditTarget::NewTask) {
                    notch::stash_task_draft(app);
                } else if app.notch.field.is_some() {
                    notch::commit_field(app);
                }
                app.notch.field = Some(TextField { target: EditTarget::Rename(id), text, caret });
            }
        }
        Hit::TodoColor(id) => {
            app.todos.cycle_color(id);
            app.save_todos();
        }
        Hit::TodoDue(id) => {
            notch::cancel_time_edit(app);
            app.notch.due_edit = if app.notch.due_edit == Some(id) { None } else { Some(id) };
        }
        Hit::TodoDelete(id) => {
            app.todos.remove(id);
            if app.notch.due_edit == Some(id) {
                notch::cancel_time_edit(app);
                app.notch.due_edit = None;
            }
            app.save_todos();
            notch::schedule(app);
        }
        Hit::TodoAdd | Hit::TodoField => {
            if app.notch.field.as_ref().is_some_and(|f| f.target == EditTarget::ReminderTime) {
                notch::commit_field(app);
                if app.notch.field.as_ref().is_some_and(|f| f.target == EditTarget::ReminderTime) {
                    return;
                }
            }
            if !matches!(app.notch.field.as_ref().map(|f| &f.target), Some(EditTarget::NewTask)) {
                if app.notch.field.is_some() {
                    notch::commit_field(app);
                }
                notch::begin_task_day(app, app.notch.task_day);
            } else if h == Hit::TodoAdd {
                notch::commit_field(app);
            }
            app.notch.due_edit = None;
        }
        Hit::NewColor => app.notch.new_color = (app.notch.new_color + 1) % store::TODO_COLORS.len(),
        Hit::DueChip(k) => apply_due(app, quick_due(k, now)),
        Hit::DueStep(dir) => {
            notch::cancel_time_edit(app);
            if let Some(day) = reminder_day(app) {
                let candidate = current_due(app).ok_or("Enable a reminder first").and_then(|current| {
                    use chrono::Timelike;
                    let time = store::local(current);
                    let minutes = time.hour() as i32 * 60 + time.minute() as i32 + dir as i32 * 15;
                    if !(0..1440).contains(&minutes) {
                        return Err("The reminder must stay on the selected day");
                    }
                    notch::reminder_at(day, minutes as u32 / 60, minutes as u32 % 60, now)
                });
                match candidate {
                    Ok(due) => apply_due(app, Some(due)),
                    Err(error) => app.notch.task_error = Some(error.into()),
                }
            } else {
                let current = current_due(app).unwrap_or_else(|| round_up(now, 15));
                apply_due(app, Some(current + dir as i64 * 15 * 60));
            }
        }
        Hit::DueClear => {
            notch::cancel_time_edit(app);
            apply_due(app, None);
        }
        Hit::DueEnable => {
            let day = reminder_day(app).unwrap_or_else(|| store::day_of(now));
            match notch::default_reminder(day, now) {
                Ok(due) => apply_due(app, Some(due)),
                Err(error) => app.notch.task_error = Some(error.into()),
            }
        }
        Hit::DueTime => {
            if app.notch.field.as_ref().is_some_and(|f| f.target == EditTarget::ReminderTime) {
                notch::commit_field(app);
            } else {
                let time = current_due(app).map(store::local);
                let text = time.map(|time| crate::sys::format_time(&time, app.cfg.clock_format)).unwrap_or_default();
                let caret = text.chars().count();
                app.notch.time_return = app.notch.field.take();
                app.notch.field = Some(TextField { target: EditTarget::ReminderTime, text, caret });
                app.notch.time_select_all = true;
                app.notch.task_error = None;
            }
        }
        Hit::TodoCalendar => {
            if let Some(day) = app.notch.task_day {
                use chrono::Datelike;
                app.notch.cal_sel = day;
                app.notch.cal_month = (day.year(), day.month());
            }
            notch::set_page(app, Page::Calendar);
        }
        Hit::TodoAll => notch::begin_task_day(app, None),
        Hit::TodoDayStep(dir) => {
            if let Some(day) = app.notch.task_day.and_then(|day| day.checked_add_signed(chrono::Duration::days(dir as i64))) {
                notch::begin_task_day(app, Some(day));
            }
        }
        Hit::ShowDone => {
            let mut c = app.cfg.clone();
            c.todo_show_done = !c.todo_show_done;
            app.set_config(c);
        }
        Hit::CalPrev | Hit::CalNext => {
            let (y, m) = app.notch.cal_month;
            app.notch.cal_month = if h == Hit::CalPrev {
                if m == 1 { (y - 1, 12) } else { (y, m - 1) }
            } else if m == 12 {
                (y + 1, 1)
            } else {
                (y, m + 1)
            };
        }
        Hit::CalToday => {
            use chrono::Datelike;
            let t = notch::today();
            app.notch.cal_month = (t.year(), t.month());
            app.notch.cal_sel = t;
        }
        Hit::CalDay(d) => app.notch.cal_sel = d,
        Hit::CalAdd => {
            let day = app.notch.cal_sel;
            notch::set_page(app, Page::Todo);
            notch::begin_task_day(app, Some(day));
        }
        Hit::AlertPrimary => crate::alerts::action(app, true),
        Hit::AlertSecondary => crate::alerts::action(app, false),
        Hit::AlertClose => { app.notch.alert = None; crate::sound::stop(); },
    }
    notch::request_frame(app);
}

pub fn drink(app: &mut App, now: i64) {
    let before = app.water.today(now);
    app.water.drink(now, app.cfg.glass_ml);
    app.save_water();
    app.notch.water_fill.kick(-1.2);
    if before < app.cfg.goal_ml && app.water.today(now) >= app.cfg.goal_ml {
        notch::notice(app, "Daily goal reached");
        notch::cheer(app);
    }
    notch::schedule(app);
}

fn shelf_click(app: &mut App, i: usize, ctrl: bool, shift: bool) {
    let n = &mut app.notch;
    if shift {
        let a = n.shelf_anchor.unwrap_or(i);
        let (lo, hi) = (a.min(i), a.max(i));
        n.shelf_sel = (lo..=hi).collect();
        return;
    }
    if ctrl || n.shelf_selecting {
        if !n.shelf_sel.remove(&i) {
            n.shelf_sel.insert(i);
        }
        n.shelf_anchor = Some(i);
        return;
    }
    n.shelf_anchor = Some(i);
    match app.shelf.items.get(i).cloned() {
        Some(store::ShelfItem::File { path }) => crate::sys::open(&path),
        Some(store::ShelfItem::Text { text }) => {
            if crate::sys::copy_text(app.notch.hwnd, &text) {
                notch::notice(app, "Copied");
            }
        }
        None => {}
    }
}

pub fn current_due(app: &App) -> Option<i64> {
    match app.notch.due_edit {
        Some(id) => app.todos.get(id).and_then(|t| t.due),
        None => app.notch.new_due,
    }
}

pub fn reminder_day(app: &App) -> Option<chrono::NaiveDate> {
    match app.notch.due_edit {
        Some(id) => app.todos.get(id).and_then(|t| t.day()),
        None => app.notch.task_day,
    }
}

pub fn apply_due(app: &mut App, due: Option<i64>) {
    app.notch.task_error = None;
    match app.notch.due_edit {
        Some(id) => {
            app.todos.set_due(id, due);
            app.save_todos();
        }
        None => app.notch.new_due = due,
    }
    notch::schedule(app);
}

pub fn round_up(ts: i64, minutes: i64) -> i64 {
    let step = minutes * 60;
    (ts + step - 1) / step * step
}

pub const DUE_CHIPS: [&str; 4] = ["In 15 min", "In 1 hour", "This evening", "Tomorrow 9:00"];

fn quick_due(k: u8, now: i64) -> Option<i64> {
    let today = store::day_of(now);
    Some(match k {
        0 => round_up(now + 15 * 60, 5),
        1 => round_up(now + 3600, 5),
        2 => {
            let evening = store::at_local(today, 19, 0);
            if evening > now { evening } else { round_up(now + 3600, 15) }
        }
        _ => store::at_local(today.succ_opt().unwrap_or(today), 9, 0),
    })
}

#[cfg(test)]
mod volume_tests {
    use super::*;

    #[test]
    fn volume_orientation_respects_lyrics_and_available_control_space() {
        for (room, lyrics, horizontal) in [(150.0, false, true), (132.0, false, true), (131.0, false, false), (500.0, true, false)] {
            let layout = volume_layout(400.0, 140.0, room, lyrics);
            assert_eq!(layout.track.w > layout.track.h, horizontal);
            assert_eq!(volume_track(layout.hit), layout.track, "input and drawing use the same track");
            assert!(layout.pill.contains(layout.track.x, layout.track.y));
            assert!(layout.pill.contains(layout.track.right(), layout.track.bottom()));
            if horizontal {
                assert!(layout.hit.x >= 400.0 - room + 6.0, "keep a gap after the transport controls");
            }
        }
    }

    #[test]
    fn volume_drag_maps_the_correct_axis_and_clamps_at_both_ends() {
        let horizontal = volume_layout(400.0, 140.0, 150.0, false).track;
        assert_eq!(volume_fraction(horizontal, horizontal.x - 50.0, 0.0), 0.0);
        assert_eq!(volume_fraction(horizontal, horizontal.cx(), 999.0), 0.5);
        assert_eq!(volume_fraction(horizontal, horizontal.right() + 50.0, 0.0), 1.0);
        let vertical = volume_layout(400.0, 140.0, 150.0, true).track;
        assert_eq!(volume_fraction(vertical, 0.0, vertical.y - 50.0), 1.0);
        assert_eq!(volume_fraction(vertical, 999.0, vertical.cy()), 0.5);
        assert_eq!(volume_fraction(vertical, 0.0, vertical.bottom() + 50.0), 0.0);
    }
}
