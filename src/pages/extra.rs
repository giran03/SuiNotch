//! Additional notch pages: System Monitor & Bluetooth Battery, Quick Audio Mixer,
//! Quick Notes / Scratchpad, and World Clock / Timezones.

use chrono::{FixedOffset, Timelike, Utc};

use crate::app::App;
use crate::gfx::{icon, Align, Canvas, C, R};
use crate::notch::{EditTarget, Hit};
use crate::sys;
use crate::views::{self, accent, bar, hit, hovered, icon_button, pill_button, readable_on, DIM, FAINT, SUBTLE};

// ------------------------------------------------------------------ system monitor & bluetooth

fn draw_sparkline(cv: &Canvas, r: R, samples: &[f32], color: C) {
    cv.fill_rrect(r, 6.0, C::WHITE.a(0.05));
    if samples.len() < 2 {
        return;
    }
    let step = (r.w - 8.0) / (samples.len() - 1) as f32;
    for w in 0..samples.len() - 1 {
        let x0 = r.x + 4.0 + w as f32 * step;
        let x1 = r.x + 4.0 + (w + 1) as f32 * step;
        let y0 = r.bottom() - 4.0 - (samples[w].clamp(0.0, 100.0) / 100.0) * (r.h - 8.0);
        let y1 = r.bottom() - 4.0 - (samples[w + 1].clamp(0.0, 100.0) / 100.0) * (r.h - 8.0);
        cv.line(x0, y0, x1, y1, color, 1.8);
    }
}

