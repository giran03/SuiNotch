//! Ties glass to the notch: which device and backdrop to use, when to capture the screen, which
//! colour the text should be, and the cached glass picture drawn under the notch's content. A
//! still notch shades nothing.

use std::time::Instant;

use windows::core::{w, BOOL};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, D2D1_BITMAP_PROPERTIES};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::backdrop::{self, Pixels, Texture, MARGIN};
use super::gpu::{Gpu, Params};
use super::live::{self, Backoff, Capture, Poll};
use super::{Contrast, LiveMode, Optics, Settings, Style};
use crate::anim::Spring;
use crate::app::App;
use crate::config::NotchStyle;
use crate::gfx::{Canvas, C, R};

pub const T_LIVE: usize = 10;
/// The thickness a hovered notch swells to.
pub const HOVER_LIFT: f32 = 1.12;
/// The swell spring runs in hundredths, so a spring's rest threshold does not make it jump.
const LIFT_UNITS: f32 = 100.0;
const PRESS_S: f32 = 0.45;
/// The strongest the pressed dip gets.
const PRESS_STRENGTH: f32 = 0.35;
/// The dip's size follows the notch's height, but an open notch is not one huge dip.
const PRESS_MAX_HEIGHT: f32 = 60.0;
/// The merge radius the lyric pill melts in with, when droplets are on.
const DROPLET_K: f32 = 28.0;

/// One capsule in notch DIPs.
#[derive(Clone, Copy)]
pub struct Capsule {
    pub rect: R,
    pub radius: f32,
}

pub struct Host {
    /// Windows' transparency effects are on and this is not a remote session.
    pub transparency: bool,
    /// Windows' animation effects are on.
    pub animations: bool,
    gpu: Option<Gpu>,
    /// The CPU driver could not be created; the notch stays solid.
    broken: bool,
    /// The graphics driver could not be used, so live capture is unavailable.
    pub no_hardware: bool,
    blank: Option<Texture>,
    wall_pixels: Option<Pixels>,
    wall: Option<Texture>,
    wall_wanted: String,
    /// Counts changes of the backdrop picture, so the cached glass knows to redraw.
    generation: u64,
    capture: Option<Capture>,
    backoff: Backoff,
    live_timer: u32,
    excluded: bool,
    /// Liquid Glass is dark (white text) rather than light.
    dark: bool,
    /// The colour the notch's white text is drawn in, when it is not white.
    pub ink: Option<C>,
    luma: Option<(u64, [i32; 4], f32)>,
    luma_at: Option<Instant>,
    luma_staging: Option<((u32, u32), ID3D11Texture2D)>,
    luma_px: Vec<u8>,
    pub lift: Spring,
    press: Option<(f32, f32, Instant)>,
    key: Option<(Params, u64, i32, i32)>,
    pixels: Vec<u8>,
    size: (u32, u32),
    stamp: u64,
    bitmap: Option<((u32, u32), u64, ID2D1Bitmap)>,
    /// A glass picture is ready to draw this frame.
    ready: bool,
    song_tint: super::song_tint::SongTint,
    pub song_fading: bool,
}

impl Default for Host {
    fn default() -> Self {
        let mut h = Host {
            transparency: true,
            animations: true,
            gpu: None,
            broken: false,
            no_hardware: false,
            blank: None,
            wall_pixels: None,
            wall: None,
            wall_wanted: String::new(),
            generation: 0,
            capture: None,
            backoff: Backoff::default(),
            live_timer: 0,
            excluded: false,
            dark: true,
            ink: None,
            luma: None,
            luma_at: None,
            luma_staging: None,
            luma_px: Vec::new(),
            lift: Spring::new(LIFT_UNITS, 0.30, 0.8),
            press: None,
            key: None,
            pixels: Vec::new(),
            size: (0, 0),
            stamp: 0,
            bitmap: None,
            ready: false,
            song_tint: Default::default(),
            song_fading: false,
        };
        h.read_system();
        h
    }
}

fn transparency_effects() -> bool {
    let mut value = 1u32;
    let mut size = 4u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    read.is_err() || value != 0
}

fn animation_effects() -> bool {
    let mut on = BOOL(1);
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut BOOL as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    read.is_err() || on.as_bool()
}

impl Host {
    pub fn read_system(&mut self) {
        let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
        self.transparency = transparency_effects() && !remote;
        self.animations = animation_effects();
    }

