//! The Clipboard page: recent texts and images copied anywhere, newest first.
//! Click to copy again, drag to drop anywhere.

use crate::app::App;
use crate::clips::Clip;
use crate::gfx::{icon, Align, Canvas, C, R};
use crate::notch::Hit;
use crate::views::{accent, hit, hovered, pill_button, DIM};

use super::{thumbnail, TILE_W};

pub fn clipboard(cv: &mut Canvas, app: &mut App, area: R) {
    let cp = app.cfg.pages.clipboard;
    let accent = accent(app);
    let filtered_indices: Vec<usize> = app
        .clips
        .items
        .iter()
        .enumerate()
        .filter(|(_, c)| match cp.filter {
            1 => matches!(c, Clip::Text(_)),
            2 => matches!(c, Clip::Image { .. }),
            _ => true,
        })
        .map(|(i, _)| i)
        .collect();
    let count = filtered_indices.len();

    let mut list_top = area.y;
    if cp.show_header {
        let clear_w = if cp.show_clear_btn && !app.clips.items.is_empty() { 68.0 } else { 0.0 };
        let header = if area.w < 380.0 {
            format!("{count} item{}  ·  click/drag", if count == 1 { "" } else { "s" })
        } else {
            format!("{count} item{}  ·  click to copy, drag to drop", if count == 1 { "" } else { "s" })
        };
        cv.text(&header, R::new(area.x, area.y - 2.0, area.w - clear_w, 20.0), 12.0, 500, DIM, Align::Left);
        if clear_w > 0.0 {
            pill_button(cv, app, R::new(area.right() - 62.0, area.y - 4.0, 62.0, 24.0), "Clear", Hit::ClipClear, false);
        }
        list_top = area.y + 28.0;
    } else if cp.show_clear_btn && !app.clips.items.is_empty() {
        pill_button(cv, app, R::new(area.right() - 62.0, area.y - 4.0, 62.0, 24.0), "Clear", Hit::ClipClear, false);
        list_top = area.y + 26.0;
    }

    let list = R::new(area.x, list_top, area.w, area.bottom() - list_top);
    if filtered_indices.is_empty() {
        let zone = list.inset(0.0, 2.0);
        cv.fill_rrect(zone, 16.0, C::WHITE.a(0.04));
        cv.glyph(icon::CLIPBOARD, zone.cx(), zone.cy() - 22.0, 18.0, DIM);
        cv.text("Copy something and it shows up here", R::new(zone.x, zone.cy() - 6.0, zone.w, 20.0), 13.0, 650, C::WHITE, Align::Center);
        let sub = format!("The last {} texts and images  ·  kept until SuiNotch closes", app.cfg.clipboard_limit);
        cv.text(&sub, R::new(zone.x, zone.cy() + 13.0, zone.w, 16.0), 11.5, 500, DIM, Align::Center);
        return;
    }

    if cp.layout == 1 {
        // Compact List (vertical rows) — clone only up to 5 visible rows.
        let visible: Vec<(usize, Clip)> = filtered_indices.into_iter().take(5).map(|i| (i, app.clips.items[i].clone())).collect();
        let row_h = 30.0;
        for (row_idx, (orig_i, clip)) in visible.iter().enumerate() {
            let r = R::new(list.x, list.y + row_idx as f32 * row_h, list.w, row_h - 4.0);
            let h = Hit::ClipItem(*orig_i);
            hit(app, r, h);
            cv.fill_rrect(r, 8.0, if hovered(app, h) { C::WHITE.a(0.1) } else { C::WHITE.a(0.05) });
            let glyph = match clip { Clip::Text(_) => icon::TEXT, Clip::Image { .. } => icon::IMAGE };
            cv.glyph(glyph, r.x + 14.0, r.cy(), 11.0, accent);
            let summary = match clip {
                Clip::Text(t) => t.chars().take(cp.preview_chars).collect::<String>().replace(['\n', '\r'], " "),
                Clip::Image { w, h, .. } => if cp.show_image_dims { format!("Image ({w} × {h})") } else { "Image".into() },
            };
            cv.text(&summary, R::new(r.x + 28.0, r.y, r.w - 48.0, r.h), 12.0, 550, C::WHITE.a(0.9), Align::Left);
            if cp.show_active_dot && *orig_i == 0 {
                cv.fill_circle(r.right() - 12.0, r.cy(), 3.0, accent);
            }
        }
        return;
    }

    let scroll = app.notch.clip_scroll.value;
    let vertical_grid = area.w < 380.0;
    let gap = 8.0;
    let cols = 2usize;
    let cw = (list.w - gap) / cols as f32;
    let ch = 112.0;
    cv.push_clip_rrect(list.inset(-2.0, -2.0), 12.0, 1.0);
    for (vis_i, orig_i) in filtered_indices.into_iter().enumerate() {
        let tile = if vertical_grid {
            let col = vis_i % cols;
            let row = vis_i / cols;
            let y = list.y + row as f32 * (ch + gap) - scroll;
            if y > list.bottom() || y + ch < list.y {
                continue;
            }
            R::new(list.x + col as f32 * (cw + gap), y, cw, ch)
        } else {
            let x = list.x + vis_i as f32 * (TILE_W + 10.0) - scroll;
            if x > list.right() || x + TILE_W < list.x {
                continue;
            }
            R::new(x, list.y, TILE_W, list.h)
        };
        let clip = app.clips.items[orig_i].clone();
        let h = Hit::ClipItem(orig_i);
        hit(app, tile, h);
        cv.fill_rrect(tile, 14.0, if hovered(app, h) { C::WHITE.a(0.1) } else { C::WHITE.a(0.05) });
        match &clip {
            Clip::Text(text) => {
                let top = if cp.show_type_label {
                    cv.glyph(icon::TEXT, tile.x + 18.0, tile.y + 18.0, 11.0, accent);
                    cv.text("Text", R::new(tile.x + 30.0, tile.y + 10.0, 60.0, 16.0), 10.5, 650, DIM, Align::Left);
                    tile.y + 32.0
                } else {
                    tile.y + 12.0
                };
                let preview: String = text.chars().take(cp.preview_chars).collect();
                cv.wrapped(&preview, R::new(tile.x + 10.0, top, tile.w - 20.0, tile.bottom() - top - 8.0), 11.0, 500, C::WHITE.a(0.85), Align::Left);
            }
            Clip::Image { path, w, h } => {
                if cp.layout == 2 {
                    cv.glyph(icon::IMAGE, tile.cx(), tile.cy() - 10.0, 22.0, accent);
                    if cp.show_image_dims {
                        cv.text(&format!("{w} × {h}"), R::new(tile.x + 6.0, tile.cy() + 10.0, tile.w - 12.0, 16.0), 11.0, 600, DIM, Align::Center);
                    }
                } else {
                    let bot_pad = if cp.show_image_dims { 34.0 } else { 16.0 };
                    let thumb = R::new(tile.x + 8.0, tile.y + 8.0, tile.w - 16.0, tile.h - bot_pad);
                    match thumbnail(cv, app, path) {
                        Some(b) => cv.bitmap_cover(&b, thumb, 8.0, 1.0),
                        None => cv.glyph(icon::IMAGE, thumb.cx(), thumb.cy(), 22.0, DIM),
                    }
                    if cp.show_image_dims {
                        cv.text(&format!("{w} × {h}"), R::new(tile.x + 6.0, tile.bottom() - 22.0, tile.w - 12.0, 16.0), 10.5, 600, DIM, Align::Center);
                    }
                }
            }
        }
        if cp.show_active_dot && orig_i == 0 {
            cv.fill_circle(tile.right() - 12.0, tile.y + 12.0, 3.0, accent);
        }
    }
    cv.pop();
}
