//! Drawing: the off-screen surface, one frame per vertical blank, and presenting it.

use super::*;

pub(super) struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut std::ffi::c_void,
    w: i32,
    h: i32,
}

impl Surface {
    /// No bitmap yet; the first frame allocates one.
    pub(super) fn empty() -> Surface {
        Surface { dc: HDC::default(), bmp: HBITMAP::default(), old: HGDIOBJ::default(), bits: std::ptr::null_mut(), w: 0, h: 0 }
    }

    fn ensure(&mut self, w: i32, h: i32) {
        if w <= self.w && h <= self.h && !self.dc.is_invalid() {
            return;
        }
        let (w, h) = (w.max(self.w).max(1) + 64, h.max(self.h).max(1) + 32);
        unsafe {
            if !self.dc.is_invalid() {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bmp.into());
                let _ = DeleteDC(self.dc);
            }
            let dc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
            let old = SelectObject(dc, bmp.into());
            *self = Surface { dc, bmp, old, bits, w, h };
        }
    }

    /// Writes the top-left `w` x `h` pixels as a PNG (profiling aid; premultiplied colours).
    pub(super) fn save_png(&self, gfx: &gfx::Gfx, path: &std::path::Path, w: i32, h: i32) -> Result<()> {
        use windows::Win32::Graphics::Imaging::*;
        let (w, h) = (w.min(self.w) as u32, h.min(self.h) as u32);
        let stride = self.w as u32 * 4;
        let pixels = unsafe { std::slice::from_raw_parts(self.bits as *const u8, (stride * h) as usize) };
        unsafe {
            let stream = gfx.wic.CreateStream()?;
            stream.InitializeFromFilename(&windows::core::HSTRING::from(path.as_os_str()), 0x4000_0000 /* GENERIC_WRITE */)?;
            let encoder = gfx.wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or_else(windows::core::Error::empty)?;
            frame.Initialize(None)?;
            frame.SetSize(w, h)?;
            let mut format = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut format)?;
            frame.WritePixels(h, stride, pixels)?;
            frame.Commit()?;
            encoder.Commit()?;
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        if !self.dc.is_invalid() {
            unsafe {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bmp.into());
                let _ = DeleteDC(self.dc);
            }
        }
    }
}

/// Draws on the next vertical blank. Many requests within one refresh become one frame.
pub fn request_frame(app: &mut App) {
    if !app.notch.animating {
        app.notch.last_frame = Instant::now().checked_sub(Duration::from_millis(16)).unwrap_or_else(Instant::now);
    }
    crate::ticker::animate(true);
}

/// Exercise the real page renderer without displaying a window or using desktop input.
#[cfg(test)]
pub(super) fn dc_snapshot(gfx: &gfx::Gfx, path: &std::path::Path, width: i32, height: i32, draw: impl FnOnce(HDC)) -> Result<()> {
    let mut surface = Surface::empty();
    surface.ensure(width, height);
    draw(surface.dc);
    surface.save_png(gfx, path, width, height)
}

/// Exercise the real page renderer without displaying a window or using desktop input.
#[cfg(test)]
pub(super) fn task_snapshot(app: &mut App, path: &std::path::Path, scale: f32) -> Result<()> {
    let (w, h) = app.notch.page.size(false);
    let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
    let mut surface = Surface::empty();
    surface.ensure(pw, ph);
    let rt = gfx::dc_render_target(&app.gfx)?;
    unsafe {
        rt.BindDC(surface.dc, &RECT { left: 0, top: 0, right: pw, bottom: ph })?;
        rt.SetDpi(96.0 * scale, 96.0 * scale);
        rt.BeginDraw();
    }
    let gfx = app.gfx.clone();
    let target: ID2D1RenderTarget = rt.cast()?;
    let mut cv = Canvas::new(&gfx, target)?;
    cv.set_text_shadow(gfx::TextShadow::from_config(&app.cfg.text_shadow));
    cv.clear(C::BLACK);
    app.notch.hits.clear();
    cv.text(app.notch.page.label(), R::new(24.0, 8.0, 200.0, 22.0), 12.0, 600, views::DIM, gfx::Align::Left);
    let area = R::new(24.0, 40.0, w - 48.0, h - 58.0);
    if app.notch.page == Page::Updates {
        crate::pages::updates(&cv, app, area);
    } else if app.notch.page == Page::Calendar {
        crate::pages::calendar(&mut cv, app, area);
    } else {
        crate::pages::todo(&mut cv, app, area);
    }
    unsafe { rt.EndDraw(None, None)? };
    surface.save_png(&gfx, path, pw, ph)
}