    /// Liquid Glass is chosen and can be drawn.
    pub fn active(&self, s: &Settings) -> bool {
        s.is_glass() && self.transparency && !self.broken
    }

    /// Forgets earlier live failures, after the user changes the live choice.
    pub fn retry_live(&mut self) {
        self.backoff.reset();
        self.no_hardware = false;
    }

    /// The target of the hover swell.
    pub fn set_hover(&mut self, s: &Settings, hovering: bool) {
        let on = hovering && self.animations && self.active(s);
        self.lift.set(if on { HOVER_LIFT * LIFT_UNITS } else { LIFT_UNITS });
    }

    /// A click dips the glass at (x, y), in window DIPs.
    pub fn press(&mut self, s: &Settings, x: f32, y: f32) {
        if s.liquid_press && self.animations && self.active(s) {
            self.press = Some((x, y, Instant::now()));
        }
    }

    /// Whether an effect still needs frames.
    pub fn animating(&mut self) -> bool {
        if self.press.is_some_and(|p| p.2.elapsed().as_secs_f32() >= PRESS_S) {
            self.press = None;
        }
        self.press.is_some()
    }

    fn drop_device(&mut self) {
        self.gpu = None;
        self.blank = None;
        self.wall = None;
        self.capture = None;
        self.key = None;
        self.luma = None;
        self.luma_staging = None;
        self.luma_px.clear();
    }

    /// The device for the current choices: the graphics driver only while live capture may run.
    fn ensure_device(&mut self, s: &Settings) -> bool {
        let want_hardware = s.live != LiveMode::Off && !self.no_hardware;
        if self.gpu.as_ref().is_some_and(|g| g.hardware == want_hardware) {
            return true;
        }
        self.drop_device();
        let mut gpu = Gpu::new(want_hardware);
        if want_hardware && gpu.is_err() {
            crate::log("glass: no graphics device, live capture is unavailable");
            self.no_hardware = true;
            gpu = Gpu::new(false);
        }
        match gpu.and_then(|g| Texture::solid(&g, 1, 1, [44, 40, 40, 255]).map(|b| (g, b))) {
            Ok((g, blank)) => {
                self.gpu = Some(g);
                self.blank = Some(blank);
                self.generation += 1;
                true
            }
            Err(e) => {
                crate::log(&format!("glass: cannot draw, using a solid surface: {e}"));
                self.broken = true;
                false
            }
        }
    }

    /// The picture arrived from the worker; stale ones are ignored.
    pub fn wallpaper_ready(&mut self, signature: &str, pixels: Pixels) -> bool {
        if signature != self.wall_wanted {
            return false;
        }
        self.wall_pixels = Some(pixels);
        self.wall = None;
        self.generation += 1;
        true
    }

    fn upload_wallpaper(&mut self) {
        if self.wall.is_some() {
            return;
        }
        if let (Some(gpu), Some(px)) = (self.gpu.as_ref(), self.wall_pixels.as_ref()) {
            match Texture::from_pixels(gpu, px) {
                Ok(t) => {
                    self.wall = Some(t);
                    self.generation += 1;
                }
                Err(e) => crate::log(&format!("glass: cannot upload the wallpaper: {e}")),
            }
        }
    }

    /// Draws the prepared glass at window position (0, 0). Returns false when there is none.
    pub fn paint(&mut self, cv: &Canvas, gap: f32, scale: f32) -> bool {
        if !self.ready {
            return false;
        }
        let (w, h) = self.size;
        let recreate = self.bitmap.as_ref().is_none_or(|b| b.0 != (w, h));
        if recreate {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0 * scale,
                dpiY: 96.0 * scale,
            };
            let made = unsafe { cv.rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(self.pixels.as_ptr() as *const _), w * 4, &props) };
            self.bitmap = made.ok().map(|b| ((w, h), self.stamp, b));
        } else if let Some((_, cached_stamp, bitmap)) = &mut self.bitmap {
            if *cached_stamp != self.stamp {
                if unsafe { bitmap.CopyFromMemory(None, self.pixels.as_ptr() as *const _, w * 4) }.is_ok() {
                    *cached_stamp = self.stamp;
                } else {
                    self.bitmap = None;
                    return false;
                }
            }
        }
        let Some((_, _, bitmap)) = &self.bitmap else { return false };
        // The notch draws from its own top-left, `gap` below the window's.
        cv.bitmap(bitmap, R::new(0.0, -gap, w as f32 / scale, h as f32 / scale), 1.0);
        true
    }

    /// The render target was replaced, so its bitmaps are gone.
    pub fn forget_target(&mut self) {
        self.bitmap = None;
    }
}