pub fn system(cv: &Canvas, app: &mut App, area: R) {
    let sp = app.cfg.pages.system.clone();
    if sp.show_cpu || sp.show_ram || sp.show_disk || sp.show_uptime || sp.show_battery {
        app.sample_sys_if_due();
    }
    let m = app.sys_metrics.clone();
    let acc = views::readable_tint(cv, accent(app));
    let alert_col = |pct: f32, base: C| {
        if !sp.alert_colors {
            base
        } else if pct >= 90.0 {
            C::hex(0xFF5A4E)
        } else if pct >= 75.0 {
            C::hex(0xFFB020)
        } else {
            base
        }
    };

    let show_right = sp.layout == 0 && area.w >= 380.0 && (sp.show_battery || sp.show_bluetooth);
    let left_w = if show_right { (area.w - 16.0) * 0.52 } else { area.w };
    let right_x = area.x + left_w + 16.0;
    let right_w = area.right() - right_x;

    let mut y = area.y;
    let compact_bars = sp.layout == 2;
    let card_h = if compact_bars { 36.0 } else { 56.0 };

    if sp.show_cpu {
        let cpu_r = R::new(area.x, y, left_w, card_h);
        cv.fill_rrect(cpu_r, 12.0, C::WHITE.a(0.05));
        let cpu_col = alert_col(m.cpu_pct, acc);
        cv.text("CPU", R::new(cpu_r.x + 12.0, cpu_r.y + 6.0, 60.0, 16.0), 11.5, 600, DIM, Align::Left);
        cv.text(&format!("{:.0}%", m.cpu_pct), R::new(cpu_r.right() - 62.0, cpu_r.y + 6.0, 50.0, 16.0), 12.0, 700, cpu_col, Align::Right);
        if compact_bars {
            bar(cv, R::new(cpu_r.x + 10.0, cpu_r.bottom() - 10.0, cpu_r.w - 20.0, 5.0), m.cpu_pct / 100.0, cpu_col);
        } else {
            draw_sparkline(cv, R::new(cpu_r.x + 10.0, cpu_r.y + 24.0, cpu_r.w - 20.0, 24.0), &app.cpu_history, cpu_col);
        }
        y = cpu_r.bottom() + 8.0;
    }

    if sp.show_ram {
        let ram_r = R::new(area.x, y, left_w, card_h);
        cv.fill_rrect(ram_r, 12.0, C::WHITE.a(0.05));
        let ram_col = alert_col(m.ram_pct, C::hex(0x47A3FF));
        cv.text("Memory", R::new(ram_r.x + 12.0, ram_r.y + 6.0, 70.0, 16.0), 11.5, 600, DIM, Align::Left);
        let ram_lbl = if sp.ram_exact_gb {
            format!("{:.1}/{:.0} GB ({:.0}%)", m.ram_used_gb, m.ram_total_gb, m.ram_pct)
        } else {
            format!("{:.0}%", m.ram_pct)
        };
        cv.text(&ram_lbl, R::new(ram_r.x + 76.0, ram_r.y + 6.0, ram_r.w - 88.0, 16.0), 11.0, 650, C::WHITE, Align::Right);
        if compact_bars {
            bar(cv, R::new(ram_r.x + 10.0, ram_r.bottom() - 10.0, ram_r.w - 20.0, 5.0), m.ram_pct / 100.0, ram_col);
        } else {
            draw_sparkline(cv, R::new(ram_r.x + 10.0, ram_r.y + 24.0, ram_r.w - 20.0, 24.0), &app.ram_history, ram_col);
        }
        y = ram_r.bottom() + 8.0;
    }

    if sp.show_disk || sp.show_uptime {
        let meta_r = R::new(area.x, y, left_w, 34.0);
        cv.fill_rrect(meta_r, 10.0, C::WHITE.a(0.05));
        let hrs = m.uptime_s / 3600;
        let mins = (m.uptime_s % 3600) / 60;
        let meta_txt = match (sp.show_disk && m.disk_total_gb > 0.0, sp.show_uptime) {
            (true, true) => format!("C: {:.0}/{:.0} GB free  ·  Up {}h {}m", m.disk_free_gb, m.disk_total_gb, hrs, mins),
            (true, false) => format!("C: {:.0}/{:.0} GB free", m.disk_free_gb, m.disk_total_gb),
            (false, true) => format!("Uptime {}h {}m", hrs, mins),
            (false, false) => String::new(),
        };
        cv.text(&meta_txt, meta_r.inset(10.0, 0.0), 11.0, 550, DIM, Align::Left);
        y = meta_r.bottom() + 8.0;
    }

    if !show_right && sp.show_battery && y + 36.0 <= area.bottom() {
        let (pct, charging, has_bat) = m.battery;
        let bat_r = R::new(area.x, y, left_w, 36.0);
        cv.fill_rrect(bat_r, 10.0, C::WHITE.a(0.05));
        if has_bat {
            let b_col = if sp.alert_colors && !charging && pct <= 20 { C::hex(0xFF5A4E) } else { acc };
            views::battery_icon(cv, bat_r.x + 20.0, bat_r.cy(), pct, charging, b_col);
            cv.text(if charging { "Charging" } else { "Battery" }, R::new(bat_r.x + 38.0, bat_r.y, 110.0, bat_r.h), 12.0, 600, C::WHITE, Align::Left);
            cv.text(&format!("{pct}%"), R::new(bat_r.right() - 56.0, bat_r.y, 44.0, bat_r.h), 12.0, 700, b_col, Align::Right);
        } else {
            cv.glyph('\u{E83E}', bat_r.x + 18.0, bat_r.cy(), 13.0, acc);
            cv.text("AC Power", R::new(bat_r.x + 34.0, bat_r.y, left_w - 48.0, bat_r.h), 12.0, 600, C::WHITE, Align::Left);
        }
    }

    if !show_right {
        return;
    }

    // Right: System Battery & Connected Bluetooth Devices
    let mut ry = area.y;
    if sp.show_battery {
        let (pct, charging, has_bat) = m.battery;
        let bat_r = R::new(right_x, ry, right_w, 46.0);
        cv.fill_rrect(bat_r, 12.0, C::WHITE.a(0.05));
        if has_bat {
            let b_col = if sp.alert_colors && !charging && pct <= 20 { C::hex(0xFF5A4E) } else { acc };
            views::battery_icon(cv, bat_r.x + 22.0, bat_r.cy(), pct, charging, b_col);
            cv.text(if charging { "Charging" } else { "Battery" }, R::new(bat_r.x + 40.0, bat_r.y, 110.0, bat_r.h), 12.0, 600, C::WHITE, Align::Left);
            cv.text(&format!("{pct}%"), R::new(bat_r.right() - 56.0, bat_r.y, 44.0, bat_r.h), 12.5, 700, b_col, Align::Right);
        } else {
            cv.glyph('\u{E83E}', bat_r.x + 20.0, bat_r.cy(), 13.0, acc);
            cv.text("AC Power", R::new(bat_r.x + 36.0, bat_r.y, right_w - 48.0, bat_r.h), 12.0, 600, C::WHITE, Align::Left);
        }
        ry = bat_r.bottom() + 8.0;
    }

    if sp.show_bluetooth {
        let bt_r = R::new(right_x, ry, right_w, area.bottom() - ry);
        cv.fill_rrect(bt_r, 12.0, C::WHITE.a(0.05));
        let inner = bt_r.inset(12.0, 8.0);
        cv.text("Bluetooth devices", R::new(inner.x, inner.y, inner.w, 16.0), 11.0, 650, DIM, Align::Left);
        let devices: Vec<_> = sys::bluetooth_devices()
            .into_iter()
            .filter(|d| !sp.bt_battery_only || d.battery.is_some())
            .take(sp.bt_max_devices)
            .collect();
        if devices.is_empty() {
            cv.text("No connected Bluetooth devices", R::new(inner.x, inner.cy() - 4.0, inner.w, 18.0), 11.5, 500, DIM, Align::Center);
        } else {
            let row_h = if sp.bt_max_devices >= 6 { 16.0 } else { 22.0 };
            for (i, dev) in devices.iter().enumerate() {
                let dy = inner.y + 20.0 + i as f32 * row_h;
                cv.glyph(if dev.audio { icon::HEADPHONE } else { '\u{E702}' }, inner.x + 7.0, dy + row_h * 0.45, 11.0, acc);
                cv.text(&dev.name, R::new(inner.x + 20.0, dy, inner.w - 64.0, row_h), 11.5, 550, C::WHITE, Align::Left);
                let status = dev.battery.map_or_else(|| "On".to_string(), |b| format!("{b}%"));
                cv.text(&status, R::new(inner.right() - 42.0, dy, 42.0, row_h), 11.0, 650, if dev.battery.is_some() { acc } else { DIM }, Align::Right);
            }
        }
    }
}