/// The notch alone, with its shape at rest, drawn off screen.
#[cfg(test)]
pub fn glass_snapshot(app: &mut App, path: &std::path::Path, scale: f32) -> Result<()> {
    let (w, h, radius) = target_shape(app);
    app.notch.scale = scale;
    let gap = app.cfg.gap_px();
    let n = &mut app.notch;
    n.w.snap(w);
    n.h.snap(h);
    n.radius.snap(radius);
    n.gap.snap(gap);
    n.open.snap(if n.expanded { 1.0 } else { 0.0 });
    let at = visible_pages(app).iter().position(|p| *p == app.notch.page).unwrap_or(0) as f32;
    app.notch.page_pos.snap(at);
    app.notch.win = (w + 2.0 * (FLARE + SHADOW), gap + h + SHADOW);
    let (pw, ph) = ((app.notch.win.0 * scale).ceil() as i32, (app.notch.win.1 * scale).ceil() as i32);
    let mut surface = Surface::empty();
    surface.ensure(pw, ph);
    let rt = gfx::dc_render_target(&app.gfx)?;
    unsafe {
        rt.BindDC(surface.dc, &RECT { left: 0, top: 0, right: pw, bottom: ph })?;
        rt.SetDpi(96.0 * scale, 96.0 * scale);
        rt.BeginDraw();
    }
    let gfx = app.gfx.clone();
    let mut cv = Canvas::new(&gfx, rt.cast()?)?;
    cv.clear(C::hex(0x6B7280));
    app.notch.hits.clear();
    cv.translate(0.0, gap);
    app.notch.glass.forget_target();
    views::draw_notch(&mut cv, app);
    unsafe { rt.EndDraw(None, None)? };
    app.notch.glass.forget_target();
    surface.save_png(&gfx, path, pw, ph)
}

/// Full off-screen notch including the floating lyric pill, for layout checks without desktop input.
#[cfg(test)]
pub fn lyrics_snapshot(app: &mut App, path: &std::path::Path, scale: f32) -> Result<()> {
    update_pill(app);
    let (w, h, radius) = target_shape(app);
    let look = app.cfg.lyric_look();
    let notice_size = views::notice_size(app);
    let n = &mut app.notch;
    n.w.snap(w); n.h.snap(h); n.radius.snap(radius);
    n.open.snap(if n.expanded { 1.0 } else { 0.0 });
    n.pill_alpha.snap(n.pill_alpha.target);
    n.pill_w.snap(n.pill_w.target);
    n.pill_h.snap(n.pill_h.target);
    n.line_fade.snap(1.0);
    let room = notice_size.map_or_else(|| if n.pill_alpha.value > 0.5 { look.room_below(n.pill_h.value) } else { 0.0 }, |(_, h)| h + crate::lyric_style::ROOM_PAD);
    let outside_w = notice_size.map_or(n.pill_w.value, |(w, _)| w);
    n.win = (w.max(outside_w) + 2.0 * (FLARE + SHADOW), h + SHADOW + room);
    let (pw, ph) = ((n.win.0 * scale).ceil() as i32, (n.win.1 * scale).ceil() as i32);
    let mut surface = Surface::empty(); surface.ensure(pw, ph);
    let rt = gfx::dc_render_target(&app.gfx)?;
    unsafe {
        rt.BindDC(surface.dc, &RECT { left: 0, top: 0, right: pw, bottom: ph })?;
        rt.SetDpi(96.0 * scale, 96.0 * scale); rt.BeginDraw();
    }
    let gfx = app.gfx.clone();
    let mut cv = Canvas::new(&gfx, rt.cast()?)?;
    cv.clear(C::hex(0x252830));
    app.notch.hits.clear();
    views::draw_notch(&mut cv, app);
    unsafe { rt.EndDraw(None, None)? };
    surface.save_png(&gfx, path, pw, ph)
}