#[cfg(test)]
pub fn test_wallpaper(app: &mut App, pixel: impl Fn(u32, u32) -> [u8; 4]) {
    let r = region(app);
    let wall = backdrop::query(app.notch.monitor.rect);
    let signature = wall.signature(r);
    let (w, h) = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
    let mut pbgra = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            pbgra.extend(pixel(x, y));
        }
    }
    app.notch.glass.wall_wanted = signature.clone();
    app.notch.glass.wallpaper_ready(&signature, Pixels { w, h, pbgra });
}

/// The screen rectangle the backdrop covers: the notch's largest window plus a margin.
fn region(app: &App) -> RECT {
    let n = &app.notch;
    let m = &n.monitor.rect;
    let (w, h) = crate::notch::max_window_px(n.scale);
    if !app.cfg.is_positioned() && (n.pos_x.value - 0.5).abs() < 0.001 && n.pos_y.value.abs() < 0.001 {
        let left = (m.left + m.right) / 2 - w / 2 - MARGIN;
        return RECT { left, top: n.monitor.top - MARGIN, right: left + w + 2 * MARGIN, bottom: n.monitor.top + h + MARGIN };
    }
    let pw = (n.win.0 * n.scale).ceil() as i32;
    let (wx, wy) = crate::notch::window_origin_px(app, pw);
    // Quantize to 256px tiles with extra padding so dragging rarely reallocates the backdrop/capture.
    let q = 256;
    let pad = MARGIN + q;
    let left = ((wx - pad - m.left).div_euclid(q) * q + m.left).max(m.left);
    let top = ((wy - pad - m.top).div_euclid(q) * q + m.top).max(m.top);
    let right = (left + w + pad * 2).min(m.right);
    let bottom = (top + h + pad * 2).min(m.bottom);
    RECT { left, top, right: right.max(left + 1), bottom: bottom.max(top + 1) }
}

/// Looks for a new wallpaper behind the notch and reads it on a worker thread. Cheap when nothing
/// changed, so it can be called now and then.
pub fn check_wallpaper(app: &mut App) {
    if !app.notch.glass.active(&app.cfg.liquid) {
        return;
    }
    let region = region(app);
    let wall = backdrop::query(app.notch.monitor.rect);
    let signature = wall.signature(region);
    if signature == app.notch.glass.wall_wanted {
        return;
    }
    app.notch.glass.wall_wanted = signature.clone();
    std::thread::spawn(move || {
        let pixels = backdrop::wallpaper(region, &wall);
        crate::events::post(crate::events::Event::Wallpaper { signature, pixels });
    });
}

fn wants_capture(app: &App) -> bool {
    let (n, s) = (&app.notch, &app.cfg.liquid);
    if n.hidden || !n.glass.active(s) {
        return false;
    }
    match s.live {
        LiveMode::Off => false,
        LiveMode::Always => true,
        // The closed notch stays on the wallpaper; anything open over other windows goes live.
        LiveMode::Auto => n.expanded || n.drag_over || n.alert.is_some() || n.hud.is_some(),
    }
}

fn stop_capture(app: &mut App) {
    let hwnd = app.notch.hwnd;
    let g = &mut app.notch.glass;
    if g.capture.take().is_some() {
        g.generation += 1;
        g.luma = None;
    }
    // The notch appears in screenshots again whenever nothing is capturing.
    if g.excluded {
        unsafe {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
        }
        g.excluded = false;
    }
    if g.live_timer != 0 {
        unsafe {
            let _ = KillTimer(Some(hwnd), T_LIVE);
        }
        g.live_timer = 0;
    }
}

fn on_battery(app: &App) -> bool {
    app.last_battery.is_some_and(|(_, plugged_in)| !plugged_in)
}

