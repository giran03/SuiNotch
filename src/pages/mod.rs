//! Contents of the expanded notch pages. Each function draws inside `area` (DIPs) and
//! registers its hit regions; clicks are dispatched in `views::click`.

use chrono::{Datelike, Local, NaiveDate, Timelike};
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Graphics::Imaging::{IWICBitmapSource, WICBitmapUsePremultipliedAlpha};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_RESIZETOFIT};

use crate::alerts::EVENT_COLOR;
use crate::app::App;
use crate::gfx::{icon, Align, Canvas, C, R};
use crate::ical::CalEvent;
use crate::mascot;
use crate::media;
use crate::notch::{EditTarget, Hit};
use crate::store::{self, ShelfItem, Todo, TODO_COLORS};
use crate::sys;
use crate::views::{self, accent, bar, fmt_ms, hit, hovered, icon_button, pill_button, readable_on, DIM, FAINT, SUBTLE};

pub mod extra;

pub const TODO_ROW: f32 = 31.0;
pub const TILE_W: f32 = 96.0;

mod clips;
pub mod focus;
mod stats;
mod updates;

pub use clips::clipboard;
pub use focus::timer;
pub use stats::stats;
pub use updates::updates;

// ------------------------------------------------------------------ shared

/// Draws the current track artwork; returns false when there is none.
pub fn draw_artwork(cv: &mut Canvas, app: &mut App, r: R, radius: f32) -> bool {
    let Some((key, source)) = app.artwork.as_ref() else { return false };
    let key = *key;
    if app.notch.art.as_ref().map(|(k, _)| *k) != Some(key) {
        app.notch.art = cv.create_bitmap(source).map(|b| (key, b));
    }
    match app.notch.art.as_ref() {
        Some((_, bmp)) => {
            let bmp = bmp.clone();
            cv.bitmap_cover(&bmp, r, radius, 1.0);
            true
        }
        None => false,
    }
}

/// The track artwork, or a placeholder in the accent colour when the player has none to give.
pub fn draw_art(cv: &mut Canvas, app: &mut App, r: R, radius: f32) {
    let mp = &app.cfg.pages.music;
    let radius = match mp.art_style {
        1 => 2.0,
        2 => r.w * 0.5,
        _ => radius,
    };
    let spinning = r.w >= 48.0 && mp.art_spin && app.media.as_ref().is_some_and(|m| m.info.playing);
    if r.w >= 48.0 && app.cfg.artwork_glow && mp.show_art_glow {
        if let Some(glow) = app.art_color {
            cv.fill_circle(r.cx(), r.cy(), r.w * 0.56, glow.a(0.18));
        }
    }
    let prev_tf = spinning.then(|| cv.rotate(r.cx(), r.cy(), app.started.elapsed().as_secs_f32() * 0.45));
    let drawn = draw_artwork(cv, app, r, radius);
    if !drawn {
        let accent = accent(app);
        cv.fill_rrect(r, radius, views::solid_fill(accent.mix(C::BLACK, 0.65)));
        if r.w >= 48.0 {
            cv.fill_circle(r.cx(), r.cy(), r.w * 0.34, accent.a(0.22));
        }
        cv.glyph(icon::MUSIC, r.cx(), r.cy(), r.w * 0.42, accent.mix(C(0.998, 0.998, 0.998, 1.0), 0.55));
    }
    if let Some(m) = prev_tf {
        cv.set_transform(&m);
    }
}

pub fn water_icon(cv: &Canvas, cx: f32, cy: f32, size: f32, c: C) {
    mascot::drop_shape(cv, cx, cy + size * 0.5, size * 0.72, size, c);
}

fn empty_state(cv: &Canvas, area: R, title: &str, sub: &str) {
    if area.w < 380.0 {
        cv.display(title, R::new(area.x, area.cy() - 26.0, area.w, 22.0), 15.0, 650, C::WHITE, Align::Center);
        cv.wrapped(sub, R::new(area.x + 8.0, area.cy() + 2.0, area.w - 16.0, 44.0), 12.0, 500, DIM, Align::Center);
    } else {
        cv.display(title, R::new(area.x, area.cy() - 22.0, area.w, 22.0), 15.0, 650, C::WHITE, Align::Center);
        cv.text(sub, R::new(area.x, area.cy() + 2.0, area.w, 18.0), 12.0, 500, DIM, Align::Center);
    }
}

// ------------------------------------------------------------------ music

/// How far the left-hand icons reach from the text column's left edge: lyrics and recent, and with
/// the player switch (and its count badge) as well.
const LEFT_ICONS: f32 = 52.0;
const LEFT_ICONS_WITH_SWITCH: f32 = 84.0;
/// Half the width of previous, play and next together (the outer buttons at 44 px plus their reach).
const TRANSPORT_HALF: f32 = 60.0;
/// Room the volume button takes at the right end of the row.
const VOLUME_ROOM: f32 = 26.0;

pub fn music(cv: &mut Canvas, app: &mut App, area: R) {
    let Some(m) = app.media.as_ref() else {
        empty_state(cv, area, "Nothing playing", "Play something in Spotify, Apple Music or your browser");
        return;
    };
    let info = m.info.clone();
    let pos = app.notch.seek_drag.map(|f| (f * info.duration_ms as f32) as u64).unwrap_or_else(|| m.position_ms());
    let mp = app.cfg.pages.music.clone();
    let lyrics_view = app.notch.lyrics_view;
    let recent_view = app.notch.recent_view;
    let side_panel = (lyrics_view || recent_view) && mp.layout != 3;
    let accent = accent(app);
    let tint = app.art_color.unwrap_or(accent);

    if area.w < 380.0 {
        music_vertical(cv, app, area, &info, pos, &mp, tint);
        return;
    }

    // Layout 3: Lyrics Focus (compact header + wide lyrics panel below)
    if mp.layout == 3 {
        let art = R::new(area.x, area.y, 44.0, 44.0);
        hit(app, art, Hit::MusicArt);
        draw_art(cv, app, art, 10.0);
        let x0 = art.right() + 12.0;
        let ctrl_w = 132.0;
        let tw = (area.w - 56.0 - ctrl_w).max(80.0);
        cv.display(&info.title, R::new(x0, area.y + 2.0, tw, 20.0), 14.5, 700, C::WHITE, Align::Left);
        if mp.show_artist {
            cv.text(&info.artist, R::new(x0, area.y + 22.0, tw, 16.0), 11.5, 500, DIM, Align::Left);
        }
        let cx = area.right() - 62.0;
        let cy = area.y + 22.0;
        let ink_base = cv.ink.unwrap_or(C::WHITE);
        let nav_color = views::readable_tint(cv, tint.mix(ink_base, 0.55));
        icon_button(cv, app, cx - 38.0, cy, 12.5, icon::PREV, Hit::Prev, nav_color);
        let play_bg = views::solid_fill(tint);
        hit(app, R::centered(cx, cy, 32.0, 32.0), Hit::PlayPause);
        cv.fill_circle(cx, cy, 15.0, play_bg);
        cv.glyph(if info.playing { icon::PAUSE } else { icon::PLAY }, cx + if info.playing { 0.0 } else { 1.0 }, cy, 12.0, readable_on(play_bg));
        icon_button(cv, app, cx + 38.0, cy, 12.5, icon::NEXT, Hit::Next, nav_color);
        let panel = R::new(area.x, area.y + 52.0, area.w, area.h - 52.0);
        if recent_view {
            recent_panel(cv, app, panel, tint);
        } else {
            lyrics_panel(cv, app, panel, tint);
        }
        return;
    }

    let panel_w = if side_panel { 268.0 } else { 0.0 };
    let body_w = area.w - panel_w;
    let show_art = mp.layout != 2;
    let (x0, info_w) = if !show_art {
        (area.x, body_w)
    } else if mp.layout == 1 {
        let art = R::new(area.x + body_w - 100.0, area.y + 2.0, 100.0, 100.0);
        hit(app, art, Hit::MusicArt);
        draw_art(cv, app, art, 14.0);
        (area.x, body_w - 118.0)
    } else {
        let art = R::new(area.x, area.y + 2.0, 100.0, 100.0);
        hit(app, art, Hit::MusicArt);
        draw_art(cv, app, art, 14.0);
        (art.right() + 18.0, body_w - 118.0)
    };

    let mut ty = area.y + 2.0;
    cv.display(&info.title, R::new(x0, ty, info_w - if mp.show_visualizer { 44.0 } else { 0.0 }, 22.0), 16.0, 700, C::WHITE, Align::Left);
    if mp.show_visualizer {
        let vx = x0 + info_w - 36.0;
        let v_col = views::readable_tint(cv, tint);
        let t = app.started.elapsed().as_secs_f32();
        for b in 0..5usize {
            let phase = [4.0f32, 6.2, 5.1, 7.3, 4.7][b];
            let lvl = if info.playing { 0.2 + 0.8 * (0.5 + 0.5 * (t * phase + b as f32 * 1.1).sin()) } else { 0.15 };
            let bh = (3.0 + lvl * 14.0).clamp(3.0, 17.0);
            cv.fill_rrect(R::new(vx + b as f32 * 6.5, ty + 18.0 - bh, 3.5, bh), 1.5, v_col);
        }
    }
    ty += 23.0;
    if mp.show_artist {
        cv.text(&info.artist, R::new(x0, ty, info_w, 18.0), 12.5, 500, DIM, Align::Left);
        ty += 18.0;
    }
    if mp.show_source && (app.cfg.show_source || info.sources > 1) && !info.app_id.is_empty() {
        cv.text(&media::source_name(&info.app_id), R::new(x0, ty, info_w, 16.0), 11.0, 500, C::WHITE.a(0.35), Align::Left);
    }

    // Progress
    if mp.progress_style != 2 {
        let base_h = if mp.progress_style == 1 { 7.0 } else { 4.0 };
        let bar_r = R::new(x0, area.y + 68.0, info_w, base_h);
        hit(app, bar_r.inset(0.0, -6.0), Hit::Seek);
        let frac = if info.duration_ms > 0 { pos as f32 / info.duration_ms as f32 } else { 0.0 };
        let thick = if hovered(app, Hit::Seek) || app.notch.seek_drag.is_some() {
            R::new(bar_r.x, bar_r.y - 1.0, bar_r.w, base_h + 2.0)
        } else {
            bar_r
        };
        let tint_fg = views::readable_tint(cv, tint);
        bar(cv, thick, frac, tint_fg);
        if hovered(app, Hit::Seek) || app.notch.seek_drag.is_some() {
            cv.fill_circle(bar_r.x + bar_r.w * frac.clamp(0.0, 1.0), bar_r.cy(), 5.5, tint_fg);
        }
        if mp.show_timestamps {
            let remain = info.duration_ms.saturating_sub(pos);
            cv.text(&fmt_ms(pos), R::new(x0, bar_r.bottom() + 4.0, 60.0, 14.0), 10.5, 600, DIM, Align::Left);
            cv.text(&format!("-{}", fmt_ms(remain)), R::new(bar_r.right() - 60.0, bar_r.bottom() + 4.0, 60.0, 14.0), 10.5, 600, DIM, Align::Right);
        }
    }

    // Controls
    let cy = area.bottom() - 16.0;
    let left_end = if info.sources > 1 { LEFT_ICONS_WITH_SWITCH } else { LEFT_ICONS };
    let (lo, hi) = (x0 + left_end + TRANSPORT_HALF, x0 + info_w - if mp.show_volume { VOLUME_ROOM } else { 12.0 } - TRANSPORT_HALF);
    let cx = (x0 + info_w / 2.0).clamp(lo, hi.max(lo));
    let ink_base = cv.ink.unwrap_or(C::WHITE);
    let nav_color = views::readable_tint(cv, tint.mix(ink_base, 0.55));
    icon_button(cv, app, cx - 44.0, cy, 14.0, icon::PREV, Hit::Prev, nav_color);
    let play_hit = Hit::PlayPause;
    hit(app, R::centered(cx, cy, 40.0, 40.0), play_hit);
    let pr = if views::pressed(app, play_hit) { 17.0 } else if hovered(app, play_hit) { 19.5 } else { 18.5 };
    let play_bg = views::solid_fill(if views::pressed(app, play_hit) {
        tint.mix(C::BLACK, 0.2)
    } else if hovered(app, play_hit) {
        tint.mix(C::WHITE, 0.14)
    } else {
        tint
    });
    cv.fill_circle(cx, cy, pr, play_bg);
    cv.glyph(if info.playing { icon::PAUSE } else { icon::PLAY }, cx + if info.playing { 0.0 } else { 1.0 }, cy, 14.0, readable_on(play_bg));
    icon_button(cv, app, cx + 44.0, cy, 14.0, icon::NEXT, Hit::Next, nav_color);

    let mut lx = x0 + 10.0;
    if mp.show_lyrics_btn {
        let lyrics_mode = app.cfg.lyrics_mode();
        let lyr_color = if lyrics_mode != crate::lyric_style::LyricsMode::Off { views::readable_tint(cv, tint.mix(ink_base, 0.3)) } else { DIM };
        views::icon_button_with(cv, app, lx, cy, 12.0, Hit::LyricsToggle, |cv, s| views::lyrics_mode_glyph(cv, lx, cy, s, lyr_color, lyrics_mode));
        lx += 26.0;
    }
    if mp.show_recent_btn {
        let recent_color = if recent_view { views::readable_tint(cv, tint.mix(ink_base, 0.3)) } else { DIM };
        icon_button(cv, app, lx, cy, 12.0, '\u{E81C}', Hit::RecentToggle, recent_color);
        lx += 28.0;
    }
    if info.sources > 1 {
        source_toggle(cv, app, lx, cy, info.sources);
    }
    if mp.show_volume {
        let volume_x = x0 + info_w - 10.0;
        volume_control(cv, app, volume_x, cy, volume_x - (cx + TRANSPORT_HALF));
    }

    let panel = R::new(area.right() - 252.0, area.y - 6.0, 252.0, area.h + 8.0);
    if lyrics_view {
        lyrics_panel(cv, app, panel, tint);
    } else if recent_view {
        recent_panel(cv, app, panel, tint);
    }
}