pub(super) fn frame(app: &mut App) {
    if app.notch.hidden {
        app.notch.animating = false;
        crate::ticker::animate(false);
        unsafe {
            let _ = KillTimer(Some(app.notch.hwnd), T_FRAME);
        }
        return;
    }
    crate::profile::count("frame");
    let now = Instant::now();
    let dt = (now - app.notch.last_frame).as_secs_f32().min(0.05);
    app.notch.last_frame = now;

    expire_transients(app);
    let (tw, th, tr) = target_shape(app);
    let (fx, fy) = app.cfg.free_pos();
    let n = &mut app.notch;
    n.w.set(tw);
    n.h.set(th);
    n.radius.set(tr);
    n.gap.set(app.cfg.gap_px());
    if n.island_drag.is_none() {
        n.pos_x.set(fx);
        n.pos_y.set(fy);
    }
    n.glass.set_hover(&app.cfg.liquid, n.hovering);
    n.open.set(if (n.expanded || n.drag_over) && n.alert.is_none() && n.hud.is_none() { 1.0 } else { 0.0 });
    let shown = app.notch.shown_page();
    let idx = visible_pages(app).iter().position(|p| *p == shown).unwrap_or(0) as f32;
    let n = &mut app.notch;
    n.page_pos.set(idx);
    update_pill(app);
    update_tip(app);

    let mut moving = false;
    let mut morphing = false;
    for (i, s) in app.notch.springs().into_iter().enumerate() {
        let m = s.step(dt);
        moving |= m;
        morphing |= m && i < MORPH_SPRINGS;
    }
    moving |= app.notch.glass.animating();
    let idle_s = sys::idle_seconds();
    let mascot_visible = mascot_visible(app) || sui_reacting(app);
    if mascot_visible {
        moving |= app.notch.mascot.update(idle_s, dt);
    }
    let eq = eq_running(app);
    if eq {
        app.notch.eq_phase += dt;
    }

    let mut cost = (0.0, 0.0);
    match render(app) {
        Ok(c) => cost = c,
        Err(e) => {
            crate::log(&format!("render failed: {e}"));
            app.notch.rt = None;
            app.notch.art = None;
            app.notch.bitmaps.clear();
            app.notch.glass.forget_target();
        }
    }
    if moving {
        crate::profile::record(dt * 1000.0, cost.0, cost.1);
    } else {
        crate::profile::end_burst();
    }

    // While moving, the vblank ticker drives frames; otherwise one timer waits for the next change.
    // Shape changes get the full frame rate; small fades and drags are smooth enough at 60 fps.
    let animating = moving;
    app.notch.animating = animating;
    crate::ticker::animate(animating);
    crate::ticker::set_fast(morphing);
    unsafe {
        if animating {
            let _ = KillTimer(Some(app.notch.hwnd), T_FRAME);
        } else {
            SetTimer(Some(app.notch.hwnd), T_FRAME, next_frame_ms(app, eq, mascot_visible) as u32, None);
        }
    }
}

pub(super) fn eq_running(app: &App) -> bool {
    app.cfg.music_shown()
        && app.cfg.equalizer
        && !app.notch.expanded
        && app.notch.alert.is_none()
        && app.notch.hud.is_none()
        && matches!(super::closed_mode(app), super::ClosedMode::Music)
        && app.media.as_ref().is_some_and(|m| m.info.playing)
}

pub fn mascot_visible(app: &App) -> bool {
    app.cfg.mascot
        && !app.notch.expanded
        && app.notch.alert.is_none()
        && app.notch.hud.is_none()
        && matches!(super::closed_mode(app), super::ClosedMode::Clock)
        && !app.cfg.minimal
        && app.notch.idle_mode
}

/// Sui is cheering: shown in the closed notch, or in the alert that called for it.
pub fn sui_reacting(app: &App) -> bool {
    app.cfg.mascot && app.cfg.sui_reactions && app.notch.mascot.mood == crate::mascot::Mood::Cheering && !app.notch.expanded && app.notch.hud.is_none()
}