/// Starts, retries or stops live capture to match the notch and the settings.
pub fn sync_live(app: &mut App) {
    if !wants_capture(app) {
        stop_capture(app);
        return;
    }
    if !app.notch.glass.ensure_device(&app.cfg.liquid) || app.notch.glass.no_hardware {
        stop_capture(app);
        return;
    }
    let (region, monitor, hwnd) = (region(app), app.notch.monitor.rect, app.notch.hwnd);
    let interval = live::poll_ms(on_battery(app), app.cfg.liquid.capture_fps);
    let g = &mut app.notch.glass;
    if g.capture.as_ref().is_some_and(|c| c.monitor() != monitor) {
        g.capture = None;
    }
    if let (Some(gpu), Some(cap)) = (g.gpu.as_ref(), g.capture.as_mut()) {
        if cap.retarget(gpu, region) {
            g.generation += 1;
            g.luma = None;
        }
    }
    if g.capture.is_none() && g.backoff.ready(Instant::now()) {
        // Excluded from capture first, or the glass would refract itself.
        if !g.excluded {
            g.excluded = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) }.is_ok();
        }
        if g.excluded {
            g.capture = g.gpu.as_ref().and_then(|gpu| Capture::new(gpu, monitor, region));
        }
        if g.capture.is_none() {
            g.backoff.failed(Instant::now());
        }
    }
    if g.capture.is_none() {
        // Waiting to retry: back on the wallpaper, and visible to screenshots meanwhile.
        if g.excluded {
            unsafe {
                let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
            }
            g.excluded = false;
        }
    }
    // While waiting, the same timer looks for the moment to retry, less often.
    let interval = if g.capture.is_some() { interval } else { 1000 };
    if g.live_timer != interval {
        unsafe { SetTimer(Some(hwnd), T_LIVE, interval, None) };
        g.live_timer = interval;
    }
}

/// One tick of the capture timer. True when the picture changed and the notch should redraw.
pub fn live_tick(app: &mut App) -> bool {
    sync_live(app);
    let g = &mut app.notch.glass;
    let (Some(gpu), Some(capture)) = (g.gpu.as_ref(), g.capture.as_mut()) else { return false };
    match capture.poll(gpu) {
        Poll::Updated => {
            g.backoff.reset();
            g.generation += 1;
            true
        }
        Poll::Unchanged => false,
        Poll::Lost => {
            g.backoff.failed(Instant::now());
            g.capture = None;
            g.generation += 1;
            true
        }
    }
}

/// How dark the text-bearing glass is, and the colour of the text on it.
fn ink_for(s: &Settings, dark: bool, accent: C) -> Option<C> {
    match s.text_color.as_str() {
        "" => {}
        "accent" => return Some(accent),
        hex => return super::parse_hex(hex),
    }
    match s.contrast {
        Contrast::Light => None,
        Contrast::Dark => Some(C::hex(super::DARK_INK)),
        Contrast::Auto => (!dark).then(|| C::hex(super::DARK_INK)),
    }
}

/// Where a capsule sits in the backdrop texture, in pixels.
fn in_backdrop(rect: R, origin: [f32; 2], gap: f32, scale: f32) -> [i32; 4] {
    let x = (origin[0] + rect.x * scale) as i32;
    let y = (origin[1] + (rect.y + gap) * scale) as i32;
    // Snapped, so a morphing notch does not remeasure the brightness every frame.
    let snap = |v: i32| v / 16 * 16;
    [snap(x), snap(y), snap(x + (rect.w * scale) as i32) + 16, snap(y + (rect.h * scale) as i32) + 16]
}

