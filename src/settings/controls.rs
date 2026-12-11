//! Immediate-mode controls for the settings pages: cards, toggles, segments, steppers, buttons.

use super::*;

pub(super) struct Ui<'a, 'b> {
    pub(super) cv: &'a mut Canvas<'b>,
    pub(super) s: &'a mut SettingsWindow,
    pub(super) y: f32,
    pub(super) x: f32,
    pub(super) w: f32,
    pub(super) row_index: usize,
    pub(super) moving: bool,
    pub(super) dt: f32,
    /// Corner roundness from Appearance, applied to cards and controls.
    pub(super) round: f32,
    /// Top y-coordinate of the page before scrolling, used to compute section scroll offsets.
    pub(super) page_start: f32,
}

pub(super) const ROW: f32 = 48.0;
pub(super) const ROW_SUB: f32 = 56.0;
/// A row with a label above a button group, with room between them.
pub(super) const ROW_SEG: f32 = 100.0;
/// Width a switch takes at the right of a row: its margin, the switch itself and a gap before it.
const SWITCH_RESERVED: f32 = 16.0 + 44.0 + 16.0;
/// A description up to this many line-widths long wraps; longer ones are trimmed.
const WRAP_LIMIT: f32 = 1.8;
/// Knob springs for page switches are keyed from here, clear of field-address keys.
const PAGE_KNOBS: usize = 1;
/// Line height of release notes on the "What's new" page.
pub(super) const NOTE_LINE: f32 = 19.0;

impl Ui<'_, '_> {
    pub(super) fn accent(cfg: &Config) -> C {
        C::hex(cfg.accent_rgb())
    }

    pub(super) fn title(&mut self, t: &str) {
        self.cv.display(t, R::new(self.x, self.y, self.w, 36.0), 24.0, 700, C::WHITE, Align::Left);
        self.y += 48.0;
    }

    pub(super) fn switcher(&mut self, tabs: &[(&str, Act)], active: usize) {
        if tabs.is_empty() {
            return;
        }
        let bar = R::new(self.x, self.y - 4.0, self.w, 34.0);
        self.cv.fill_rrect(bar, 10.0 * self.round, CARD);
        self.cv.stroke_rrect(bar, 10.0 * self.round, C::WHITE.a(0.05), 1.0);
        let sw = bar.w / tabs.len() as f32;
        for (i, &(label, act)) in tabs.iter().enumerate() {
            let sr = R::new(bar.x + i as f32 * sw, bar.y, sw, bar.h);
            let on = i == active;
            if !on {
                self.s.hits.push((sr, act));
            }
            if on {
                self.cv.fill_rrect(sr.inset(3.0, 3.0), 8.0 * self.round, C::WHITE.a(0.14));
            } else if hovered(self.s, act) {
                self.cv.fill_rrect(sr.inset(3.0, 3.0), 8.0 * self.round, C::WHITE.a(0.05));
            }
            self.cv.text(label, sr, 12.5, if on { 650 } else { 500 }, if on { C::WHITE } else { DIM }, Align::Center);
        }
        self.y += 42.0;
    }

    pub(super) fn section(&mut self, label: &str) {
        self.s.outline.push((label.to_string(), (self.y - self.page_start).max(0.0)));
        self.cv.text(label, R::new(self.x + 4.0, self.y, self.w, 18.0), 12.5, 600, C::WHITE.a(0.62), Align::Left);
        self.y += 24.0;
    }

    /// Draws a card of `rows` heights and returns their rects.
    pub(super) fn card(&mut self, heights: &[f32]) -> Vec<R> {
        let total: f32 = heights.iter().sum();
        let r = R::new(self.x, self.y, self.w, total);
        self.cv.fill_rrect(r, 12.0 * self.round, CARD);
        self.cv.stroke_rrect(r, 12.0 * self.round, C::WHITE.a(0.05), 1.0);
        let mut rows = Vec::new();
        let mut y = self.y;
        for (i, h) in heights.iter().enumerate() {
            if i > 0 {
                self.cv.line(self.x + 16.0, y, self.x + self.w - 16.0, y, LINE, 1.0);
            }
            rows.push(R::new(self.x, y, self.w, *h));
            y += h;
        }
        self.y = y + 18.0;
        rows
    }