fn music_vertical(cv: &mut Canvas, app: &mut App, area: R, info: &crate::events::MediaInfo, pos: u64, mp: &crate::page_cfg::MusicPageCfg, tint: C) {
    let lyrics_view = app.notch.lyrics_view;
    let recent_view = app.notch.recent_view;
    let side_panel = (lyrics_view || recent_view) && mp.layout != 3;
    let mut y = area.y + 4.0;
    let show_art = mp.layout != 2;
    if show_art {
        let sz = if side_panel { 60.0 } else { 88.0 };
        let art = R::centered(area.cx(), y + sz * 0.5, sz, sz);
        hit(app, art, Hit::MusicArt);
        draw_art(cv, app, art, if side_panel { 12.0 } else { 16.0 });
        y = art.bottom() + 10.0;
    }
    cv.display(&info.title, R::new(area.x, y, area.w, 22.0), 15.0, 700, C::WHITE, Align::Center);
    y += 22.0;
    if mp.show_artist {
        cv.text(&info.artist, R::new(area.x, y, area.w, 18.0), 12.0, 500, DIM, Align::Center);
        y += 18.0;
    }
    if mp.show_source && (app.cfg.show_source || info.sources > 1) && !info.app_id.is_empty() {
        cv.text(&media::source_name(&info.app_id), R::new(area.x, y, area.w, 16.0), 10.5, 500, C::WHITE.a(0.35), Align::Center);
        y += 16.0;
    }
    y += 8.0;
    if mp.progress_style != 2 {
        let base_h = if mp.progress_style == 1 { 7.0 } else { 4.0 };
        let bar_r = R::new(area.x + 6.0, y, area.w - 12.0, base_h);
        hit(app, bar_r.inset(0.0, -6.0), Hit::Seek);
        let frac = if info.duration_ms > 0 { pos as f32 / info.duration_ms as f32 } else { 0.0 };
        let thick = if hovered(app, Hit::Seek) || app.notch.seek_drag.is_some() {
            R::new(bar_r.x, bar_r.y - 1.0, bar_r.w, base_h + 2.0)
        } else {
            bar_r
        };
        let tint_fg = views::readable_tint(cv, tint);
        bar(cv, thick, frac, tint_fg);
        if hovered(app, Hit::Seek) || app.notch.seek_drag.is_some() {
            cv.fill_circle(bar_r.x + bar_r.w * frac.clamp(0.0, 1.0), bar_r.cy(), 5.5, tint_fg);
        }
        y = bar_r.bottom() + 4.0;
        if mp.show_timestamps {
            let remain = info.duration_ms.saturating_sub(pos);
            cv.text(&fmt_ms(pos), R::new(bar_r.x, y, 60.0, 14.0), 10.5, 600, DIM, Align::Left);
            cv.text(&format!("-{}", fmt_ms(remain)), R::new(bar_r.right() - 60.0, y, 60.0, 14.0), 10.5, 600, DIM, Align::Right);
            y += 16.0;
        }
    }
    let cy = y + 22.0;
    let cx = area.cx();
    let ink_base = cv.ink.unwrap_or(C::WHITE);
    let nav_color = views::readable_tint(cv, tint.mix(ink_base, 0.55));
    icon_button(cv, app, cx - 44.0, cy, 14.0, icon::PREV, Hit::Prev, nav_color);
    let play_hit = Hit::PlayPause;
    hit(app, R::centered(cx, cy, 40.0, 40.0), play_hit);
    let pr = if views::pressed(app, play_hit) { 17.0 } else if hovered(app, play_hit) { 19.5 } else { 18.5 };
    let play_bg = views::solid_fill(if views::pressed(app, play_hit) {
        tint.mix(C::BLACK, 0.2)
    } else if hovered(app, play_hit) {
        tint.mix(C::WHITE, 0.14)
    } else {
        tint
    });
    cv.fill_circle(cx, cy, pr, play_bg);
    cv.glyph(if info.playing { icon::PAUSE } else { icon::PLAY }, cx + if info.playing { 0.0 } else { 1.0 }, cy, 14.0, readable_on(play_bg));
    icon_button(cv, app, cx + 44.0, cy, 14.0, icon::NEXT, Hit::Next, nav_color);

    let mut lx = area.x + 12.0;
    if mp.show_lyrics_btn {
        let lyrics_mode = app.cfg.lyrics_mode();
        let lyr_color = if lyrics_mode != crate::lyric_style::LyricsMode::Off { views::readable_tint(cv, tint.mix(ink_base, 0.3)) } else { DIM };
        views::icon_button_with(cv, app, lx, cy, 12.0, Hit::LyricsToggle, |cv, s| views::lyrics_mode_glyph(cv, lx, cy, s, lyr_color, lyrics_mode));
        lx += 24.0;
    }
    if mp.show_recent_btn {
        let recent_color = if recent_view { views::readable_tint(cv, tint.mix(ink_base, 0.3)) } else { DIM };
        icon_button(cv, app, lx, cy, 12.0, '\u{E81C}', Hit::RecentToggle, recent_color);
        lx += 24.0;
    }
    if info.sources > 1 {
        source_toggle(cv, app, lx, cy, info.sources);
    }
    if mp.show_volume {
        let volume_x = area.right() - 12.0;
        volume_control(cv, app, volume_x, cy, 80.0);
    }
    if side_panel && area.bottom() - (cy + 26.0) > 64.0 {
        let panel = R::new(area.x, cy + 28.0, area.w, area.bottom() - (cy + 28.0));
        if lyrics_view {
            lyrics_panel(cv, app, panel, tint);
        } else {
            recent_panel(cv, app, panel, tint);
        }
    }
}