/// A long break is running and Sui naps beside it in the closed notch.
pub fn sui_napping(app: &App) -> bool {
    app.cfg.mascot && app.cfg.sui_reactions && app.pomo.is_running() && app.pomo.phase == Phase::LongBreak
}

/// How long nothing needs drawing, from whatever changes next on screen.
pub(super) fn next_frame_ms(app: &App, eq: bool, mascot: bool) -> u64 {
    let n = &app.notch;
    let mut next: u64 = 60_000;
    if n.expanded && n.shown_page() == Page::Updates && n.update_preview.map(|p| p.busy()).unwrap_or_else(|| matches!(app.update, crate::update::Status::Downloading(_) | crate::update::Status::Installing(_))) {
        next = next.min(33);
    }
    if n.glass.song_fading {
        next = next.min(16);
    }
    if eq {
        next = next.min(42);
    }
    if mascot {
        next = next.min(if n.mascot.mood == crate::mascot::Mood::Awake { n.mascot.next_wake_ms() } else { 50 });
    }
    if n.expanded && matches!(n.page, Page::Todo | Page::Notes) && n.field.is_some() {
        next = next.min(500);
    }
    if n.expanded && n.shown_page() == Page::System {
        next = next.min(1000);
    }
    if n.expanded && n.shown_page() == Page::Clock {
        if app.cfg.pages.clock.show_seconds {
            next = next.min(1000);
        } else {
            use chrono::Timelike;
            let rem_s = 60u64.saturating_sub(chrono::Local::now().second() as u64).max(1);
            next = next.min(rem_s * 1000);
        }
    }
    if let Some(due) = n.tip_ready_at {
        next = next.min(due.saturating_duration_since(Instant::now()).as_millis() as u64 + 1);
    }
    if app.cfg.music_shown() {
        if let Some(m) = &app.media {
            if m.info.playing {
            if n.expanded && n.page == Page::Music {
                let spin = app.cfg.pages.music.art_spin;
                let viz = app.cfg.pages.music.show_visualizer;
                next = next.min(if spin || viz { 33 } else if n.lyrics_view { 120 } else { 500 });
            }
            // The karaoke fill creeps along the line, and a long line scrolls, so they need a steady
            // stream of frames while shown.
            // The panel's word highlight moves as fast as the words do.
            if n.expanded && n.lyrics_view && n.page == Page::Music && app.cfg.wants_word_timing() {
                next = next.min(33);
            }
            // A long title going round, or a long line scrolling, in the closed notch.
            if n.marquee && !n.expanded {
                next = next.min(33);
            }
            if n.pill_alpha.target > 0.5 {
                let look = app.cfg.lyric_look();
                if look.karaoke || (look.fit == crate::lyric_style::Fit::Scroll && n.pill_overflow) {
                    next = next.min(33);
                }
            }
            if let Some(i) = app.current_line() {
                if let Some(line) = app.lyrics.get(i + 1) {
                    let pos = app.lyric_pos().unwrap_or(0);
                    next = next.min(line.at_ms.saturating_sub(pos).max(16));
                }
                } else if let Some(first) = app.lyrics.first() {
                    next = next.min(first.at_ms.saturating_sub(app.lyric_pos().unwrap_or(0)).max(16));
                }
            }
        }
    }
    if app.pomo.is_running() {
        let ms_left = app.pomo.remaining(app.now_ms());
        let rem = ms_left % 1000;
        next = next.min(if n.expanded && n.shown_page() == Page::Timer { 200 } else { (if rem == 0 { 1000 } else { rem }).max(16) });
        if !n.expanded && sui_napping(app) {
            next = next.min(80);
        }
    }
    if app.timer.is_running() {
        let ms_left = app.timer.remaining(app.now_ms());
        let rem = ms_left % 1000;
        next = next.min(if n.expanded && n.shown_page() == Page::Timer { 200 } else { (if rem == 0 { 1000 } else { rem }).max(16) });
    }
    if app.stopwatch.is_running() {
        let ms = app.stopwatch.elapsed(app.now_ms());
        next = next.min(if n.expanded && n.page == Page::Timer { 100 - ms % 100 } else { 1000 - ms % 1000 }.max(16));
    }
    if let Some((_, since)) = &n.hud {
        let until = *since + Duration::from_millis(app.cfg.hud_ms() as u64);
        next = next.min(until.saturating_duration_since(Instant::now()).as_millis() as u64 + 1);
    }
    if let Some((_, since)) = &n.notice {
        next = next.min((*since + Duration::from_millis(1500)).saturating_duration_since(Instant::now()).as_millis() as u64 + 1);
    }
    if let Some((_, since)) = &n.alert {
        if !n.hovering && !crate::sound::ringing() {
            next = next.min((*since + ALERT_TIMEOUT).saturating_duration_since(Instant::now()).as_millis() as u64 + 1);
        }
    }
    let now = Local::now();
    next.min(((60 - now.second()) as u64) * 1000).max(16)
}