    pub(super) fn label(&mut self, r: R, label: &str, sub: Option<&str>) {
        self.label_fit(r, label, sub, r.w * 0.38);
    }

    /// A label and description that use all the room the row's control leaves: `reserved` is the width
    /// on the right it takes, gap included. A description too long for one line wraps onto a second.
    pub(super) fn label_fit(&mut self, r: R, label: &str, sub: Option<&str>, reserved: f32) {
        let w = r.w - 16.0 - reserved;
        let Some(sub) = sub else {
            self.cv.text(label, R::new(r.x + 16.0, r.y, w, r.h), 13.5, 550, C::WHITE, Align::Left);
            return;
        };
        let need = self.cv.gfx.text_width(sub, 11.5, 500);
        // Past about two lines it would spill out of the row, so it is trimmed with an ellipsis instead.
        if need > w && need < w * WRAP_LIMIT {
            self.cv.text(label, R::new(r.x + 16.0, r.y + 5.0, w, 20.0), 13.5, 550, C::WHITE, Align::Left);
            self.cv.wrapped(sub, R::new(r.x + 16.0, r.y + 25.0, w, 30.0), 11.5, 500, DIM, Align::Left);
            return;
        }
        #[cfg(debug_assertions)]
        if need >= w * WRAP_LIMIT {
            crate::log(&format!("settings description too long for its row: {sub}"));
        }
        self.cv.text(label, R::new(r.x + 16.0, r.y + 9.0, w, 20.0), 13.5, 550, C::WHITE, Align::Left);
        self.cv.text(sub, R::new(r.x + 16.0, r.y + 29.0, w, 17.0), 11.5, 500, DIM, Align::Left);
    }

    /// Draws what `row` draws dimmed and unclickable when `off`: a row the other choices make pointless.
    pub(super) fn dimmed(&mut self, off: bool, row: impl FnOnce(&mut Self)) {
        if !off {
            row(self);
            return;
        }
        let keep = self.s.hits.len();
        self.cv.push_opacity(0.38);
        row(self);
        self.cv.pop();
        self.s.hits.truncate(keep);
    }

    pub(super) fn toggle(&mut self, cfg: &mut Config, r: R, label: &str, sub: Option<&str>, f: BoolField) {
        self.label_fit(r, label, sub, SWITCH_RESERVED);
        let on = *f(cfg);
        self.switch(cfg, r, f as usize, on, Act::Toggle(f), true);
    }