/// Songs played lately, newest first; the one playing now is marked and a click copies a name.
fn recent_panel(cv: &mut Canvas, app: &mut App, r: R, tint: C) {
    const ROW_H: f32 = 34.0;
    cv.fill_rrect(r, 16.0, C::WHITE.a(0.05));
    let inner = r.inset(16.0, 10.0);
    cv.text("Recently played", R::new(inner.x, inner.y, inner.w, 18.0), 11.5, 600, DIM, Align::Left);
    if app.recent.items.is_empty() {
        cv.text("Songs you play show up here", R::new(inner.x, inner.cy() - 8.0, inner.w, 20.0), 12.5, 500, DIM, Align::Center);
        return;
    }
    let playing = app.media.as_ref().map(|m| (m.info.title.clone(), m.info.artist.clone()));
    let now = store::now();
    let rows = (((inner.h - 24.0) / ROW_H).floor() as usize).min(app.recent.items.len());
    for i in 0..rows {
        let p = app.recent.items[i].clone();
        let row = R::new(inner.x, inner.y + 24.0 + i as f32 * ROW_H, inner.w, ROW_H - 2.0);
        hit(app, row, Hit::Recent(i));
        if hovered(app, Hit::Recent(i)) {
            cv.fill_rrect(row.inset(-6.0, 0.0), 8.0, FAINT);
        }
        let current = playing.as_ref().is_some_and(|(t, a)| *t == p.title && *a == p.artist);
        let ago = if current { "now".to_string() } else { ago(now - p.at) };
        let active_tint = views::readable_tint(cv, tint.mix(cv.ink.unwrap_or(C::WHITE), 0.4));
        cv.text(&ago, R::new(row.right() - 34.0, row.y, 34.0, 16.0), 10.5, 600, if current { active_tint } else { DIM }, Align::Right);
        let title_color = if current { active_tint } else { C::WHITE };
        cv.text(&p.title, R::new(row.x, row.y, row.w - 40.0, 17.0), 12.5, if current { 700 } else { 550 }, title_color, Align::Left);
        cv.text(&p.artist, R::new(row.x, row.y + 16.0, row.w, 15.0), 11.0, 500, DIM, Align::Left);
    }
}

/// "5m", "3h", "2d": how long ago, in the shortest form.
pub(super) fn ago(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => "now".into(),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86_400),
    }
}

/// Switch glyph with a count of open players; a click moves on to the next one.
fn source_toggle(cv: &Canvas, app: &mut App, cx: f32, cy: f32, sources: usize) {
    icon_button(cv, app, cx, cy, 12.0, icon::SWITCH, Hit::Source, DIM);
    let badge = R::centered(cx + 10.0, cy - 8.0, 13.0, 13.0);
    cv.fill_circle(badge.cx(), badge.cy(), 6.5, C::WHITE.a(0.16));
    cv.text(&sources.min(9).to_string(), badge, 9.0, 700, C::WHITE.a(0.8), Align::Center);
}

fn volume_control(cv: &mut Canvas, app: &mut App, x: f32, cy: f32, available: f32) {
    let Some(audio) = app.audio.as_ref() else { return };
    let (level, muted) = audio.get();
    let is_custom = !audio.is_master();
    let open = app.notch.volume_open.value.clamp(0.0, 1.0);
    if open > 0.02 {
        let layout = views::volume_layout(x, cy, available, app.notch.lyrics_view);
        hit(app, layout.hit, Hit::VolumeBar);
        let accent = views::accent(app);
        draw_volume_flyout(cv, layout, level, muted, open, is_custom, accent);
    }
    let g = if muted || level <= 0.001 { icon::MUTE } else { icon::VOLUME };
    let tint = if is_custom { views::readable_tint(cv, views::accent(app)) } else { DIM };
    icon_button(cv, app, x, cy, 12.0, g, Hit::Volume, tint);
}

pub(crate) fn draw_volume_flyout(cv: &mut Canvas, layout: views::VolumeLayout, level: f32, muted: bool, open: f32, custom: bool, accent: C) {
    let (pill, track) = (layout.pill, layout.track);
    let frac = if muted { 0.0 } else { level.clamp(0.0, 1.0) };
    let horizontal = track.w > track.h;
    let (knob_x, knob_y) = if horizontal { (track.x + track.w * frac, track.cy()) } else { (track.cx(), track.bottom() - track.h * frac) };
    let radius = track.w.min(track.h) / 2.0;
    let fill_color = if custom { accent } else { C::WHITE };
    let prev_ink = cv.ink;
    cv.ink = None;
    cv.push_opacity(open);
    cv.fill_rrect(pill, 14.0, C::BLACK);
    cv.fill_rrect(pill, 14.0, C::WHITE.a(0.10));
    cv.fill_rrect(track, radius, C::WHITE.a(0.16));
    if frac > 0.0 {
        let fill = if horizontal { R::new(track.x, track.y, track.w * frac, track.h) } else { R::new(track.x, knob_y, track.w, track.bottom() - knob_y) };
        cv.fill_rrect(fill, radius, fill_color);
    }
    cv.fill_circle(knob_x, knob_y, 5.0, fill_color);
    cv.pop();
    cv.ink = prev_ink;
}

fn lyrics_panel(cv: &mut Canvas, app: &mut App, r: R, tint: C) {
    cv.fill_rrect(r, 16.0, C::WHITE.a(0.05));
    let inner = r.inset(16.0, 10.0);
    let key = app.media.as_ref().map(|m| m.info.track_key()).unwrap_or(0);
    if app.media.is_none() {
        cv.text("Play a song to see lyrics", inner, 12.5, 500, DIM, Align::Center);
        return;
    }
    if app.lyric_request.searching && app.lyrics_key != key {
        cv.text("Looking for lyrics...", inner, 12.5, 500, DIM, Align::Center);
        return;
    }
    if app.lyrics.is_empty() {
        let skipped = !app.lyric_request.started;
        let allowed = crate::lyric_filter::manual_allowed(app);
        let message = if !app.cfg.lyrics_pill { "Lyrics are off" }
            else if !allowed { "Lyric searches disabled for this player" }
            else if app.lyric_request.settled == Some(crate::lyric_filter::Settled::Instrumental) { "Instrumental" }
            else if skipped { app.lyric_request.skipped.unwrap_or("Automatic lyrics skipped for this source") }
            else { "No lyrics found" };
        cv.text(message, R::new(inner.x, inner.cy() - 22.0, inner.w, 20.0), 12.5, 500, DIM, Align::Center);
        if allowed {
            let label = if skipped { "Search lyrics anyway" } else { "Search again" };
            let w = app.gfx.text_width(label, 12.5, 600) + 28.0;
            pill_button(cv, app, R::centered(inner.cx(), inner.cy() + 14.0, w, 26.0), label, Hit::LyricsRetry, false);
        }
        return;
    }
    let cur = app.current_line();
    let center = cur.unwrap_or(0) as isize;
    // With romaji or a translation on, each line takes a taller row to hold it.
    let alt_mode = app.cfg.lyrics_panel_alt;
    let alt_on = alt_mode > 0 && !alt_lines(app, alt_mode).is_empty();
    let row = if alt_on { 44.0 } else { 27.0 };
    let mid = inner.cy() - row / 2.0;
    cv.push_clip_rrect(r, 16.0, 1.0);
    for k in -3isize..=3 {
        let i = center + k;
        if i < 0 || i as usize >= app.lyrics.len() {
            continue;
        }
        let line = app.lyrics[i as usize].clone();
        let y = mid + k as f32 * row;
        let is_cur = cur == Some(i as usize);
        let fade = 1.0 - (k.abs() as f32 / 4.0);
        let lr = R::new(inner.x, y, inner.w, row);
        hit(app, lr, Hit::LyricLine(line.at_ms));
        if hovered(app, Hit::LyricLine(line.at_ms)) {
            cv.fill_rrect(lr.inset(-6.0, 1.0), 8.0, FAINT);
        }
        let text = if line.text.is_empty() { "\u{266A}" } else { &line.text };
        let active_tint = views::readable_tint(cv, tint.mix(cv.ink.unwrap_or(C::WHITE), 0.45));
        let (cur_sz, oth_sz) = match app.cfg.pages.music.lyrics_size {
            0 => (12.5, 11.0),
            2 => (15.5, 13.5),
            _ => (14.0, 12.5),
        };
        let align = if app.cfg.pages.music.lyrics_align == 1 { Align::Center } else { Align::Left };
        let (size, weight, color) = if is_cur { (cur_sz, 700, active_tint) } else { (oth_sz, 500, C::WHITE.a(0.42 * fade)) };
        // With the Words highlight, the line being sung fills word by word.
        let sung = (is_cur && app.cfg.lyrics_highlight == 2).then(|| app.sung_chars(i as usize));
        let main = if alt_on { R::new(lr.x, lr.y, lr.w, 24.0) } else { lr };
        match sung {
            Some(n) => crate::lyric_draw::draw_filled(cv, main, text, size, weight, color, n, align),
            None => cv.text(text, main, size, weight, color, align),
        }
        if alt_on {
            if let Some(alt) = app.alt_line(i as usize, alt_mode == 1) {
                let a = if is_cur { 0.7 } else { 0.32 * fade };
                cv.text(&alt, R::new(lr.x, lr.y + 22.0, lr.w, 18.0), (oth_sz - 1.5).max(9.5), 500, C::WHITE.a(a), align);
            }
        }
    }
    cv.pop();
    let (mx, my) = app.notch.mouse;
    if r.contains(mx, my) {
        lyrics_tools(cv, app, r);
    } else if let Some((source, synced)) = app.lyrics_source {
        // Which service the lyrics came from, and whether the timing is real or an even spread.
        let timing = if app.has_word_timing() { "word-synced" } else if synced { "synced" } else { "unsynced" };
        let tag = format!("{} · {timing}", source.name());
        cv.text(&tag, R::new(r.x + 16.0, r.bottom() - 22.0, r.w - 32.0, 14.0), 10.0, 600, C::WHITE.a(0.3), Align::Left);
    }
}