// ------------------------------------------------------------------ quick audio mixer

pub fn mixer(cv: &Canvas, app: &mut App, area: R) {
    let mp = app.cfg.pages.mixer.clone();
    let Some(audio) = app.audio.as_ref() else {
        cv.text("Audio mixer unavailable", area, 13.0, 600, DIM, Align::Center);
        return;
    };
    if app.notch.mixer_refreshed.is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(900)) {
        app.notch.mixer_sessions = audio.mixer_sessions();
        app.notch.mixer_refreshed = Some(std::time::Instant::now());
    }
    let sessions: Vec<(usize, sys::MixerSession)> = app
        .notch
        .mixer_sessions
        .iter()
        .enumerate()
        .filter(|&(orig_i, s)| (mp.show_master || orig_i > 0) && (!mp.hide_muted || orig_i == 0 || (!s.muted && s.level > 0.001)))
        .take(mp.max_apps)
        .map(|(i, s)| (i, s.clone()))
        .collect();
    app.notch.mixer_bars.clear();
    let acc = views::readable_tint(cv, accent(app));

    let title_w = if area.w < 380.0 { 112.0 } else { 160.0 };
    cv.display("Audio mixer", R::new(area.x, area.y, title_w, 22.0), 15.0, 700, C::WHITE, Align::Left);
    if mp.show_device_name {
        let tx = area.x + title_w + 4.0;
        cv.text(&audio.target_name(), R::new(tx, area.y + 2.0, (area.right() - tx).max(20.0), 18.0), 11.5, 500, DIM, Align::Right);
    }

    let list_y = area.y + 30.0;
    let total_orig = app.notch.mixer_sessions.len();
    app.notch.mixer_bars.resize(total_orig, R::default());

    if mp.layout == 2 {
        // 2-Column Grid
        let cols = if area.w < 380.0 { 1usize } else { 2usize };
        let gap = 10.0;
        let cw = if cols == 1 { area.w } else { (area.w - gap) / cols as f32 };
        let row_h = 34.0;
        for (vis_i, (orig_i, s)) in sessions.iter().enumerate() {
            let col = vis_i % cols;
            let row = vis_i / cols;
            let cell = R::new(area.x + col as f32 * (cw + gap), list_y + row as f32 * row_h, cw, row_h - 4.0);
            cv.fill_rrect(cell, 8.0, C::WHITE.a(0.05));
            let mut x = cell.x + 8.0;
            if mp.show_mute_btn {
                icon_button(cv, app, x + 6.0, cell.cy(), 10.0, if s.muted || s.level <= 0.001 { icon::MUTE } else { icon::VOLUME }, Hit::MixerMute(*orig_i), if s.muted { DIM } else { C::WHITE });
                x += 20.0;
            }
            let pct_w = if mp.show_pct { 36.0 } else { 0.0 };
            cv.text(&s.name, R::new(x, cell.y + 2.0, cell.right() - x - pct_w - 6.0, 14.0), 10.5, 600, C::WHITE, Align::Left);
            if mp.show_pct {
                cv.text(&format!("{}%", (s.level * 100.0).round() as u32), R::new(cell.right() - 40.0, cell.y + 2.0, 34.0, 14.0), 10.0, 600, DIM, Align::Right);
            }
            let track = R::new(x, cell.bottom() - 9.0, cell.right() - x - 8.0, 4.0);
            app.notch.mixer_bars[*orig_i] = track;
            hit(app, track.inset(0.0, -6.0), Hit::MixerVol(*orig_i));
            let fill_col = if s.muted { DIM } else if *orig_i == 0 { acc } else { C::WHITE };
            bar(cv, track, if s.muted { 0.0 } else { s.level }, fill_col);
        }
        return;
    }

    let row_h = if mp.layout == 1 { 34.0 } else if mp.max_apps >= 7 { 20.0 } else { 26.0 };
    for (vis_i, (orig_i, s)) in sessions.iter().enumerate() {
        let y = list_y + vis_i as f32 * row_h;
        if mp.layout == 1 {
            cv.fill_rrect(R::new(area.x, y, area.w, row_h - 4.0), 9.0, C::WHITE.a(0.05));
        }
        let mut x = area.x + if mp.layout == 1 { 8.0 } else { 0.0 };
        if mp.show_mute_btn {
            let mute_hit = Hit::MixerMute(*orig_i);
            icon_button(cv, app, x + 12.0, y + row_h / 2.0, 11.0, if s.muted || s.level <= 0.001 { icon::MUTE } else { icon::VOLUME }, mute_hit, if s.muted { DIM } else { C::WHITE });
            x += 28.0;
        } else {
            x += 6.0;
        }
        cv.text(&s.name, R::new(x, y, 130.0, row_h), 12.0, if *orig_i == 0 { 650 } else { 550 }, C::WHITE, Align::Left);
        let track_x = x + 136.0;
        let right_pad = if mp.show_pct { 48.0 } else { 8.0 };
        let track = R::new(track_x, y + row_h / 2.0 - 3.0, area.right() - track_x - right_pad, 6.0);
        app.notch.mixer_bars[*orig_i] = track;
        hit(app, track.inset(0.0, -8.0), Hit::MixerVol(*orig_i));
        let fill_col = if s.muted { DIM } else if *orig_i == 0 { acc } else { C::WHITE };
        bar(cv, track, if s.muted { 0.0 } else { s.level }, fill_col);
        if hovered(app, Hit::MixerVol(*orig_i)) || app.notch.mixer_drag == Some(*orig_i) {
            cv.fill_circle(track.x + track.w * s.level.clamp(0.0, 1.0), track.cy(), 5.5, fill_col);
        }
        if mp.show_pct {
            cv.text(&format!("{}%", (s.level * 100.0).round() as u32), R::new(area.right() - 44.0, y, 44.0, row_h), 11.0, 600, DIM, Align::Right);
        }
    }
}