    /// A switch for one notch page; the last page still showing can't be switched off.
    pub(super) fn page_toggle(&mut self, cfg: &Config, r: R, index: usize, page: crate::notch::Page, total: usize, sub: &str, floating: bool) {
        let grip = R::new(r.x + 8.0, r.y + 4.0, 22.0, r.h - 8.0);
        let drag_zone = R::new(r.x, r.y, r.w - SWITCH_RESERVED - 84.0, r.h);
        let grip_act = Act::PageGrip(index);
        if !floating {
            self.s.hits.push((drag_zone, grip_act));
        }
        let grip_hot = floating || hovered(self.s, grip_act);
        let dot_col = if grip_hot { C::WHITE.a(0.75) } else { C::WHITE.a(0.28) };
        for row in 0..3 {
            for col in 0..2 {
                let dx = grip.cx() - 2.6 + col as f32 * 5.2;
                let dy = grip.cy() - 4.8 + row as f32 * 4.8;
                self.cv.fill_circle(dx, dy, 1.35, dot_col);
            }
        }
        let shifted = R::new(r.x + 18.0, r.y, r.w - 18.0, r.h);
        self.label_fit(shifted, page.label(), Some(sub), SWITCH_RESERVED + 82.0);
        let cust = R::new(r.right() - SWITCH_RESERVED - 78.0, r.cy() - 12.0, 22.0, 24.0);
        let cust_act = Act::OpenCustomize(page);
        if !floating {
            self.s.hits.push((cust, cust_act));
        }
        let cust_bg = if hovered(self.s, cust_act) { C::WHITE.a(0.16) } else { C::WHITE.a(0.06) };
        self.cv.fill_rrect(cust, 6.0, cust_bg);
        self.cv.glyph('\u{E713}', cust.cx(), cust.cy(), 10.5, C::WHITE.a(0.85));
        let up = R::new(r.right() - SWITCH_RESERVED - 52.0, r.cy() - 12.0, 22.0, 24.0);
        let dn = R::new(r.right() - SWITCH_RESERVED - 28.0, r.cy() - 12.0, 22.0, 24.0);
        for (btn, delta, glyph, enabled) in [(up, -1i8, icon::UP, index > 0), (dn, 1i8, '\u{E70D}', index + 1 < total)] {
            let act = Act::PageMove(index, delta);
            if enabled && !floating {
                self.s.hits.push((btn, act));
            }
            let bg = if enabled && hovered(self.s, act) { C::WHITE.a(0.14) } else { C::WHITE.a(0.06) };
            self.cv.fill_rrect(btn, 6.0, bg);
            self.cv.glyph(glyph, btn.cx(), btn.cy(), 10.0, if enabled { C::WHITE.a(0.85) } else { C::WHITE.a(0.25) });
        }
        let on = cfg.page_shown(page.key());
        let last = on && crate::notch::Notch::pages(cfg) == [page];
        let sw_area = R::new(r.right() - SWITCH_RESERVED, r.y, SWITCH_RESERVED, r.h);
        self.switch(cfg, sw_area, PAGE_KNOBS + page as usize, on, Act::PageToggle(index), !last && !floating);
    }

    /// The on/off switch at the right of a row, animated by a knob spring keyed by `id`.
    fn switch(&mut self, cfg: &Config, r: R, id: usize, on: bool, act: Act, enabled: bool) {
        let knob = self.s.knobs.entry(id).or_insert_with(|| Spring::new(if on { 1.0 } else { 0.0 }, 0.28, 0.72));
        knob.set(if on { 1.0 } else { 0.0 });
        self.moving |= knob.step(self.dt);
        let t = knob.value;
        let sw = R::new(r.right() - 16.0 - 44.0, r.cy() - 12.0, 44.0, 24.0);
        if enabled {
            self.s.hits.push((r, act));
        }
        let fade = if enabled { 1.0 } else { 0.45 };
        let off = C::WHITE.a(if enabled && hovered(self.s, act) { 0.22 } else { 0.16 });
        self.cv.fill_rrect(sw, 12.0, off.mix(Self::accent(cfg), t.clamp(0.0, 1.0)).a(fade));
        let kx = sw.x + 12.0 + t * 20.0;
        let stretch = if enabled && self.s.pressed == Some(act) { 4.0 } else { 0.0 };
        self.cv.fill_rrect(R::new(kx - 9.0 - stretch * (1.0 - t), sw.cy() - 9.0, 18.0 + stretch, 18.0), 9.0, C::WHITE.a(fade));
    }

    pub(super) fn segmented(&mut self, cfg: &mut Config, r: R, labels: &[&str], f: IndexField) {
        let sel = *f(cfg);
        self.segments(r, labels, Some(sel), f as usize, |i| Act::Seg(f, i));
    }