/// The romanised (mode 1) or translated (mode 2) lines of the song on screen.
fn alt_lines(app: &App, mode: usize) -> &[crate::lrc::Line] {
    if mode == 1 {
        &app.lyrics_romaji
    } else {
        &app.lyrics_translation
    }
}

/// From one right-hand lyric tool to the next.
const TOOL_STEP: f32 = 24.0;

/// Shown while the pointer is over the lyrics: nudge timing for this song, or look again.
fn lyrics_tools(cv: &mut Canvas, app: &mut App, r: R) {
    let shift = app.media.as_ref().map(|m| app.shifts.get(m.info.track_key())).unwrap_or(0);
    let bar = R::new(r.x + 8.0, r.bottom() - 34.0, r.w - 16.0, 28.0);
    let prev_ink = cv.ink;
    cv.ink = None;
    cv.fill_rrect(bar, 14.0, C(0.09, 0.095, 0.11, 0.96));
    icon_button(cv, app, bar.x + 16.0, bar.cy(), 8.0, '\u{E738}', Hit::LyricsEarlier, C::WHITE);
    let label = if shift == 0 { "In sync".to_string() } else { format!("{:+.1} s", shift as f32 / 1000.0) };
    cv.text(&label, R::new(bar.x + 28.0, bar.y, 58.0, bar.h), 11.0, 650, DIM, Align::Center);
    icon_button(cv, app, bar.x + 98.0, bar.cy(), 8.0, icon::ADD, Hit::LyricsLater, C::WHITE);
    // Only offered when the song has romaji or a translation to show.
    if !app.lyrics_romaji.is_empty() || !app.lyrics_translation.is_empty() {
        let mode = app.cfg.lyrics_panel_alt;
        let chip = R::centered(bar.x + 124.0, bar.cy(), 30.0, 20.0);
        hit(app, chip, Hit::LyricsAlt);
        let fill = if mode > 0 { 0.22 } else if hovered(app, Hit::LyricsAlt) { 0.14 } else { 0.08 };
        cv.fill_rrect(chip, 10.0, C::WHITE.a(fill));
        let label = ["Aあ", "Ro", "Tr"][mode.min(2)];
        cv.text(label, chip, 10.5, 650, if mode > 0 { C::WHITE } else { DIM }, Align::Center);
    }
    // The panel is too narrow for a text button beside all the others, so the right-hand tools are
    // icons, laid out from the right edge: search again, wrong lyrics, then keep.
    let retry_x = bar.right() - 16.0;
    // Lyrics from a service can be marked wrong, and synced ones kept; your own files are yours to edit.
    let from_service = !app.lyric_request.id.is_empty() && app.lyrics_source.is_some_and(|(s, _)| s != crate::lyrics::Source::Local);
    if from_service {
        icon_button(cv, app, retry_x - TOOL_STEP, bar.cy(), 8.0, '\u{E8E0}', Hit::LyricsWrong, C::WHITE);
        let keepable = app.cfg.lyrics_cache && app.lyrics_source.is_some_and(|(_, synced)| synced);
        if keepable {
            let (glyph, color) = if app.lyric_request.pinned { ('\u{E840}', C::WHITE) } else { ('\u{E718}', DIM) };
            icon_button(cv, app, retry_x - 2.0 * TOOL_STEP, bar.cy(), 8.0, glyph, Hit::LyricsKeep, color);
        }
    }
    icon_button(cv, app, retry_x, bar.cy(), 8.0, '\u{E72C}', Hit::LyricsRetry, C::WHITE);
    cv.ink = prev_ink;
}

// ------------------------------------------------------------------ water

pub fn water(cv: &mut Canvas, app: &mut App, area: R) {
    let wp = app.cfg.pages.water.clone();
    let now = store::now();
    let today = app.water.today(now);
    let goal = app.cfg.goal_ml.max(1);
    let frac = today as f32 / goal as f32;
    app.notch.water_fill.set(frac.min(1.0));
    let blue = C::hex(0x3BA7FF).mix(accent(app), 0.35);

    let x0 = if wp.layout == 2 {
        // Chart Focus: slim vertical progress bar instead of large droplet
        let bar_r = R::new(area.x + 8.0, area.y + 6.0, 14.0, area.h - 14.0);
        cv.fill_rrect(bar_r, 7.0, C::WHITE.a(0.08));
        let fill_h = (bar_r.h * app.notch.water_fill.value.clamp(0.0, 1.0)).max(0.0);
        if fill_h > 2.0 {
            cv.fill_rrect(R::new(bar_r.x, bar_r.bottom() - fill_h, bar_r.w, fill_h), 7.0, blue);
        }
        area.x + 36.0
    } else {
        let cx = if wp.layout == 1 { area.x + 74.0 } else { area.x + 42.0 };
        let (dx, base, dw, dh) = (cx, area.y + 112.0, 70.0, 104.0);
        mascot::drop_shape(cv, dx, base, dw, dh, C::WHITE.a(0.08));
        let fill = app.notch.water_fill.value.clamp(0.0, 1.05);
        if fill > 0.002 {
            let top = base - dh * fill.min(1.0);
            cv.push_clip_rect(R::new(dx - dw, top, dw * 2.0, base - top + 2.0));
            mascot::drop_shape(cv, dx, base, dw, dh, blue);
            cv.pop();
            let wave = (app.started.elapsed().as_secs_f32() * 2.0).sin() * 1.5;
            cv.fill_ellipse(dx, top + wave, dw * 0.32, 2.0, C::WHITE.a(0.25));
        }
        dx + 56.0
    };

    let amount_str = match wp.unit {
        1 => format!("{today} / {goal} ml"),
        2 => {
            let g = app.cfg.glass_ml.max(1);
            format!("{:.1} / {:.0} glasses", today as f32 / g as f32, (goal as f32 / g as f32).ceil())
        }
        _ => format!("{:.2} / {:.1} L", today as f32 / 1000.0, goal as f32 / 1000.0),
    };
    cv.display(&amount_str, R::new(x0, area.y + 2.0, 210.0, 30.0), 21.0, 700, C::WHITE, Align::Left);
    let mut sub_y = area.y + 34.0;
    if wp.show_status_pct {
        let status = if today >= goal { "Today · Goal reached".to_string() } else { format!("Today · {}%", (frac * 100.0).round() as u32) };
        cv.text(&status, R::new(x0, sub_y, 200.0, 18.0), 12.5, 600, if today >= goal { blue } else { DIM }, Align::Left);
        sub_y += 20.0;
    }
    if wp.show_next_reminder {
        let next = if !app.cfg.water_enabled {
            "Reminders are off".to_string()
        } else {
            let c = &app.cfg;
            match app.water.next_reminder(now, c.water_start_hour, c.water_end_hour, c.water_interval_min, c.goal_ml) {
                Some(t) => format!("Next reminder {}", sys::format_time(&store::local(t), app.cfg.clock_format)),
                None => "No more reminders today".to_string(),
            }
        };
        cv.text(&next, R::new(x0, sub_y, 200.0, 16.0), 11.5, 500, C::WHITE.a(0.4), Align::Left);
    }
    let label = format!("Drink {} ml", app.cfg.glass_ml);
    let btn_x = if area.w < 380.0 { area.x } else { x0 };
    let btn_w = if area.w < 380.0 {
        if wp.show_quick_half { 108.0 } else { 126.0 }
    } else if wp.show_quick_half {
        114.0
    } else {
        132.0
    };
    let half_w = if area.w < 380.0 { 60.0 } else { 68.0 };
    pill_button(cv, app, R::new(btn_x, area.bottom() - 34.0, btn_w, 32.0), &label, Hit::Drink, true);
    let mut ax = btn_x + btn_w + 6.0;
    if wp.show_quick_half {
        pill_button(cv, app, R::new(ax, area.bottom() - 34.0, half_w, 32.0), "+500", Hit::DrinkHalf, false);
        ax += half_w + 6.0;
    }
    if wp.show_undo {
        icon_button(cv, app, ax + 14.0, area.bottom() - 18.0, 12.0, icon::UNDO, Hit::WaterUndo, DIM);
    }

    // Skip hourly query and chart completely when Compact Gauge layout or vertical mode is selected.
    if wp.layout == 1 || area.w < 380.0 {
        return;
    }
    let chart_x = if wp.layout == 2 { area.x + 258.0 } else { area.x + 320.0 };
    let chart = R::new(chart_x, area.y + 4.0, area.right() - chart_x, area.h - 26.0);
    let hours = app.water.by_hour(now);
    let (h0, h1) = (app.cfg.water_start_hour.min(23) as usize, (app.cfg.water_end_hour.max(app.cfg.water_start_hour + 1)).min(24) as usize);
    let span = (h1 - h0).max(1);
    let peak = hours[h0..h1].iter().copied().max().unwrap_or(0).max(app.cfg.glass_ml * 2);
    let scale_top = ((peak + 99) / 100 * 100) as f32;
    if wp.show_scale_label {
        cv.text(&format!("{} ml", scale_top as u32), R::new(chart.x, chart.y - 4.0, 60.0, 14.0), 10.0, 500, C::WHITE.a(0.35), Align::Left);
    }
    let gx = chart.x + 4.0;
    let gw = chart.w - 4.0;
    let slot = gw / span as f32;
    let current = Local::now().hour() as usize;
    let bar_max_h = chart.h - 18.0;
    if wp.show_goal_pace {
        let pace = (goal as f32 / span as f32 / scale_top).clamp(0.05, 0.95);
        let py = chart.bottom() - bar_max_h * pace;
        cv.line(gx, py, chart.right(), py, blue.a(0.35), 1.0);
    }
    for (k, h) in (h0..h1).enumerate() {
        let v = hours[h] as f32 / scale_top;
        let bh = bar_max_h * v;
        let x = gx + k as f32 * slot + slot * 0.18;
        let bw = (slot * 0.64).max(3.0);
        let floor = chart.bottom();
        cv.fill_rrect(R::new(x, floor - bar_max_h, bw, bar_max_h), bw / 2.0, C::WHITE.a(0.05));
        if bh > 0.5 {
            cv.fill_rrect(R::new(x, floor - bh.max(bw), bw, bh.max(bw)), bw / 2.0, if h == current { blue } else { blue.a(0.55) });
        }
        if wp.show_hour_labels && (h - h0) % 3 == 0 {
            cv.text(&format!("{h:02}"), R::new(x - 8.0, floor + 4.0, bw + 16.0, 14.0), 10.0, 500, C::WHITE.a(0.4), Align::Center);
        }
    }
}