// ------------------------------------------------------------------ quick notes / scratchpad

pub fn notes(cv: &Canvas, app: &mut App, area: R) {
    let np = app.cfg.pages.notes.clone();
    let acc = accent(app);
    let editing_new = app.notch.field.as_ref().filter(|f| f.target == EditTarget::NewNote).cloned();
    let show_input = np.layout != 1 || editing_new.is_some();

    let list_y = if show_input {
        let btns_w = if np.show_paste_btn { 134.0 } else { 66.0 };
        let field_r = R::new(area.x, area.y, area.w - btns_w, 30.0);
        hit(app, field_r, Hit::NoteField);
        cv.fill_rrect(field_r, 9.0, if editing_new.is_some() { C::WHITE.a(0.11) } else if hovered(app, Hit::NoteField) { C::WHITE.a(0.09) } else { C::WHITE.a(0.05) });
        if editing_new.is_some() {
            cv.stroke_rrect(field_r.inset(0.5, 0.5), 9.0, acc, 1.2);
        }
        if let Some(f) = editing_new {
            let shown = if f.text.is_empty() { "Type a quick note, press Enter..." } else { &f.text };
            let col = if f.text.is_empty() { DIM } else { C::WHITE };
            cv.text(shown, field_r.inset(10.0, 0.0), 12.5, 500, col, Align::Left);
        } else {
            cv.text("Write a quick note...", field_r.inset(10.0, 0.0), 12.5, 500, DIM, Align::Left);
        }
        if np.show_paste_btn {
            pill_button(cv, app, R::new(field_r.right() + 6.0, area.y + 2.0, 62.0, 26.0), "Paste", Hit::NotePaste, false);
            pill_button(cv, app, R::new(field_r.right() + 74.0, area.y + 2.0, 58.0, 26.0), "Add", Hit::NoteAdd, true);
        } else {
            pill_button(cv, app, R::new(field_r.right() + 8.0, area.y + 2.0, 58.0, 26.0), "Add", Hit::NoteAdd, true);
        }
        area.y + 38.0
    } else {
        cv.display("Quick notes", R::new(area.x, area.y, 160.0, 24.0), 14.5, 700, C::WHITE, Align::Left);
        pill_button(cv, app, R::new(area.right() - 78.0, area.y, 78.0, 24.0), "+ Note", Hit::NoteField, false);
        area.y + 32.0
    };

    let items: Vec<_> = app.notes.items.iter().take(np.max_notes).cloned().collect();
    if items.is_empty() {
        cv.text("Quick notes stay saved on this PC", R::new(area.x, list_y + 44.0, area.w, 20.0), 12.5, 500, DIM, Align::Center);
        return;
    }

    let now = crate::store::now();
    if np.layout == 2 {
        // 2-Column Cards
        let cols = if area.w < 380.0 { 1usize } else { 2usize };
        let gap = 8.0;
        let cw = if cols == 1 { area.w } else { (area.w - gap) / cols as f32 };
        let rows = np.max_notes.div_ceil(cols).max(1);
        let ch = ((area.bottom() - list_y - gap * (rows as f32 - 1.0)) / rows as f32).clamp(28.0, 52.0);
        for (i, n) in items.iter().take(np.max_notes).enumerate() {
            let col = i % cols;
            let row = i / cols;
            let card = R::new(area.x + col as f32 * (cw + gap), list_y + row as f32 * (ch + gap), cw, ch);
            let copy_hit = Hit::NoteCopy(n.id);
            let del_hit = Hit::NoteDelete(n.id);
            let row_hot = hovered(app, copy_hit) || hovered(app, del_hit);
            hit(app, R::new(card.x, card.y, card.w - 28.0, card.h), copy_hit);
            cv.fill_rrect(card, 9.0, if row_hot { FAINT } else { C::WHITE.a(0.04) });
            if let Some(f) = app.notch.field.as_ref().filter(|f| f.target == EditTarget::EditNote(n.id)).cloned() {
                views::draw_field(cv, app, card.inset(4.0, 4.0), &f, "Note text");
            } else {
                cv.text(&n.text, R::new(card.x + 10.0, card.y + 2.0, card.w - 36.0, card.h - if np.show_timestamps { 16.0 } else { 4.0 }), 11.5, 550, C::WHITE, Align::Left);
                if np.show_timestamps {
                    cv.text(&super::ago(now - n.updated_at), R::new(card.x + 10.0, card.bottom() - 16.0, card.w - 20.0, 14.0), 10.0, 500, DIM, Align::Left);
                }
                if !np.delete_on_hover_only || row_hot {
                    icon_button(cv, app, card.right() - 14.0, card.y + 14.0, 9.0, icon::CLOSE, del_hit, DIM);
                }
            }
        }
        return;
    }

    let row_h = if np.max_notes >= 6 { 22.0 } else { 34.0 };
    for (i, n) in items.iter().take(np.max_notes).enumerate() {
        let row = R::new(area.x, list_y + i as f32 * row_h, area.w, row_h - 3.0);
        let copy_hit = Hit::NoteCopy(n.id);
        let del_hit = Hit::NoteDelete(n.id);
        let row_hot = hovered(app, copy_hit) || hovered(app, del_hit);
        hit(app, R::new(row.x, row.y, row.w - 32.0, row.h), copy_hit);
        cv.fill_rrect(row, 8.0, if row_hot { FAINT } else { C::WHITE.a(0.04) });
        if let Some(f) = app.notch.field.as_ref().filter(|f| f.target == EditTarget::EditNote(n.id)).cloned() {
            views::draw_field(cv, app, row.inset(4.0, 2.0), &f, "Note text");
        } else {
            let age_w = if np.show_timestamps { 42.0 } else { 0.0 };
            cv.text(&n.text, R::new(row.x + 10.0, row.y, row.w - 44.0 - age_w, row.h), 12.0, 550, C::WHITE, Align::Left);
            if np.show_timestamps {
                cv.text(&super::ago(now - n.updated_at), R::new(row.right() - 72.0, row.y, 38.0, row.h), 10.5, 500, DIM, Align::Right);
            }
            if !np.delete_on_hover_only || row_hot {
                icon_button(cv, app, row.right() - 16.0, row.cy(), 10.0, icon::CLOSE, del_hit, DIM);
            }
        }
    }
}