    /// A button group with a sliding highlight, animated by the spring keyed `id`. With nothing
    /// selected there is no highlight.
    pub(super) fn segments(&mut self, r: R, labels: &[&str], selected: Option<usize>, id: usize, act: impl Fn(usize) -> Act) {
        let sel = selected.unwrap_or(usize::MAX);
        let bar = R::new(r.x, r.y, r.w, 30.0);
        self.cv.fill_rrect(bar, 8.0 * self.round, C::WHITE.a(0.06));
        let seg_w = bar.w / labels.len() as f32;
        if let Some(sel) = selected {
            let spring = self.s.segs.entry(id).or_insert_with(|| Spring::new(sel as f32, 0.3, 0.82));
            spring.set(sel as f32);
            self.moving |= spring.step(self.dt);
            let pos = spring.value;
            self.cv.fill_rrect(R::new(bar.x + 2.0 + pos * seg_w, bar.y + 2.0, seg_w - 4.0, bar.h - 4.0), 6.5 * self.round, C::WHITE.a(0.16));
        }
        for (i, l) in labels.iter().enumerate() {
            let sr = R::new(bar.x + i as f32 * seg_w, bar.y, seg_w, bar.h);
            let act = act(i);
            self.s.hits.push((sr, act));
            if hovered(self.s, act) && i != sel {
                self.cv.fill_rrect(sr.inset(2.0, 2.0), 6.5 * self.round, C::WHITE.a(0.05));
            }
            self.cv.text(l, sr, 12.0, if i == sel { 650 } else { 500 }, if i == sel { C::WHITE } else { DIM }, Align::Center);
        }
    }