/// Works out this frame's text colour and, for Liquid Glass, shades the glass for the notch's body
/// and the lyric pill into a `w` x `h` pixel picture. `shade` is how visible the drop shadow is.
pub fn prepare(app: &mut App, body: Capsule, pill: Option<(Capsule, f32)>, shade: f32, w: i32, h: i32) {
    app.notch.glass.ready = false;
    // Stops any capture first when glass is off, the notch is hidden or the mode no longer asks.
    sync_live(app);
    let accent = crate::views::accent(app);
    let s = &app.cfg.liquid;
    if !app.notch.glass.active(s) {
        // A solid surface: only White is light, and the Liquid Glass fallback is dark.
        app.notch.glass.ink = ink_for(s, s.style != Style::White, accent);
        // Solid styles need no device.
        if app.notch.glass.gpu.is_some() {
            app.notch.glass.drop_device();
        }
        return;
    }
    if app.notch.glass.wall_wanted.is_empty() {
        check_wallpaper(app);
    }
    if !app.notch.glass.ensure_device(&app.cfg.liquid) {
        return;
    }
    app.notch.glass.upload_wallpaper();

    let n = &app.notch;
    let (scale, gap, pos_y) = (n.scale, crate::notch::effective_top_pad(app), n.pos_y.value);
    let region = region(app);
    let m = n.monitor.rect;
    let (window_left, window_top) = crate::notch::window_origin_px(app, w);
    let side = crate::notch::side_anchor(app);
    let style = if side == crate::notch::SideEdge::None && pos_y > 0.05 && app.cfg.style() == NotchStyle::Docked {
        NotchStyle::Floating
    } else {
        app.cfg.style()
    };
    let music_active = app.cfg.music_shown() && app.media.is_some();
    let artwork = app.art_color.filter(|_| music_active);
    let s = app.cfg.liquid.clone();
    let song_colors = app.art_colors.filter(|_| s.gradient_from_music && music_active);
    let open_k = app.notch.open.value.clamp(0.0, 1.0);

    let g = &mut app.notch.glass;
    let Some(gpu) = g.gpu.as_mut() else { return };
    let live_picture = g.capture.as_ref().filter(|c| c.filled).map(|c| &c.backdrop);
    let picture = live_picture.or(g.wall.as_ref());
    let origin = [(window_left - region.left) as f32, (window_top - region.top) as f32];

    // Light or dark follows what is behind the notch itself.
    let need_luma = s.contrast == Contrast::Auto || s.overrides.tint_color.is_none();
    let mut luma = None;
    if need_luma {
        if let Some(t) = picture {
            let area = in_backdrop(body.rect, origin, gap, scale);
            let morph_throttled = g.luma_at.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(150));
            luma = match g.luma {
                Some((gen, a, l)) if gen == g.generation && (a == area || morph_throttled) => Some(l),
                _ => {
                    let measured = t.luma(gpu, area, &mut g.luma_staging, &mut g.luma_px);
                    if let Some(l) = measured {
                        g.luma = Some((g.generation, area, l));
                        g.luma_at = Some(Instant::now());
                    }
                    measured
                }
            };
        }
    }
    g.dark = match s.contrast {
        Contrast::Light => true,
        Contrast::Dark => false,
        Contrast::Auto => luma.is_none_or(|l| super::backdrop_is_dark(l, g.dark)),
    };
    g.ink = ink_for(&s, g.dark, accent);

    let mut optics: Optics = super::resolve(&s, g.dark, accent);
    // The open notch holds small, dim text, so it is tinted more unless the user chose an opacity.
    if s.overrides.tint_opacity.is_none() {
        optics.tint.3 += 0.2 * open_k;
    }
    if let (Some(l), true) = (luma, s.overrides.tint_color.is_none()) {
        optics.tint.3 = optics.tint.3.max(super::readable_tint_floor(l, g.dark));
    }
    if let (true, Some(art)) = (s.accent_bleed, artwork) {
        optics.tint = optics.tint.mix(C(art.0, art.1, art.2, optics.tint.3), 0.4);
        optics.tint.3 = (optics.tint.3 + 0.08).min(1.0);
    }
    g.song_fading = g.song_tint.apply(
        &mut optics,
        song_colors,
        g.dark,
        s.overrides.tint_opacity.is_some(),
        s.song_gradient_intensity,
        !g.animations,
        Instant::now(),
    );
    if song_colors.is_some() && s.song_gradient_animate && g.animations && app.media.as_ref().is_some_and(|m| m.info.playing) {
        let secs = app.started.elapsed().as_secs_f32();
        optics.grad_angle += (secs * 0.45).sin() * 20.0;
        g.song_fading = true;
    }

    let mut p = Params::default();
    p.set_optics(&optics, scale, s.light_angle);
    p.shadow = optics.shadow * shade;
    p.shadow_reach = 6.0f32.max(19.0 * scale.min(1.15));
    let lift = 1.0 + (g.lift.value / LIFT_UNITS - 1.0) * optics.hover_lift;
    p.prism = if s.prism_hover { 1.0 } else { 0.0 };

    // Snapped edges, not widths, or one side goes soft.
    let px = |c: Capsule| {
        let (x0, x1) = ((c.rect.x * scale).round(), (c.rect.right() * scale).round());
        let (y0, y1) = (((c.rect.y + gap) * scale).round(), ((c.rect.bottom() + gap) * scale).round());
        [x0, y0, x1 - x0, y1 - y0]
    };
    let radius = body.radius * scale;
    let mut rect = px(body);
    let flare = if style == NotchStyle::Docked && side == crate::notch::SideEdge::None {
        (crate::notch::FLARE * scale).min(rect[3] * 0.8)
    } else {
        0.0
    };
    if style != NotchStyle::Floating {
        let extra = radius + 20.0 * scale;
        match side {
            crate::notch::SideEdge::Left => {
                rect[0] -= extra;
                rect[2] += extra;
            }
            crate::notch::SideEdge::Right => {
                rect[2] += extra;
            }
            crate::notch::SideEdge::None if pos_y <= 0.05 => {
                // Runs off the top of the screen, so those corners are square.
                rect[1] -= extra;
                rect[3] += extra;
            }
            crate::notch::SideEdge::None => {}
        }
    }
    p.push_shape(rect, radius, lift, flare);
    if let Some((capsule, shown)) = pill {
        p.push_shape(px(capsule), capsule.radius * scale, 1.0, 0.0);
        if s.droplet && g.animations {
            let melt = (1.0 - shown).clamp(0.0, 1.0);
            p.smooth_k += (DROPLET_K * scale - p.smooth_k).max(0.0) * melt;
        }
    }

    if let Some((x, y, since)) = g.press {
        let t = since.elapsed().as_secs_f32() / PRESS_S;
        let curve = press_curve(t);
        let height = body.rect.h.min(PRESS_MAX_HEIGHT);
        p.press = [x * scale, y * scale, 0.9 * height * scale, PRESS_STRENGTH * curve];
    }
    let texture = picture.or(g.blank.as_ref());
    let Some(texture) = texture else { return };
    p.tex_size = [texture.w as f32, texture.h as f32];
    if picture.is_some() {
        p.tex_origin = origin;
        // Nothing real lies beyond the screen's edges.
        let u = |screen_x: i32| (screen_x - region.left) as f32 / texture.w as f32;
        let v = |screen_y: i32| (screen_y - region.top) as f32 / texture.h as f32;
        let half = 0.5 / texture.w as f32;
        let half_v = 0.5 / texture.h as f32;
        p.valid = [
            u(m.left.max(region.left)) + half,
            v(m.top.max(region.top)) + half_v,
            u(m.right.min(region.right)) - half,
            v(m.bottom.min(region.bottom)) - half_v,
        ];
    }

    let (w, h) = (w.max(1) as u32, h.max(1) as u32);
    let key = (p, g.generation, w as i32, h as i32);
    if g.key != Some(key) {
        let backdrop = texture.clone();
        match gpu.render(&p, &backdrop, w, h, &mut g.pixels) {
            Ok(()) => {
                g.size = (w, h);
                g.stamp += 1;
                g.key = Some(key);
            }
            Err(e) => {
                // A removed or reset device is rebuilt on the next frame.
                crate::log(&format!("glass: draw failed: {e}"));
                g.drop_device();
                return;
            }
        }
    }
    g.ready = true;
}

/// A quick sine into the dip, then a damped wobble back out. `t` runs 0 to 1.
fn press_curve(t: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    let t = t.clamp(0.0, 1.0);
    if t < 0.25 {
        (t / 0.25 * FRAC_PI_2).sin()
    } else {
        let q = (t - 0.25) / 0.75;
        (1.5 * PI * q).cos() * (1.0 - q)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dip_starts_and_ends_flat() {
        assert!(press_curve(0.0).abs() < 1e-5);
        assert!((press_curve(0.25) - 1.0).abs() < 1e-5);
        assert!(press_curve(1.0).abs() < 1e-5);
    }

    #[test]
    fn text_colour_follows_contrast_and_custom_choices() {
        let mut s = Settings::default();
        assert_eq!(ink_for(&s, true, C::WHITE), None);
        assert_eq!(ink_for(&s, false, C::WHITE), Some(C::hex(super::super::DARK_INK)));
        s.contrast = Contrast::Light;
        assert_eq!(ink_for(&s, false, C::WHITE), None);
        s.text_color = "#fde68a".into();
        assert_eq!(ink_for(&s, false, C::WHITE), super::super::parse_hex("#fde68a"));
    }
}