// ------------------------------------------------------------------ world clock & local clock

pub const WORLD_PRESETS: [(&str, i32); 8] = [
    ("London", 0),
    ("New York", -300),
    ("San Francisco", -480),
    ("Paris", 60),
    ("Dubai", 240),
    ("Singapore", 480),
    ("Tokyo", 540),
    ("Sydney", 600),
];

fn fmt_offset(off_min: i32, local_min: i32) -> String {
    let diff = off_min - local_min;
    if diff == 0 {
        "Local".into()
    } else if diff % 60 == 0 {
        format!("{:+}h", diff / 60)
    } else {
        format!("{:+.1}h", diff as f32 / 60.0)
    }
}

pub fn clock(cv: &Canvas, app: &mut App, area: R) {
    let cp = app.cfg.pages.clock.clone();
    let now_local = chrono::Local::now();
    let now_utc = Utc::now();
    let local_off_min = now_local.offset().local_minus_utc() / 60;
    let local_date = now_local.date_naive();
    let acc = views::readable_tint(cv, accent(app));
    let time_str = sys::format_time(&now_local, app.cfg.clock_format);
    let secs_str = format!(":{:02}", now_local.second());
    let date_str = if cp.show_weekday {
        now_local.format("%a, %b %d").to_string()
    } else {
        now_local.format("%b %d").to_string()
    };
    let tz_str = if local_off_min % 60 == 0 {
        format!("UTC{:+}", local_off_min / 60)
    } else {
        format!("UTC{:+.1}", local_off_min as f32 / 60.0)
    };

    // Layout 1: Large Local Clock
    if cp.layout == 1 {
        let card = R::new(area.x, area.y, area.w, area.h - 4.0);
        cv.fill_rrect(card, 14.0, C::WHITE.a(0.05));
        let full_t = if cp.show_seconds { format!("{time_str}{secs_str}") } else { time_str };
        cv.display(&full_t, R::new(card.x, card.cy() - 34.0, card.w, 42.0), 34.0, 700, C::WHITE, Align::Center);
        let mut sub_parts = Vec::new();
        if cp.show_date { sub_parts.push(date_str); }
        if cp.show_tz_label { sub_parts.push(tz_str); }
        if !sub_parts.is_empty() {
            cv.text(&sub_parts.join("  ·  "), R::new(card.x, card.cy() + 14.0, card.w, 20.0), 13.0, 550, acc, Align::Center);
        }
        return;
    }

    // Layout 2: World Grid (compact local header + 2-column world clock cards)
    if cp.layout == 2 {
        let full_t = if cp.show_seconds { format!("{time_str}{secs_str}") } else { time_str };
        let header_l = if cp.show_date { format!("{full_t}  ·  {date_str}") } else { full_t };
        let header_w = if cp.show_add_btn { area.w - 70.0 } else { area.w };
        cv.display(&header_l, R::new(area.x, area.y, header_w.max(40.0), 24.0), 15.0, 700, C::WHITE, Align::Left);
        if cp.show_add_btn {
            let btn_label = if app.notch.clock_picker { "Done" } else { "+ Add" };
            pill_button(cv, app, R::new(area.right() - 62.0, area.y, 62.0, 22.0), btn_label, Hit::ClockAdd, app.notch.clock_picker);
        }
        let body_y = area.y + 30.0;
        if app.notch.clock_picker {
            draw_clock_picker(cv, app, area.x, body_y, area.w, local_off_min, acc);
            return;
        }
        let clocks = app.cfg.world_clocks.clone();
        if clocks.is_empty() {
            cv.text("Click + Add to pin world timezones", R::new(area.x, body_y + 34.0, area.w, 20.0), 12.0, 500, DIM, Align::Center);
            return;
        }
        let cols = if area.w < 380.0 { 1usize } else { 2usize };
        let gap = 8.0;
        let cw = if cols == 1 { area.w } else { (area.w - gap) / cols as f32 };
        let ch = 36.0;
        for (i, (city, off_min)) in clocks.iter().take(6).enumerate() {
            let col = i % cols;
            let row = i / cols;
            let cell = R::new(area.x + col as f32 * (cw + gap), body_y + row as f32 * (ch + 6.0), cw, ch);
            let h = Hit::ClockCopy(i);
            hit(app, R::new(cell.x, cell.y, cell.w - 24.0, cell.h), h);
            cv.fill_rrect(cell, 9.0, if hovered(app, h) { FAINT } else { C::WHITE.a(0.05) });
            let Some(tz) = FixedOffset::east_opt(off_min * 60) else { continue };
            let dt = now_utc.with_timezone(&tz);
            let t = if app.cfg.clock_format == 2 { dt.format("%I:%M %p").to_string() } else { dt.format("%H:%M").to_string() };
            let day_delta = (dt.date_naive() - local_date).num_days();
            let day_tag = if cp.show_day_diff && day_delta != 0 { format!(" {:+}d", day_delta) } else { String::new() };
            cv.text(city, R::new(cell.x + 10.0, cell.y + 3.0, cell.w - 92.0, 16.0), 11.5, 600, C::WHITE, Align::Left);
            if cp.show_offset {
                cv.text(&format!("{}{}", fmt_offset(*off_min, local_off_min), day_tag), R::new(cell.x + 10.0, cell.bottom() - 16.0, cell.w - 92.0, 14.0), 10.0, 500, DIM, Align::Left);
            }
            cv.text(&t, R::new(cell.right() - 88.0, cell.y, 62.0, cell.h), 12.0, 700, acc, Align::Right);
            icon_button(cv, app, cell.right() - 12.0, cell.cy(), 8.5, icon::CLOSE, Hit::ClockDelete(i), DIM);
        }
        return;
    }

    // Layout 0: Local Left + World Right (stacked vertically when narrow)
    let vertical = area.w < 380.0;
    let local_r = if vertical {
        R::new(area.x, area.y, area.w, 84.0)
    } else {
        R::new(area.x, area.y, 196.0, area.h - 4.0)
    };
    cv.fill_rrect(local_r, 14.0, C::WHITE.a(0.05));
    if vertical {
        let time_full = if cp.show_seconds { format!("{time_str}{secs_str}") } else { time_str };
        cv.display(&time_full, R::new(local_r.x + 14.0, local_r.y + 12.0, local_r.w - 28.0, 34.0), 24.0, 700, C::WHITE, Align::Left);
        if cp.show_date {
            cv.text(&date_str, R::new(local_r.x + 14.0, local_r.bottom() - 30.0, local_r.w - 94.0, 18.0), 12.0, 550, DIM, Align::Left);
        }
        if cp.show_tz_label {
            cv.text(&tz_str, R::new(local_r.right() - 84.0, local_r.bottom() - 30.0, 70.0, 18.0), 11.0, 550, DIM, Align::Right);
        }
    } else {
        cv.display(&time_str, R::new(local_r.x + 14.0, local_r.y + 24.0, local_r.w - 28.0, 34.0), 26.0, 700, C::WHITE, Align::Left);
        if cp.show_seconds {
            cv.text(&secs_str, R::new(local_r.x + 14.0, local_r.y + 58.0, 60.0, 16.0), 12.0, 650, acc, Align::Left);
        }
        if cp.show_date {
            cv.text(&date_str, R::new(local_r.x + 14.0, local_r.bottom() - 34.0, local_r.w - 28.0, 18.0), 12.0, 550, DIM, Align::Left);
        }
        if cp.show_tz_label {
            cv.text(&tz_str, R::new(local_r.right() - 84.0, local_r.y + 58.0, 70.0, 16.0), 11.0, 550, DIM, Align::Right);
        }
    }

    let (rx, rw, header_y) = if vertical {
        (area.x, area.w, local_r.bottom() + 10.0)
    } else {
        let rx = local_r.right() + 12.0;
        (rx, area.right() - rx, area.y)
    };
    let header_r = R::new(rx, header_y, rw, 24.0);
    cv.text("World clocks", R::new(header_r.x, header_r.y, (rw - 70.0).max(40.0), 22.0), 12.0, 650, DIM, Align::Left);
    if cp.show_add_btn {
        let btn_label = if app.notch.clock_picker { "Done" } else { "+ Add" };
        pill_button(cv, app, R::new(header_r.right() - 62.0, header_r.y - 1.0, 62.0, 22.0), btn_label, Hit::ClockAdd, app.notch.clock_picker);
    }

    let body_y = header_r.bottom() + 6.0;
    if app.notch.clock_picker {
        draw_clock_picker(cv, app, rx, body_y, rw, local_off_min, acc);
        return;
    }

    let clocks = app.cfg.world_clocks.clone();
    if clocks.is_empty() {
        cv.text("Click + Add to pin world timezones", R::new(rx, body_y + 40.0, rw, 20.0), 12.0, 500, DIM, Align::Center);
        return;
    }
    let row_h = 30.0;
    for (i, (city, off_min)) in clocks.iter().take(4).enumerate() {
        let row = R::new(rx, body_y + i as f32 * row_h, rw, row_h - 4.0);
        let h = Hit::ClockCopy(i);
        hit(app, R::new(row.x, row.y, row.w - 24.0, row.h), h);
        cv.fill_rrect(row, 8.0, if hovered(app, h) { FAINT } else { C::WHITE.a(0.04) });
        let Some(tz) = FixedOffset::east_opt(off_min * 60) else { continue };
        let dt = now_utc.with_timezone(&tz);
        let t = if app.cfg.clock_format == 2 { dt.format("%I:%M %p").to_string() } else { dt.format("%H:%M").to_string() };
        let day_delta = (dt.date_naive() - local_date).num_days();
        let day_tag = if cp.show_day_diff && day_delta != 0 { format!(" {:+}d", day_delta) } else { String::new() };
        let time_w = 64.0;
        let city_w = if rw < 280.0 { (row.w - time_w - 34.0).max(40.0) } else { 120.0 };
        cv.text(city, R::new(row.x + 10.0, row.y, city_w, row.h), 12.0, 600, C::WHITE, Align::Left);
        if rw >= 280.0 && (cp.show_offset || !day_tag.is_empty()) {
            let meta = if cp.show_offset { format!("{}{}", fmt_offset(*off_min, local_off_min), day_tag) } else { day_tag.trim().to_string() };
            cv.text(&meta, R::new(row.x + 132.0, row.y, 64.0, row.h), 10.5, 500, DIM, Align::Left);
        }
        cv.text(&t, R::new(row.right() - 94.0, row.y, time_w, row.h), 12.0, 700, acc, Align::Right);
        icon_button(cv, app, row.right() - 14.0, row.cy(), 9.0, icon::CLOSE, Hit::ClockDelete(i), DIM);
    }
}

fn draw_clock_picker(cv: &Canvas, app: &mut App, rx: f32, body_y: f32, rw: f32, local_off_min: i32, acc: C) {
    let cols = 2usize;
    let cw = (rw - 8.0) / cols as f32;
    for (i, &(city, off)) in WORLD_PRESETS.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let cell = R::new(rx + col as f32 * (cw + 8.0), body_y + row as f32 * 30.0, cw, 26.0);
        let added = app.cfg.world_clocks.iter().any(|(n, _)| n == city);
        hit(app, cell, Hit::ClockPreset(i));
        let bg = if added { views::solid_fill(acc) } else if hovered(app, Hit::ClockPreset(i)) { SUBTLE } else { FAINT };
        cv.fill_rrect(cell, 8.0, bg);
        let fg = if added { readable_on(bg) } else { C::WHITE };
        cv.text(&format!("{city} ({})", fmt_offset(off, local_off_min)), cell.inset(8.0, 0.0), 11.0, 600, fg, Align::Center);
    }
}