pub(super) fn expire_transients(app: &mut App) {
    let n = &mut app.notch;
    if let Some((_, since)) = &n.hud {
        if since.elapsed() > Duration::from_millis(app.cfg.hud_ms() as u64) {
            n.hud = None;
        }
    }
    if let Some((_, since)) = &n.alert {
        if since.elapsed() > ALERT_TIMEOUT && !n.hovering && !crate::sound::ringing() {
            n.alert = None;
            crate::sound::stop();
        }
    }
    if let Some((_, since)) = &n.notice {
        if since.elapsed() > Duration::from_millis(1500) {
            n.notice = None;
        }
    }
}

/// How long the pointer rests on a button before its tooltip fades in.
const TIP_DELAY: Duration = Duration::from_millis(550);
const TIP_HEIGHT: f32 = 24.0;
/// Space between a button and its tooltip.
const TIP_GAP: f32 = 8.0;

/// Decides whether a tooltip should show for the button under the pointer, and where it points.
/// It waits a moment on the first button, then follows the pointer from button to button at once
/// and slides across, so exploring the row of controls feels continuous.
pub(super) fn update_tip(app: &mut App) {
    let n = &app.notch;
    let editing = n.page == Page::Todo && n.field.is_some();
    let active = app.cfg.tooltips && n.expanded && n.pressed.is_none() && !editing && !n.vol_drag;
    let hover = if active { n.hover } else { None };
    let text = hover.and_then(|h| crate::tooltips::text(app, h));
    let rect = hover.and_then(|h| app.notch.hits.iter().rev().find(|(_, x)| *x == h).map(|(r, _)| *r));
    let n = &mut app.notch;
    if hover != n.tip_for {
        n.tip_warm = n.tip_alpha.target > 0.5;
        n.tip_for = hover;
        n.tip_since = Instant::now();
    }
    n.tip_ready_at = None;
    let (Some(text), Some(r)) = (text, rect) else {
        n.tip_alpha.set(0.0);
        return;
    };
    let due = n.tip_since + if n.tip_warm { Duration::ZERO } else { TIP_DELAY };
    if Instant::now() < due {
        n.tip_alpha.set(0.0);
        n.tip_ready_at = Some(due);
        return;
    }
    let was_shown = n.tip_alpha.target > 0.5;
    let below = r.y - TIP_GAP - TIP_HEIGHT < 6.0;
    let edge = if below { r.bottom() + TIP_GAP } else { r.y - TIP_GAP };
    n.tip_text = text;
    n.tip_below = below;
    if was_shown {
        n.tip_x.set(r.cx());
        n.tip_y.set(edge);
    } else {
        n.tip_x.snap(r.cx());
        n.tip_y.snap(edge);
    }
    n.tip_alpha.set(1.0);
}