// ------------------------------------------------------------------ shelf

fn thumbnail(cv: &Canvas, app: &mut App, path: &std::path::Path) -> Option<ID2D1Bitmap> {
    let key = path.display().to_string();
    if let Some(b) = app.notch.bitmaps.get(&key) {
        return b.clone();
    }
    let bmp = (|| unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
        let hbmp = factory.GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK).ok()?;
        let wic = app.gfx.wic.CreateBitmapFromHBITMAP(hbmp, windows::Win32::Graphics::Gdi::HPALETTE::default(), WICBitmapUsePremultipliedAlpha);
        let _ = DeleteObject(hbmp.into());
        let source: IWICBitmapSource = wic.ok()?.cast().ok()?;
        let source = app.gfx.to_pbgra(&source)?;
        cv.create_bitmap(&source)
    })();
    app.notch.bitmaps.insert(key, bmp.clone());
    bmp
}

pub fn shelf(cv: &mut Canvas, app: &mut App, area: R) {
    if app.notch.shelf_clear.target == 0.0 && app.notch.shelf_clear.value < 0.04 {
        app.shelf.items.clear();
        app.notch.shelf_sel.clear();
        app.notch.bitmaps.clear();
        app.notch.shelf_clear.snap(1.0);
        app.notch.shelf_scroll.snap(0.0);
        app.save_shelf();
    }
    let sp = app.cfg.pages.shelf.clone();
    let count = app.shelf.items.len();
    let accent = accent(app);
    let vertical = area.w < 380.0;
    let mut top_y = area.y;
    let mut right_edge = area.right();
    if count > 0 && !app.notch.drag_over {
        let mut x = area.right();
        if sp.show_clear_btn {
            let clear_w = if vertical { 50.0 } else { 62.0 };
            x -= clear_w;
            pill_button(cv, app, R::new(x, area.y - 4.0, clear_w, 24.0), "Clear", Hit::ShelfClear, false);
            x -= 6.0;
        }
        let sel_label = if app.notch.shelf_selecting { "Done" } else { "Select" };
        let sw = if vertical { 54.0 } else { 66.0 };
        x -= sw;
        pill_button(cv, app, R::new(x, area.y - 4.0, sw, 24.0), sel_label, Hit::ShelfSelect, app.notch.shelf_selecting);
        if !app.notch.shelf_sel.is_empty() {
            let label = format!("Remove {}", app.notch.shelf_sel.len());
            let rw = app.gfx.text_width(&label, 12.5, 600) + if vertical { 16.0 } else { 26.0 };
            x -= rw + 6.0;
            pill_button(cv, app, R::new(x, area.y - 4.0, rw, 24.0), &label, Hit::ShelfRemove, false);
        }
        right_edge = x - 6.0;
        top_y = area.y + 28.0;
    }
    if sp.show_header_count {
        let header = format!("{count} item{}", if count == 1 { "" } else { "s" });
        cv.text(&header, R::new(area.x, area.y - 2.0, (right_edge - area.x).max(28.0), 20.0), 12.0, 500, DIM, Align::Left);
        top_y = area.y + 28.0;
    }
    let list = R::new(area.x, top_y, area.w, area.bottom() - top_y);
    if count == 0 || app.notch.drag_over {
        let zone = list.inset(0.0, 2.0);
        let hot = app.notch.drag_over;
        cv.fill_rrect(zone, 16.0, if hot { accent.a(0.16) } else { C::WHITE.a(0.04) });
        dashed_rrect(cv, zone, 16.0, if hot { accent } else { C::WHITE.a(0.22) });
        let (title, sub) = if hot { ("Release to add", "Files stay where they are") } else { ("Drop files here", "Drag out anytime  ·  click to open") };
        cv.glyph(icon::FOLDER, zone.cx(), zone.cy() - if sp.show_empty_hint { 22.0 } else { 10.0 }, 18.0, if hot { accent } else { DIM });
        cv.text(title, R::new(zone.x, zone.cy() - 6.0, zone.w, 20.0), 13.0, 650, C::WHITE, Align::Center);
        if sp.show_empty_hint {
            cv.text(sub, R::new(zone.x, zone.cy() + 13.0, zone.w, 16.0), 11.5, 500, DIM, Align::Center);
        }
        return;
    }
    if sp.layout == 2 {
        // List View: clone only the up to 4 rendered items.
        let items: Vec<_> = app.shelf.items.iter().take(4).cloned().collect();
        let row_h = 30.0;
        for (i, item) in items.iter().enumerate() {
            let r = R::new(list.x, list.y + i as f32 * row_h, list.w, row_h - 4.0);
            let h = Hit::ShelfItem(i);
            hit(app, r, h);
            let selected = app.notch.shelf_sel.contains(&i);
            cv.fill_rrect(r, 8.0, if selected { accent.a(0.22) } else if hovered(app, h) { C::WHITE.a(0.1) } else { C::WHITE.a(0.05) });
            match &item {
                ShelfItem::File { path } => {
                    cv.glyph(if path.is_dir() { icon::FOLDER } else { icon::DOCUMENT }, r.x + 14.0, r.cy(), 12.0, accent);
                    cv.text(&sys::file_name(path), R::new(r.x + 28.0, r.y, r.w - 110.0, r.h), 12.0, 600, C::WHITE, Align::Left);
                    let meta = if path.is_dir() {
                        "Folder".to_string()
                    } else if sp.show_extensions {
                        path.extension().and_then(|e| e.to_str()).map(|e| e.to_uppercase()).unwrap_or_else(|| "File".into())
                    } else if app.cfg.shelf_show_sizes {
                        sys::file_size(path).map(sys::human_size).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    cv.text(&meta, R::new(r.right() - 78.0, r.y, 68.0, r.h), 10.5, 500, DIM, Align::Right);
                }
                ShelfItem::Text { text } => {
                    cv.glyph(icon::TEXT, r.x + 14.0, r.cy(), 11.0, accent);
                    let flat = text.replace(['\n', '\r'], " ");
                    cv.text(&flat, R::new(r.x + 28.0, r.y, r.w - 40.0, r.h), 12.0, 500, C::WHITE.a(0.85), Align::Left);
                }
            }
        }
        return;
    }

    let tile_w = match sp.tile_size {
        0 => 92.0,
        2 => 132.0,
        _ => TILE_W,
    };
    let vertical_grid = area.w < 380.0;
    let scroll = app.notch.shelf_scroll.value;
    let squeeze = app.notch.shelf_clear.value.clamp(0.0, 1.0);
    cv.push_clip_rrect(list.inset(-2.0, -2.0), 12.0, 1.0);
    for i in 0..count {
        let (tile, stagger) = if vertical_grid {
            let cols = 2usize;
            let gap = 8.0;
            let cw = (list.w - gap) / cols as f32;
            let ch = 112.0;
            let col = i % cols;
            let row = i / cols;
            let stagger = (squeeze * 1.6 - i as f32 * 0.04).clamp(0.0, 1.0);
            let y = list.y + row as f32 * (ch + gap) - scroll + (1.0 - stagger) * 20.0;
            if y > list.bottom() || y + ch < list.y {
                continue;
            }
            (R::new(list.x + col as f32 * (cw + gap), y, cw, ch), stagger)
        } else if sp.layout == 1 {
            // Compact 2-row Grid
            let col = i / 2;
            let row = i % 2;
            let x = list.x + col as f32 * (tile_w + 8.0) - scroll;
            if x > list.right() || x + tile_w < list.x {
                continue;
            }
            let h = (list.h - 8.0) / 2.0;
            let stagger = (squeeze * 1.6 - i as f32 * 0.04).clamp(0.0, 1.0);
            (R::new(x, list.y + row as f32 * (h + 8.0) + (1.0 - stagger) * 20.0, tile_w, h), stagger)
        } else {
            let x = list.x + i as f32 * (tile_w + 10.0) - scroll;
            if x > list.right() || x + tile_w < list.x {
                continue;
            }
            let stagger = (squeeze * 1.6 - i as f32 * 0.04).clamp(0.0, 1.0);
            (R::new(x, list.y + (1.0 - stagger) * 30.0, tile_w, list.h), stagger)
        };
        let item = app.shelf.items[i].clone();
        let h = Hit::ShelfItem(i);
        hit(app, tile, h);
        let selected = app.notch.shelf_sel.contains(&i);
        cv.push_opacity(stagger);
        let bg = if selected { accent.a(0.22) } else if hovered(app, h) { C::WHITE.a(0.1) } else { C::WHITE.a(0.05) };
        cv.fill_rrect(tile, 14.0, bg);
        if selected {
            cv.stroke_rrect(tile.inset(0.5, 0.5), 14.0, accent, 1.5);
        }
        match &item {
            ShelfItem::File { path } => {
                if sp.layout == 1 {
                    cv.glyph(if path.is_dir() { icon::FOLDER } else { icon::DOCUMENT }, tile.x + 16.0, tile.cy(), 14.0, accent);
                    cv.text(&sys::file_name(path), R::new(tile.x + 28.0, tile.y, tile.w - 36.0, tile.h), 11.0, 600, C::WHITE, Align::Left);
                } else {
                    let thumb = R::centered(tile.cx(), tile.y + 34.0, 46.0, 46.0);
                    let bmp = if sp.show_thumbnails { thumbnail(cv, app, path) } else { None };
                    match bmp {
                        Some(b) => cv.bitmap_cover(&b, thumb, 8.0, 1.0),
                        None => cv.glyph(if path.is_dir() { icon::FOLDER } else { icon::DOCUMENT }, thumb.cx(), thumb.cy(), 24.0, DIM),
                    }
                    cv.text(&sys::file_name(path), R::new(tile.x + 8.0, tile.y + 62.0, tile.w - 16.0, 16.0), 11.5, 600, C::WHITE, Align::Center);
                    let meta = if path.is_dir() {
                        "Folder".to_string()
                    } else if sp.show_extensions && !app.cfg.shelf_show_sizes {
                        path.extension().and_then(|e| e.to_str()).map(|e| e.to_uppercase()).unwrap_or_default()
                    } else if app.cfg.shelf_show_sizes {
                        sys::file_size(path).map(sys::human_size).unwrap_or_else(|| "Missing".to_string())
                    } else {
                        String::new()
                    };
                    if !meta.is_empty() {
                        cv.text(&meta, R::new(tile.x + 8.0, tile.y + 78.0, tile.w - 16.0, 14.0), 10.5, 500, DIM, Align::Center);
                    }
                }
            }
            ShelfItem::Text { text } => {
                cv.glyph(icon::TEXT, tile.x + 18.0, tile.y + 18.0, 11.0, accent);
                cv.text("Text", R::new(tile.x + 30.0, tile.y + 10.0, 60.0, 16.0), 10.5, 650, DIM, Align::Left);
                let preview: String = text.chars().take(90).collect();
                cv.wrapped(&preview, R::new(tile.x + 10.0, tile.y + 32.0, tile.w - 20.0, tile.h - 40.0), 11.0, 500, C::WHITE.a(0.85), Align::Left);
            }
        }
        if app.notch.shelf_selecting || selected {
            let (bx, by) = (tile.right() - 14.0, tile.y + 14.0);
            cv.fill_circle(bx, by, 8.0, if selected { accent } else { C::BLACK.a(0.5) });
            cv.stroke_circle(bx, by, 8.0, C::WHITE.a(0.7), 1.2);
            if selected {
                cv.glyph(icon::CHECK, bx, by, 8.0, readable_on(accent));
            }
        }
        cv.pop();
    }
    cv.pop();
}

fn dashed_rrect(cv: &Canvas, r: R, radius: f32, c: C) {
    // Dashes along the straight edges only; rounded corners stay solid for a calm look.
    let dash = 7.0;
    let gap = 6.0;
    let mut x = r.x + radius;
    while x < r.right() - radius {
        let e = (x + dash).min(r.right() - radius);
        cv.line(x, r.y, e, r.y, c, 1.4);
        cv.line(x, r.bottom(), e, r.bottom(), c, 1.4);
        x += dash + gap;
    }
    let mut y = r.y + radius;
    while y < r.bottom() - radius {
        let e = (y + dash).min(r.bottom() - radius);
        cv.line(r.x, y, r.x, e, c, 1.4);
        cv.line(r.right(), y, r.right(), e, c, 1.4);
        y += dash + gap;
    }
    use std::f32::consts::FRAC_PI_2 as Q;
    for (cx, cy, a) in [
        (r.x + radius, r.y + radius, 3.0 * Q),
        (r.right() - radius, r.y + radius, 0.0),
        (r.right() - radius, r.bottom() - radius, Q),
        (r.x + radius, r.bottom() - radius, 2.0 * Q),
    ] {
        cv.arc(cx, cy, radius, a, a + Q, c, 1.4);
    }
}

// ------------------------------------------------------------------ to-do

pub fn visible_todo_count(app: &App) -> usize {
    app.todos.items.iter()
        .filter(|t| app.cfg.todo_show_done || !t.done)
        .filter(|t| app.notch.task_day.is_none_or(|day| t.day() == Some(day)))
        .count()
}

pub fn visible_todos(app: &App) -> Vec<Todo> {
    let mut v: Vec<Todo> = app.todos.items.iter()
        .filter(|t| app.cfg.todo_show_done || !t.done)
        .filter(|t| app.notch.task_day.is_none_or(|day| t.day() == Some(day)))
        .cloned().collect();
    if app.notch.task_day.is_some() {
        v.sort_by_key(|t| (t.done, t.due.is_some(), t.due, t.id));
    } else {
        match app.cfg.pages.todo.sort_mode {
            0 => {} // Added order: zero sorting
            1 => v.sort_by_key(|t| (t.due.is_none(), t.due.unwrap_or(i64::MAX), t.done)),
            _ => v.sort_by_key(|t| (t.done, t.due.is_none(), t.due.unwrap_or(i64::MAX))),
        }
    }
    v
}

fn due_label(app: &App, due: i64, now: i64) -> String {
    let dt = store::local(due);
    let time = sys::format_time(&dt, app.cfg.clock_format);
    let day = store::day_of(due);
    let today = store::day_of(now);
    if day == today {
        time
    } else if Some(day) == today.succ_opt() {
        format!("Tomorrow {time}")
    } else {
        format!("{} {time}", dt.format("%a %-d"))
    }
}

pub fn todo(cv: &mut Canvas, app: &mut App, area: R) {
    let tp = app.cfg.pages.todo.clone();
    let now = store::now();
    let vertical = area.w < 380.0;
    let area = if let Some(day) = app.notch.task_day {
        let date = if vertical { day.format("%a, %-d %b").to_string() } else { day.format("%A, %-d %B %Y").to_string() };
        let label = if day == store::day_of(now) { format!("Today · {date}") } else { date };
        let (all_w, cal_w, all_txt, cal_txt) = if vertical { (44.0, 74.0, "All", "Calendar") } else { (70.0, 108.0, "All tasks", "Back to Calendar") };
        let btns_w = all_w + cal_w + 14.0;
        cv.text(&label, R::new(area.x, area.y - 4.0, (area.w - btns_w).max(40.0), 22.0), 13.0, 650, C::WHITE, Align::Left);
        pill_button(cv, app, R::new(area.right() - all_w - cal_w - 8.0, area.y - 4.0, all_w, 22.0), all_txt, Hit::TodoAll, false);
        pill_button(cv, app, R::new(area.right() - cal_w, area.y - 4.0, cal_w, 22.0), cal_txt, Hit::TodoCalendar, false);
        R::new(area.x, area.y + 28.0, area.w, area.h - 28.0)
    } else { area };
    let (done, total) = if let Some(day) = app.notch.task_day {
        let tasks = app.todos.on_day(day);
        (tasks.iter().filter(|t| t.done).count(), tasks.len())
    } else {
        app.todos.today_progress(now)
    };
    let accent = accent(app);
    let progress = if vertical {
        format!("{done}/{total}")
    } else if app.notch.task_day.is_some() {
        format!("{done}/{total} done")
    } else {
        format!("{done}/{total} done today")
    };
    let progress_x = if app.notch.task_day.is_some() {
        icon_button(cv, app, area.x + 10.0, area.y + 8.0, 9.0, icon::LEFT, Hit::TodoDayStep(-1), DIM);
        icon_button(cv, app, area.x + 36.0, area.y + 8.0, 9.0, icon::RIGHT, Hit::TodoDayStep(1), DIM);
        area.x + 56.0
    } else { area.x };
    let mut header_on = app.notch.task_day.is_some();
    let (done_w, add_w) = if vertical { (76.0, 84.0) } else { (90.0, 102.0) };
    let mut left_limit = area.right();
    if app.notch.task_day.is_none() && tp.show_add_bar {
        pill_button(cv, app, R::new(area.right() - add_w, area.y - 4.0, add_w, 24.0), "+ Add task", Hit::TodoAdd, false);
        left_limit = area.right() - add_w - 6.0;
        header_on = true;
    }
    if tp.show_done_toggle {
        let eye = if app.cfg.todo_show_done { "Hide done" } else { "Show done" };
        let eye_x = if app.notch.task_day.is_none() && tp.show_add_bar {
            area.right() - add_w - 6.0 - done_w
        } else {
            area.right() - done_w
        };
        pill_button(cv, app, R::new(eye_x, area.y - 4.0, done_w, 24.0), eye, Hit::ShowDone, false);
        left_limit = eye_x - 6.0;
        header_on = true;
    }
    if tp.show_progress {
        cv.text(&progress, R::new(progress_x, area.y - 2.0, (left_limit - progress_x).max(24.0), 20.0), 12.0, 500, DIM, Align::Left);
        header_on = true;
    }

    let editing_due = app.notch.due_edit.is_some() || matches!(app.notch.field.as_ref().map(|f| &f.target), Some(EditTarget::NewTask | EditTarget::ReminderTime));
    let bottom_h = if !tp.show_add_bar && !editing_due { 0.0 } else if app.notch.task_error.is_some() { 96.0 } else if editing_due { 72.0 } else { 36.0 };
    let top_pad = if header_on { 26.0 } else { 0.0 };
    let list = R::new(area.x - 6.0, area.y + top_pad, area.w + 12.0, area.h - top_pad - bottom_h);
    let todos = visible_todos(app);
    if todos.is_empty() {
        let msg = if let Some(day) = app.notch.task_day {
            if app.todos.on_day(day).is_empty() { "No tasks for this day." } else { "All tasks for this day are done." }
        } else if app.todos.items.is_empty() { "Nothing to do yet. Add your first task." } else { "All done. Nice work." };
        cv.text(msg, list, 12.5, 500, DIM, Align::Center);
    }

    let row_step = if tp.layout == 1 { 24.0 } else { TODO_ROW };
    let max_scroll = views::todo_overflow(app);
    if app.notch.todo_scroll.target > max_scroll {
        app.notch.todo_scroll.set(max_scroll);
    }
    let scroll = app.notch.todo_scroll.value;
    cv.push_clip_rrect(list, 10.0, 1.0);
    let today_end = store::at_local(store::day_of(now).succ_opt().unwrap_or_else(|| store::day_of(now)), 0, 0);
    let (mut left_i, mut right_i) = (0usize, 0usize);
    let col_w = (list.w - 10.0) / 2.0;
    for (k, t) in todos.iter().enumerate() {
        let row = if tp.layout == 2 && app.notch.task_day.is_none() {
            let is_today = t.due.is_some_and(|d| d < today_end);
            let (col_x, idx) = if is_today {
                let c = left_i;
                left_i += 1;
                (list.x, c)
            } else {
                let c = right_i;
                right_i += 1;
                (list.x + col_w + 10.0, c)
            };
            let y = list.y + idx as f32 * row_step - scroll;
            if y + row_step < list.y || y > list.bottom() { continue; }
            R::new(col_x, y, col_w, row_step - 3.0)
        } else {
            let y = list.y + k as f32 * row_step - scroll;
            if y + row_step < list.y || y > list.bottom() {
                continue;
            }
            R::new(list.x, y, list.w, row_step - 3.0)
        };
        let color = C::hex(TODO_COLORS[t.color % TODO_COLORS.len()]);
        let row_hit = R::new(row.x, row.y.max(list.y), row.w, row.bottom().min(list.bottom()) - row.y.max(list.y));
        hit(app, row_hit, Hit::TodoRow(t.id));
        let row_hover = app.notch.hover.is_some_and(|h| {
            matches!(h, Hit::TodoRow(i) | Hit::TodoTitle(i) | Hit::TodoCheck(i) | Hit::TodoDue(i) | Hit::TodoDelete(i) | Hit::TodoColor(i) if i == t.id)
        });
        let renaming = app.notch.field.as_ref().is_some_and(|f| f.target == EditTarget::Rename(t.id));
        let selected = app.notch.due_edit == Some(t.id) || renaming;
        let show_controls = row_hover || selected;
        if show_controls {
            cv.fill_rrect(row, 9.0, C::WHITE.a(0.06));
        }
        if tp.show_color_tags {
            let tag = R::new(row.x + 6.0, row.y + 5.0, 4.0, row.h - 10.0);
            hit(app, tag.inset(-4.0, 0.0), Hit::TodoColor(t.id));
            cv.fill_rrect(tag, 2.0, color);
        }
        let check_x = row.x + if tp.show_color_tags { 26.0 } else { 18.0 };
        let (cx, cy) = (check_x, row.cy());
        hit(app, R::centered(cx, cy, 24.0, 24.0), Hit::TodoCheck(t.id));
        if t.done {
            cv.fill_circle(cx, cy, 7.5, color);
            cv.glyph(icon::CHECK, cx, cy, 9.0, readable_on(color));
        } else {
            cv.stroke_circle(cx, cy, 7.0, if hovered(app, Hit::TodoCheck(t.id)) { color } else { color.a(0.7) }, 1.6);
        }
        let overdue = tp.show_overdue_highlight && !t.done && t.due.is_some_and(|d| d <= now);
        let due_text = if tp.show_due_chips {
            t.due.map(|d| {
                if app.notch.task_day.is_some() { sys::format_time(&store::local(d), app.cfg.clock_format) } else { due_label(app, d, now) }
            }).unwrap_or_else(|| {
                if let Some(day) = t.day() {
                    if app.notch.task_day.is_some() { "No reminder".into() } else { day.format("%a %-d %b").to_string() }
                } else if show_controls { "+ Time".into() } else { String::new() }
            })
        } else {
            String::new()
        };
        let dw = if due_text.is_empty() { 0.0 } else { app.gfx.text_width(&due_text, 11.0, 600) + 18.0 };
        let del_x = row.right() - 16.0;
        let chip = R::new(del_x - 18.0 - dw, row.cy() - 10.0, dw, 20.0);
        if dw > 0.0 {
            hit(app, chip, Hit::TodoDue(t.id));
            let bg = if overdue { C::hex(0xFF6B5A).a(0.22) } else if hovered(app, Hit::TodoDue(t.id)) { SUBTLE } else { FAINT };
            cv.fill_rrect(chip, 10.0, bg);
            cv.text(&due_text, chip, 11.0, 600, if overdue { C::hex(0xFF8A7A) } else { DIM }, Align::Center);
        }
        if show_controls {
            icon_button(cv, app, del_x, row.cy(), 9.0, icon::DELETE, Hit::TodoDelete(t.id), DIM);
        }
        let title_x = check_x + 16.0;
        let title_r = R::new(title_x, row.y, (chip.x - 8.0) - title_x, row.h);
        let renaming = app.notch.field.as_ref().filter(|f| f.target == EditTarget::Rename(t.id)).cloned();
        let font_sz = if tp.layout == 1 { 12.0 } else { 13.0 };
        match renaming {
            Some(f) => views::draw_field(cv, app, title_r.inset(0.0, 2.0), &f, "Task name"),
            None => {
                hit(app, title_r, Hit::TodoTitle(t.id));
                let col = if t.done { C::WHITE.a(0.38) } else { C::WHITE };
                cv.text(&t.title, title_r, font_sz, 550, col, Align::Left);
                if t.done && tp.strikethrough_done {
                    let tw = app.gfx.text_width(&t.title, font_sz, 550).min(title_r.w);
                    cv.line(title_r.x, title_r.cy() + 0.5, title_r.x + tw, title_r.cy() + 0.5, C::WHITE.a(0.38), 1.2);
                }
            }
        }
    }
    cv.pop();

    if !tp.show_add_bar && !editing_due {
        return;
    }
    let y = area.bottom() - 30.0;
    if editing_due {
        due_picker(cv, app, R::new(area.x, area.bottom() - 66.0, area.w, 28.0), now);
    }
    if let Some(error) = &app.notch.task_error {
        cv.text(error, R::new(area.x, area.bottom() - 90.0, area.w, 20.0), 11.0, 500, C::hex(0xFFB020), Align::Left);
    }
    if tp.show_add_bar {
        let field = app.notch.field.clone().filter(|f| f.target == EditTarget::NewTask)
            .or_else(|| app.notch.time_return.clone().filter(|f| f.target == EditTarget::NewTask));
        let fr = R::new(area.x + 30.0, y, area.w - 96.0, 30.0);
        pill_button(cv, app, R::new(area.right() - 58.0, y + 2.0, 58.0, 26.0), "Add", Hit::TodoAdd, false);
        let color = C::hex(TODO_COLORS[app.notch.new_color % TODO_COLORS.len()]);
        icon_button(cv, app, area.x + 11.0, y + 15.0, 7.0, '\u{25CF}', Hit::NewColor, color);
        cv.fill_circle(area.x + 11.0, y + 15.0, 6.0, color);
        match field {
            Some(f) => {
                let hint = match app.notch.new_due {
                    Some(d) => format!("New task  ·  reminder {}", due_label(app, d, now)),
                    None => "New task, press Enter to add".to_string(),
                };
                if app.notch.field.as_ref().is_some_and(|field| field.target == EditTarget::ReminderTime) {
                    cv.fill_rrect(fr, 9.0, C::WHITE.a(0.05));
                    cv.text(if f.text.is_empty() { "Task name…" } else { &f.text }, fr.inset(12.0, 0.0), 12.5, 500, DIM, Align::Left);
                    hit(app, fr, Hit::TodoField);
                } else {
                    views::draw_field(cv, app, fr, &f, &hint);
                }
            }
            None => {
                hit(app, fr, Hit::TodoField);
                cv.fill_rrect(fr, 9.0, if hovered(app, Hit::TodoField) { C::WHITE.a(0.09) } else { C::WHITE.a(0.05) });
                cv.text("Add a task...", fr.inset(12.0, 0.0), 12.5, 500, C::WHITE.a(0.35), Align::Left);
            }
        }
    }
    let _ = accent;
}

fn due_picker(cv: &mut Canvas, app: &mut App, r: R, now: i64) {
    if let Some(day) = views::reminder_day(app) {
        let current = views::current_due(app);
        cv.text("Reminder", R::new(r.x, r.y, 66.0, r.h), 11.5, 600, DIM, Align::Left);
        if current.is_none() {
            pill_chip(cv, app, R::new(r.x + 72.0, r.y, 112.0, r.h), "Add reminder", Hit::DueEnable);
            let note = if day < store::day_of(now) { "Off · past day" } else { "Off · no notification" };
            cv.text(note, R::new(r.x + 196.0, r.y, r.w - 196.0, r.h), 11.5, 500, DIM, Align::Left);
        } else {
            cv.text("On", R::new(r.x + 72.0, r.y, 48.0, r.h), 11.5, 600, accent(app), Align::Left);
            icon_button(cv, app, r.x + 142.0, r.cy(), 9.0, '\u{E738}', Hit::DueStep(-1), C::WHITE);
            let time_r = R::new(r.x + 160.0, r.y, 126.0, r.h);
            if let Some(field) = app.notch.field.clone().filter(|f| f.target == EditTarget::ReminderTime) {
                views::draw_field(cv, app, time_r, &field, "09:00 or 2:30 pm");
            } else {
                let label = sys::format_time(&store::local(current.unwrap()), app.cfg.clock_format);
                pill_chip(cv, app, time_r, &label, Hit::DueTime);
            }
            icon_button(cv, app, r.x + 306.0, r.cy(), 9.0, icon::ADD, Hit::DueStep(1), C::WHITE);
            let editing = app.notch.field.as_ref().is_some_and(|f| f.target == EditTarget::ReminderTime);
            let (label, action) = if editing { ("Set time", Hit::DueTime) } else { ("Turn off", Hit::DueClear) };
            pill_chip(cv, app, R::new(r.right() - 76.0, r.y, 76.0, r.h), label, action);
        }
        return;
    }
    let mut x = r.x;
    for (k, label) in views::DUE_CHIPS.iter().enumerate() {
        let w = app.gfx.text_width(label, 11.5, 600) + 22.0;
        pill_chip(cv, app, R::new(x, r.y, w, r.h), label, Hit::DueChip(k as u8));
        x += w + 6.0;
    }
    let current = match app.notch.due_edit {
        Some(id) => app.todos.get(id).and_then(|t| t.due),
        None => app.notch.new_due,
    };
    let label = current.map(|d| due_label(app, d, now)).unwrap_or_else(|| "No time".to_string());
    let right = r.right();
    icon_button(cv, app, right - 12.0, r.cy(), 9.0, icon::CLOSE, Hit::DueClear, DIM);
    icon_button(cv, app, right - 40.0, r.cy(), 9.0, icon::ADD, Hit::DueStep(1), C::WHITE);
    let lw = app.gfx.text_width(&label, 12.0, 650) + 16.0;
    cv.text(&label, R::new(right - 56.0 - lw, r.y, lw, r.h), 12.0, 650, C::WHITE, Align::Center);
    icon_button(cv, app, right - 72.0 - lw, r.cy(), 9.0, '\u{E738}', Hit::DueStep(-1), C::WHITE);
}

fn pill_chip(cv: &Canvas, app: &mut App, r: R, label: &str, h: Hit) {
    hit(app, r, h);
    cv.fill_rrect(r, r.h / 2.0, if hovered(app, h) { SUBTLE } else { FAINT });
    cv.text(label, r, 11.5, 600, C::WHITE, Align::Center);
}

// ------------------------------------------------------------------ calendar

/// Calendar events that touch a local day.
fn events_on(app: &App, day: NaiveDate) -> impl Iterator<Item = &CalEvent> {
    let from = store::at_local(day, 0, 0);
    let to = store::at_local(day.succ_opt().unwrap_or(day), 0, 0);
    app.calendar.iter().filter(move |e| e.start < to && (e.end > from || e.start >= from))
}

const WEEKDAYS_MON: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const WEEKDAYS_SUN: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

pub fn calendar(cv: &mut Canvas, app: &mut App, area: R) {
    let cp = app.cfg.pages.calendar.clone();
    let accent = accent(app);
    let today = crate::notch::today();

    let panel = if cp.layout == 1 {
        // Agenda Only
        R::new(area.x, area.y - 6.0, area.w, area.h + 8.0)
    } else {
        let vertical_cal = area.w < 380.0;
        let grid_w = if vertical_cal { area.w } else { 300.0 };
        let grid_bottom = if vertical_cal { area.y + 195.0 } else { area.bottom() };
        let (grid_x, panel_r) = if vertical_cal {
            (area.x, R::new(area.x, grid_bottom + 6.0, area.w, (area.bottom() - grid_bottom - 6.0).max(40.0)))
        } else if cp.layout == 2 {
            let pw = area.w - grid_w - 24.0;
            (area.x + pw + 24.0, R::new(area.x, area.y - 6.0, pw, area.h + 8.0))
        } else {
            let px = area.x + grid_w + 24.0;
            (area.x, R::new(px, area.y - 6.0, area.right() - px, area.h + 8.0))
        };

        let (year, month) = app.notch.cal_month;
        cv.display(&sys::month_name(year, month), R::new(grid_x, area.y - 4.0, (grid_w - 86.0).max(80.0), 22.0), 15.0, 700, C::WHITE, Align::Left);
        icon_button(cv, app, grid_x + grid_w - 72.0, area.y + 7.0, 10.0, icon::LEFT, Hit::CalPrev, C::WHITE);
        let today_r = R::centered(grid_x + grid_w - 42.0, area.y + 7.0, 40.0, 18.0);
        hit(app, today_r, Hit::CalToday);
        let today_bg = if hovered(app, Hit::CalToday) { accent.a(0.30) } else { accent.a(0.18) };
        cv.fill_rrect(today_r, 9.0, today_bg);
        cv.text("Today", today_r, 10.5, 650, views::readable_tint(cv, accent), Align::Center);
        icon_button(cv, app, grid_x + grid_w - 12.0, area.y + 7.0, 10.0, icon::RIGHT, Hit::CalNext, C::WHITE);

        let monday = app.cfg.week_starts_monday;
        let names = if monday { WEEKDAYS_MON } else { WEEKDAYS_SUN };
        let cw = grid_w / 7.0;
        let top = area.y + 26.0;
        for (i, n) in names.iter().enumerate() {
            cv.text(n, R::new(grid_x + i as f32 * cw, top, cw, 16.0), 10.5, 600, C::WHITE.a(0.4), Align::Center);
        }
        let cells = store::month_grid(year, month, monday);
        let rows = cells.len() / 7;
        let ch = ((grid_bottom - top - 18.0) / rows as f32).min(28.0);
        for (k, cell) in cells.iter().enumerate() {
            let Some(d) = cell else { continue };
            let (col, row) = (k % 7, k / 7);
            let r = R::new(grid_x + col as f32 * cw, top + 18.0 + row as f32 * ch, cw, ch);
            let h = Hit::CalDay(*d);
            hit(app, r, h);
            let (cx, cy) = (r.cx(), r.cy() - 1.0);
            let selected = *d == app.notch.cal_sel;
            if selected {
                cv.fill_circle(cx, cy, 11.5, accent);
            } else if hovered(app, h) {
                cv.fill_circle(cx, cy, 11.5, FAINT);
            }
            if *d == today && !selected {
                cv.stroke_circle(cx, cy, 11.5, accent, 1.4);
            }
            let weekend = cp.dim_weekends && d.weekday().number_from_monday() >= 6;
            let fg = if selected { readable_on(accent) } else if weekend { DIM } else { C::WHITE };
            cv.text(&d.day().to_string(), R::centered(cx, cy, 24.0, 18.0), 11.5, 600, fg, Align::Center);
            if app.cfg.calendar_dots {
                let on_dot = readable_on(accent);
                let dots = [(app.todos.has_tasks_on(*d), if selected { on_dot } else { accent }), (events_on(app, *d).next().is_some(), if selected { on_dot } else { EVENT_COLOR })];
                let n = dots.iter().filter(|(on, _)| *on).count() as f32;
                let mut dx = cx - (n - 1.0) * 2.5;
                for (on, color) in dots {
                    if on {
                        cv.fill_circle(dx, cy + 9.5, 1.8, color);
                        dx += 5.0;
                    }
                }
            }
        }
        panel_r
    };

    // Day agenda
    cv.fill_rrect(panel, 16.0, C::WHITE.a(0.05));
    let sel = app.notch.cal_sel;
    let title = if sel == today { "Today".to_string() } else { sel.format("%A %-d %B").to_string() };
    cv.display(&title, R::new(panel.x + 16.0, panel.y + 10.0, panel.w - 70.0, 20.0), 13.5, 700, C::WHITE, Align::Left);
    if cp.show_add_btn {
        pill_button(cv, app, R::new(panel.right() - 66.0, panel.y + 9.0, 54.0, 22.0), "+ Add", Hit::CalAdd, false);
    }
    let events: Vec<CalEvent> = if cp.show_events { events_on(app, sel).cloned().collect() } else { Vec::new() };
    let tasks: Vec<Todo> = if cp.show_tasks {
        app.todos.on_day(sel).into_iter().filter(|t| cp.show_done_tasks || !t.done).cloned().collect()
    } else {
        Vec::new()
    };
    if tasks.is_empty() && events.is_empty() {
        cv.text("Nothing on this day", R::new(panel.x, panel.y + 40.0, panel.w, panel.h - 50.0), 12.0, 500, DIM, Align::Center);
        return;
    }
    let max_rows = cp.agenda_rows;
    let row_step = if max_rows >= 8 { 20.0 } else { 27.0 };
    let mut y = panel.y + 40.0;
    let day_start = store::at_local(sel, 0, 0);
    let title_x = if cp.show_event_times { 112.0 } else { 28.0 };
    for e in events.iter().take(max_rows) {
        let r = R::new(panel.x + 10.0, y, panel.w - 20.0, row_step - 1.0);
        cv.fill_rrect(R::new(r.x + 10.0, r.y + 5.0, 4.0, r.h - 10.0), 2.0, EVENT_COLOR);
        if cp.show_event_times {
            let time = if e.all_day || e.start < day_start { "All day".to_string() } else { sys::format_time(&store::local(e.start), app.cfg.clock_format) };
            cv.text(&time, R::new(r.x + 26.0, r.y, 82.0, r.h), 11.5, 600, DIM, Align::Left);
        }
        cv.text(&e.title, R::new(r.x + title_x, r.y, r.w - title_x, r.h), 12.5, 550, C::WHITE, Align::Left);
        y += row_step;
    }
    for t in tasks.iter().take(max_rows.saturating_sub(events.len())) {
        let r = R::new(panel.x + 10.0, y, panel.w - 20.0, row_step - 1.0);
        let color = C::hex(TODO_COLORS[t.color % TODO_COLORS.len()]);
        let h = Hit::TodoCheck(t.id);
        hit(app, R::centered(r.x + 12.0, r.cy(), 22.0, 22.0), h);
        if t.done {
            cv.fill_circle(r.x + 12.0, r.cy(), 6.5, color);
        } else {
            cv.stroke_circle(r.x + 12.0, r.cy(), 6.0, color, 1.5);
        }
        if cp.show_event_times {
            let time = t.due.map(|d| sys::format_time(&store::local(d), app.cfg.clock_format)).unwrap_or_else(|| "No reminder".into());
            cv.text(&time, R::new(r.x + 26.0, r.y, 82.0, r.h), 11.5, 600, DIM, Align::Left);
        }
        cv.text(&t.title, R::new(r.x + title_x, r.y, r.w - title_x, r.h), 12.5, 550, if t.done { C::WHITE.a(0.4) } else { C::WHITE }, Align::Left);
        y += row_step;
    }
}