    pub(super) fn seg_row(&mut self, cfg: &mut Config, r: R, label: &str, sub: Option<&str>, labels: &[&str], f: IndexField) {
        let lr = R::new(r.x, r.y, r.w, if sub.is_some() { 52.0 } else { 40.0 });
        // The buttons sit below the label, so the description has the whole row to itself.
        self.label_fit(lr.offset(0.0, if sub.is_some() { 0.0 } else { 4.0 }), label, sub, 16.0);
        self.segmented(cfg, R::new(r.x + 16.0, r.bottom() - 40.0, r.w - 32.0, 30.0), labels, f);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn stepper(&mut self, cfg: &mut Config, r: R, label: &str, sub: Option<&str>, f: NumField, step: i32, lo: u32, hi: u32, fmt: &dyn Fn(u32) -> String) {
        self.label(r, label, sub);
        let v = *f(cfg);
        let plus = R::centered(r.right() - 32.0, r.cy(), 28.0, 28.0);
        let value_w = 92.0;
        let value = R::new(plus.x - 4.0 - value_w, r.cy() - 14.0, value_w, 28.0);
        let minus = R::centered(value.x - 18.0, r.cy(), 28.0, 28.0);
        for (rect, d, g) in [(minus, -step, '\u{E738}'), (plus, step, icon::ADD)] {
            let act = Act::Step(f, d, lo, hi);
            self.s.hits.push((rect, act));
            let disabled = (d < 0 && v <= lo) || (d > 0 && v >= hi);
            self.cv.fill_circle(rect.cx(), rect.cy(), 14.0, C::WHITE.a(if hovered(self.s, act) && !disabled { 0.16 } else { 0.08 }));
            self.cv.glyph(g, rect.cx(), rect.cy(), 10.0, if disabled { C::WHITE.a(0.25) } else { C::WHITE });
        }
        self.cv.text(&fmt(v), value, 13.0, 650, C::WHITE, Align::Center);
    }

    pub(super) fn button(&mut self, r: R, label: &str, sub: Option<&str>, text: &str, act: Act, danger: bool) {
        let bw = self.cv.gfx.text_width(text, 12.5, 600) + 30.0;
        self.label_fit(r, label, sub, bw + 32.0);
        let b = R::new(r.right() - 16.0 - bw, r.cy() - 14.0, bw, 28.0);
        self.s.hits.push((b, act));
        let base = if danger { C::hex(0xFF453A).a(0.2) } else { C::WHITE.a(0.1) };
        self.cv.fill_rrect(b, 14.0, if hovered(self.s, act) { base.mix(C::WHITE, 0.08) } else { base });
        self.cv.text(text, b, 12.5, 600, if danger { C::hex(0xFF8A80) } else { C::WHITE }, Align::Center);
    }

    pub(super) fn pref_toggle(&mut self, cfg: &mut Config, r: R, label: &str, sub: Option<&str>, f: PrefBoolField) {
        self.label_fit(r, label, sub, SWITCH_RESERVED);
        let on = *f(&mut cfg.pages);
        self.switch(cfg, r, f as usize, on, Act::PagePrefToggle(f), true);
    }

    pub(super) fn pref_seg(&mut self, cfg: &mut Config, r: R, label: &str, sub: Option<&str>, labels: &[&str], f: PrefIndexField) {
        let lr = R::new(r.x, r.y, r.w, if sub.is_some() { 52.0 } else { 40.0 });
        self.label_fit(lr.offset(0.0, if sub.is_some() { 0.0 } else { 4.0 }), label, sub, 16.0);
        let sel = *f(&mut cfg.pages);
        self.segments(R::new(r.x + 16.0, r.bottom() - 40.0, r.w - 32.0, 30.0), labels, Some(sel), f as usize, |i| Act::PagePrefSeg(f, i));
    }

    pub(super) fn pref_choices(&mut self, cfg: &mut Config, r: R, label: &str, sub: Option<&str>, items: &[(&str, usize)], f: PrefIndexField) {
        let lr = R::new(r.x, r.y, r.w, if sub.is_some() { 52.0 } else { 40.0 });
        self.label_fit(lr.offset(0.0, if sub.is_some() { 0.0 } else { 4.0 }), label, sub, 16.0);
        let cur = *f(&mut cfg.pages);
        let sel = items.iter().position(|(_, v)| *v == cur);
        let labels: Vec<&str> = items.iter().map(|(l, _)| *l).collect();
        self.segments(R::new(r.x + 16.0, r.bottom() - 40.0, r.w - 32.0, 30.0), &labels, sel, f as usize, |i| Act::PagePrefChoice(f, items[i].1));
    }

    pub(super) fn free_anchor_row(&mut self, cfg: &Config, r: R, label: &str, accent: C) {
        let screen = R::new(r.right() - 180.0, r.y + 12.0, 164.0, r.h - 24.0);
        self.label_fit(r, label, Some("Click an edge or corner preset to snap the floating island"), screen.w + 32.0);
        self.cv.fill_rrect(screen, 8.0 * self.round, C::WHITE.a(0.04));
        self.cv.stroke_rrect(screen, 8.0 * self.round, C::WHITE.a(0.14), 1.0);
        let pad_x = 18.0;
        let pad_y = 14.0;
        let inner = screen.inset(pad_x, pad_y);
        for (idx, &(ax, ay, _)) in crate::config::FREE_ANCHORS.iter().enumerate() {
            let cx = inner.x + inner.w * ax;
            let cy = inner.y + inner.h * ay;
            let act = Act::FreeAnchor(idx);
            let hit = R::centered(cx, cy, 28.0, 20.0);
            self.s.hits.push((hit, act));
            let active = cfg.free_anchor == idx;
            let hot = hovered(self.s, act);
            let pill = R::centered(cx, cy, if active { 22.0 } else { 14.0 }, if active { 8.0 } else { 6.0 });
            let col = if active {
                accent
            } else if hot {
                C::WHITE.a(0.42)
            } else {
                C::WHITE.a(0.16)
            };
            self.cv.fill_rrect(pill, pill.h / 2.0, col);
        }
        if cfg.free_move && cfg.free_anchor >= crate::config::FREE_ANCHORS.len() {
            let (fx, fy) = cfg.free_pos();
            let cx = inner.x + inner.w * fx.clamp(0.0, 1.0);
            let cy = inner.y + inner.h * fy.clamp(0.0, 1.0);
            let pill = R::centered(cx, cy, 18.0, 7.0);
            self.cv.fill_rrect(pill, 3.5, accent.a(0.85));
        }
    }
}
