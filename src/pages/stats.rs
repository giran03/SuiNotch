//! The Stats page: this week's focus time, water goal days and finished tasks, with streaks.

use crate::app::App;
use crate::gfx::{icon, Align, Canvas, C, R};
use crate::stats::streak;
use crate::views::{accent, DIM};

const WATER: C = C(0.231, 0.655, 1.0, 1.0);
const FOCUS: C = C(1.0, 0.42, 0.353, 1.0);
const TASKS: C = C(0.204, 0.78, 0.349, 1.0);
const ROW_H: f32 = 54.0;
const LEFT_W: f32 = 236.0;

fn fmt_minutes(m: u32) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

fn days(n: u32) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

pub fn stats(cv: &mut Canvas, app: &mut App, area: R) {
    let sp = app.cfg.pages.stats.clone();
    let today = crate::notch::today();
    let week = app.stats.week(today);
    let goal = app.cfg.goal_ml;
    let water_hit = |d| app.water.total_on(d) >= goal;

    let focus_week: u32 = week.iter().map(|(_, d)| d.focus_min).sum();
    let focus_streak = streak(today, |d| app.stats.day(d).sessions > 0);
    let water_days = week.iter().filter(|(d, _)| water_hit(*d)).count();
    let water_streak = streak(today, water_hit);
    let tasks_week: u32 = week.iter().map(|(_, d)| d.tasks_done).sum();
    let today_stats = week[6].1;

    let mut rows = Vec::with_capacity(3);
    if sp.show_focus_row {
        let sub = if sp.show_streaks { format!("focused this week  ·  {} streak", days(focus_streak)) } else { "focused this week".into() };
        rows.push((icon::TIMER, FOCUS, fmt_minutes(focus_week), sub));
    }
    if sp.show_water_row {
        let sub = if sp.show_streaks { format!("water goal met  ·  {} streak", days(water_streak)) } else { "water goal met".into() };
        rows.push(('\u{0}', WATER, format!("{water_days} of 7 days"), sub));
    }
    if sp.show_tasks_row {
        let sub = format!("done this week  ·  {} today", today_stats.tasks_done);
        rows.push((icon::CHECK, TASKS, format!("{tasks_week} tasks"), sub));
    }

    let vertical = area.w < 380.0;
    // Layout 1: Summary Cards Only
    if sp.layout == 1 {
        if rows.is_empty() {
            return;
        }
        if vertical {
            let gap = 8.0;
            let ch = (area.h - gap * (rows.len() as f32 - 1.0)) / rows.len() as f32;
            for (i, (glyph, color, value, sub)) in rows.iter().enumerate() {
                let card = R::new(area.x, area.y + i as f32 * (ch + gap), area.w, ch);
                cv.fill_rrect(card, 14.0, C::WHITE.a(0.05));
                let (cx, cy) = (card.x + 26.0, card.cy());
                cv.fill_circle(cx, cy, 16.0, color.a(0.2));
                if *glyph == '\u{0}' {
                    crate::pages::water_icon(cv, cx, cy, 14.0, *color);
                } else {
                    cv.glyph(*glyph, cx, cy, 12.5, *color);
                }
                cv.display(value, R::new(card.x + 52.0, card.y + 8.0, card.w - 62.0, 24.0), 15.5, 700, C::WHITE, Align::Left);
                cv.text(sub, R::new(card.x + 52.0, card.y + 32.0, card.w - 62.0, 18.0), 11.5, 500, DIM, Align::Left);
            }
            return;
        }
        let gap = 12.0;
        let cw = (area.w - gap * (rows.len() as f32 - 1.0)) / rows.len() as f32;
        for (i, (glyph, color, value, sub)) in rows.iter().enumerate() {
            let card = R::new(area.x + i as f32 * (cw + gap), area.y + 8.0, cw, area.h - 16.0);
            cv.fill_rrect(card, 16.0, C::WHITE.a(0.05));
            let (cx, cy) = (card.cx(), card.y + 34.0);
            cv.fill_circle(cx, cy, 18.0, color.a(0.2));
            if *glyph == '\u{0}' {
                crate::pages::water_icon(cv, cx, cy, 16.0, *color);
            } else {
                cv.glyph(*glyph, cx, cy, 14.0, *color);
            }
            cv.display(value, R::new(card.x + 10.0, card.y + 62.0, card.w - 20.0, 26.0), 17.5, 700, C::WHITE, Align::Center);
            cv.wrapped(sub, R::new(card.x + 12.0, card.y + 92.0, card.w - 24.0, 36.0), 11.5, 500, DIM, Align::Center);
        }
        return;
    }

    let chart = if sp.layout == 2 {
        // Chart Focus: compact summary strip on top + full-width chart below
        if !rows.is_empty() {
            let cw = area.w / rows.len() as f32;
            for (i, (_, color, value, _)) in rows.iter().enumerate() {
                let x = area.x + i as f32 * cw;
                cv.fill_circle(x + 8.0, area.y + 10.0, 4.0, *color);
                cv.text(value, R::new(x + 18.0, area.y, cw - 22.0, 20.0), if vertical { 11.5 } else { 13.0 }, 700, C::WHITE, Align::Left);
            }
        }
        R::new(area.x + 8.0, area.y + 32.0, area.w - 16.0, area.h - 36.0)
    } else if vertical {
        let row_h = 44.0;
        for (i, (glyph, color, value, sub)) in rows.iter().enumerate() {
            let y = area.y + i as f32 * row_h;
            let (cx, cy) = (area.x + 16.0, y + 20.0);
            cv.fill_circle(cx, cy, 15.0, color.a(0.2));
            if *glyph == '\u{0}' {
                crate::pages::water_icon(cv, cx, cy, 14.0, *color);
            } else {
                cv.glyph(*glyph, cx, cy, 12.5, *color);
            }
            cv.display(value, R::new(area.x + 40.0, y + 2.0, area.w - 42.0, 20.0), 14.5, 700, C::WHITE, Align::Left);
            cv.text(sub, R::new(area.x + 40.0, y + 22.0, area.w - 42.0, 16.0), 11.0, 500, DIM, Align::Left);
        }
        let top_h = rows.len() as f32 * row_h + 10.0;
        R::new(area.x + 8.0, area.y + top_h, area.w - 16.0, (area.h - top_h - 6.0).max(80.0))
    } else {
        for (i, (glyph, color, value, sub)) in rows.iter().enumerate() {
            let y = area.y + i as f32 * ROW_H;
            let (cx, cy) = (area.x + 17.0, y + 22.0);
            cv.fill_circle(cx, cy, 16.0, color.a(0.2));
            if *glyph == '\u{0}' {
                crate::pages::water_icon(cv, cx, cy, 15.0, *color);
            } else {
                cv.glyph(*glyph, cx, cy, 13.0, *color);
            }
            cv.display(value, R::new(area.x + 44.0, y + 4.0, LEFT_W - 44.0, 22.0), 15.5, 700, C::WHITE, Align::Left);
            cv.text(sub, R::new(area.x + 44.0, y + 25.0, LEFT_W - 40.0, 16.0), 11.5, 500, DIM, Align::Left);
        }
        R::new(area.x + LEFT_W + 24.0, area.y, area.right() - (area.x + LEFT_W + 24.0), area.h)
    };

    cv.fill_rrect(chart.inset(-8.0, -6.0), 16.0, C::WHITE.a(0.04));
    let (metric_title, bar_color) = match sp.chart_metric {
        1 => ("water ml", WATER),
        2 => ("tasks done", TASKS),
        _ => ("focus minutes", FOCUS),
    };
    cv.text("This week", R::new(chart.x + 6.0, chart.y, 120.0, 18.0), 12.0, 650, C::WHITE, Align::Left);
    cv.text(metric_title, R::new(chart.right() - 126.0, chart.y, 120.0, 18.0), 11.0, 500, DIM, Align::Right);

    let vals: Vec<u32> = week
        .iter()
        .map(|(d, day)| match sp.chart_metric {
            1 => app.water.total_on(*d),
            2 => day.tasks_done,
            _ => day.focus_min,
        })
        .collect();
    let min_peak = match sp.chart_metric {
        1 => goal.max(500),
        2 => 3,
        _ => 25,
    };
    let peak = vals.iter().copied().max().unwrap_or(0).max(min_peak) as f32;
    let bot_pad = if sp.show_water_drops { 40.0 } else { 22.0 };
    let (top, floor) = (chart.y + 34.0, chart.bottom() - bot_pad);
    let slot = chart.w / 7.0;
    let accent = accent(app);
    for (k, (d, _)) in week.iter().enumerate() {
        let val = vals[k];
        let cx = chart.x + slot * (k as f32 + 0.5);
        let bw = (slot * 0.46).min(22.0);
        let full = (floor - top).max(8.0);
        cv.fill_rrect(R::new(cx - bw / 2.0, top, bw, full), bw / 2.0, C::WHITE.a(0.05));
        if val > 0 {
            let bh = (full * val as f32 / peak).max(bw);
            let color = if *d == today { bar_color } else { bar_color.a(0.6) };
            cv.fill_rrect(R::new(cx - bw / 2.0, floor - bh, bw, bh), bw / 2.0, color);
            if sp.show_bar_values {
                cv.text(&val.to_string(), R::centered(cx, floor - bh - 9.0, slot, 14.0), 10.0, 600, DIM, Align::Center);
            }
        }
        let label = d.format("%a").to_string();
        let fg = if *d == today { accent } else { DIM };
        cv.text(&label[..label.len().min(2)], R::centered(cx, floor + 12.0, slot, 14.0), 10.5, 650, fg, Align::Center);
        if sp.show_water_drops {
            let hit = water_hit(*d);
            crate::pages::water_icon(cv, cx, floor + 28.0, 9.0, if hit { WATER } else { C::WHITE.a(0.14) });
        }
    }
}