pub(super) fn update_pill(app: &mut App) {
    let look = app.cfg.lyric_look();
    let line = app.current_line();
    let shown = app.media.as_ref().is_some_and(|m| m.info.playing || look.keep_paused);
    let visible_text = line
        .and_then(|i| app.lyrics.get(i))
        .map(|l| l.text.clone())
        .filter(|t| !t.is_empty())
        .filter(|_| app.cfg.music_shown() && app.cfg.lyrics_pill && shown);
    // The pill makes room for a second line only when the song has one to show, decided for the whole
    // song so it does not jump between lines.
    let tall = app.has_second_line();
    let second = line.filter(|_| tall).and_then(|i| app.second_line(i));
    let widths = visible_text.as_ref().map(|t| {
        let first = app.gfx.text_width(t, look.font(), 600);
        let second = second.as_ref().map(|s| app.gfx.text_width(s, look.second_font(), 500));
        let inline = second.map_or(first, |s| first + crate::lyric_draw::SUFFIX_GAP + s);
        let outside = second.map_or(first, |s| first.max(s));
        (if look.below_notch() { outside } else { inline }, inline)
    });
    let n = &mut app.notch;
    let show = visible_text.is_some() && !n.expanded && n.alert.is_none() && !n.drag_over;
    if line != n.pill_line {
        n.pill_line = line;
        n.line_since = Instant::now();
        n.line_fade.snap(0.0);
        n.line_fade.set(1.0);
    }
    n.pill_alpha.set(if show { 1.0 } else { 0.0 });
    n.pill_h.set(look.pill_height(tall));
    if let Some((tw, inline)) = widths {
        n.pill_inline_w = inline.min(crate::lyric_style::MAX_LINE_W);
        n.pill_overflow = tw > crate::lyric_style::MAX_LINE_W;
        n.pill_w.set(tw.min(crate::lyric_style::MAX_LINE_W) + 34.0);
    }
}

/// The largest the notch's window gets at this scale, in pixels.
pub fn max_window_px(scale: f32) -> (i32, i32) {
    let w = (MAX_NOTCH_W + 2.0 * (FLARE + SHADOW)) * scale;
    let h = (MAX_NOTCH_H + SHADOW.max(crate::config::MAX_NOTCH_GAP as f32) + SHADOW + crate::lyric_style::ROOM_MAX) * scale;
    (w.ceil() as i32, h.ceil() as i32)
}

fn outside_room(app: &App) -> f32 {
    let lyric_room = app.cfg.lyric_look().room_below(app.notch.pill_h.value);
    let notice_size = views::notice_size(app);
    let pill = app.cfg.music_shown() && app.notch.pill_alpha.value > 0.01;
    notice_size.map_or(if pill { lyric_room } else { 0.0 }, |(_, h)| h + crate::lyric_style::ROOM_PAD)
}

pub fn effective_top_pad(app: &App) -> f32 {
    let base = app.notch.top_pad(&app.cfg);
    if views::outside_above(app) { base + outside_room(app) } else { base }
}

/// Draws and presents one frame; returns (draw ms, present ms).
pub(super) fn render(app: &mut App) -> Result<(f32, f32)> {
    let t0 = Instant::now();
    let notice_size = views::notice_size(app);
    let room = outside_room(app);
    let top_pad = effective_top_pad(app);
    let bottom_room = if views::outside_above(app) { 0.0 } else { room };
    let n = &mut app.notch;
    let pill = app.cfg.music_shown() && n.pill_alpha.value > 0.01;
    let outside_w = notice_size.map_or(if pill { n.pill_w.value } else { 0.0 }, |(w, _)| w);
    let span_w = if outside_w > n.w.value {
        (outside_w * 2.0 - n.w.value).min(MAX_NOTCH_W)
    } else {
        n.w.value
    };
    let max_w = span_w + 2.0 * (FLARE + SHADOW);
    let win_w = max_w.ceil();
    let win_h = (top_pad + n.h.value + SHADOW + bottom_room).ceil().max(8.0);
    n.win = (win_w, win_h);
    let scale = n.scale;
    let (pw, ph) = ((win_w * scale).ceil() as i32, (win_h * scale).ceil() as i32);
    // Sized once for the largest state so growing never reallocates mid-animation.
    let (cap_w, cap_h) = max_window_px(scale);
    n.surface.ensure(pw.max(cap_w), ph.max(cap_h));
    if n.rt.is_none() {
        n.rt = Some(gfx::dc_render_target(&app.gfx)?);
    }
    let rt = n.rt.clone().expect("render target");
    let dc = n.surface.dc;
    unsafe {
        rt.BindDC(dc, &RECT { left: 0, top: 0, right: pw, bottom: ph })?;
        rt.SetDpi(96.0 * scale, 96.0 * scale);
        rt.BeginDraw();
    }
    let gfx = app.gfx.clone();
    let target: ID2D1RenderTarget = rt.cast()?;
    let mut cv = Canvas::new(&gfx, target)?;
    cv.set_text_shadow(gfx::TextShadow::from_config(&app.cfg.text_shadow));
    cv.clear(C::CLEAR);
    app.notch.hits.clear();
    // Everything is drawn from the notch's own top-left; the gap above a floating notch shifts it down.
    cv.translate(0.0, top_pad);
    views::draw_notch(&mut cv, app);
    let end = unsafe { rt.EndDraw(None, None) };
    if let Err(e) = end {
        app.notch.rt = None;
        app.notch.art = None;
        app.notch.bitmaps.clear();
        app.notch.glass.forget_target();
        return Err(e);
    }
    let t1 = Instant::now();
    present(app, pw, ph);
    let ms = |d: std::time::Duration| d.as_secs_f32() * 1000.0;
    Ok((ms(t1 - t0), ms(t1.elapsed())))
}

pub fn avail_work_rect(m: &Monitor, gap_px: f32, scale: f32) -> RECT {
    let margin = (gap_px * scale).round() as i32;
    RECT {
        left: m.work_rect.left + margin,
        top: m.work_rect.top + margin,
        right: (m.work_rect.right - margin).max(m.work_rect.left + margin + 1),
        bottom: (m.work_rect.bottom - margin).max(m.work_rect.top + margin + 1),
    }
}

pub fn body_origin_px(app: &App) -> (i32, i32) {
    let n = &app.notch;
    let scale = n.scale;
    let margin = if app.cfg.style() == NotchStyle::Floating { app.cfg.gap_px() } else { 0.0 };
    let mut avail = avail_work_rect(&n.monitor, margin, scale);
    if app.cfg.style() == NotchStyle::Docked && n.pos_y.value <= 0.05 && side_edge(app) == SideEdge::None {
        let flare = (FLARE * scale).round() as i32;
        avail.left += flare;
        avail.right = (avail.right - flare).max(avail.left + 1);
    }
    let bw = (n.w.value * scale).round() as i32;
    let bh = (n.h.value * scale).round() as i32;
    let tx = (avail.right - avail.left - bw).max(0) as f32;
    let ty = (avail.bottom - avail.top - bh).max(0) as f32;
    let bx = avail.left + (n.pos_x.value * tx).round() as i32;
    let by = avail.top + (n.pos_y.value * ty).round() as i32;
    let m = n.monitor.rect;
    (bx.clamp(m.left, (m.right - bw).max(m.left)), by.clamp(m.top, (m.bottom - bh).max(m.top)))
}

pub fn window_origin_px(app: &App, pw: i32) -> (i32, i32) {
    let n = &app.notch;
    let at_rest_top_center = !app.cfg.is_positioned() && (n.pos_x.value - 0.5).abs() < 0.001 && n.pos_y.value.abs() < 0.001;
    if at_rest_top_center {
        let m = &n.monitor.rect;
        return ((m.left + m.right) / 2 - pw / 2, n.monitor.top);
    }
    let (bx, by) = body_origin_px(app);
    let scale = n.scale;
    let pad_x = (n.body().x * scale).round() as i32;
    let pad_y = (effective_top_pad(app) * scale).round() as i32;
    (bx - pad_x, by - pad_y)
}

pub(super) fn present(app: &App, pw: i32, ph: i32) {
    let (x, y) = window_origin_px(app, pw);
    let n = &app.notch;
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    unsafe {
        let _ = UpdateLayeredWindow(
            n.hwnd,
            None,
            Some(&POINT { x, y }),
            Some(&SIZE { cx: pw, cy: ph }),
            Some(n.surface.dc),
            Some(&POINT { x: 0, y: 0 }),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        if !IsWindowVisible(n.hwnd).as_bool() {
            let _ = ShowWindow(n.hwnd, SW_SHOWNOACTIVATE);
            stacking::raise_for_interaction(app);
        }
    }
}

