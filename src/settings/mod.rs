//! Settings window. Custom drawn with Direct2D: a sidebar of categories and grouped cards of
//! controls. Every change applies instantly and is saved.
#![allow(unpredictable_function_pointer_comparisons)]

use std::collections::HashMap;
use std::time::Instant;

use windows::core::{w, Interface, Result, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::anim::Spring;
use crate::app::{self, App};
use crate::changelog;
use crate::config::{self, Config, ACCENTS};
use crate::gfx::{self, icon, Align, Canvas, C, R};
use crate::sys::{self, Monitor};
use crate::update::{self, Status};

mod controls;
mod diag;
pub(crate) mod glass;
mod pages;
mod preview;
mod search;
pub(crate) mod sounds;

use controls::*;
use preview::ROW_PREVIEW;

pub const SOUNDS_PAGE: usize = 11;
pub const ABOUT_PAGE: usize = 12;
/// Shown in the sidebar right after Appearance (see `NAV`).
pub const GLASS_PAGE: usize = 13;
/// "What's new": reached from About, so it has no sidebar entry of its own.
pub const CHANGELOG_PAGE: usize = 14;
/// Diagnostics: also reached from About.
pub const DIAG_PAGE: usize = 15;
/// The sidebar's order, by page. About is last, pinned to the bottom.
const NAV: [usize; 9] = [0, 1, 2, 3, 4, 8, SOUNDS_PAGE, CHANGELOG_PAGE, ABOUT_PAGE];
/// Longest text the search box takes.
const MAX_QUERY_CHARS: usize = 40;
pub const DEVELOPER: &str = "CafeTako";
pub const SUPPORT_EMAIL: &str = "support@cafetako.com";
pub const COFFEE_URL: &str = "https://buymeacoffee.com/cafetako";
const W: f32 = 980.0;
const H: f32 = 680.0;
const SIDEBAR: f32 = 256.0;
const CONTENT_PAD: f32 = 36.0;
const TITLE_H: f32 = 44.0;
const WM_MOUSELEAVE: u32 = 0x02A3;
const T_ANIM: usize = 1;

const BG: C = C(0.075, 0.078, 0.09, 1.0);
const SIDE: C = C(0.105, 0.108, 0.125, 1.0);
const CARD: C = C(0.135, 0.14, 0.16, 1.0);
const LINE: C = C(1.0, 1.0, 1.0, 0.06);
const DIM: C = C(1.0, 1.0, 1.0, 0.52);

/// Popup menus share the Settings window's surface colour.
pub(crate) fn menu_surface() -> C {
    SIDE
}

/// Popup corner radius in DIPs, matching `set_corners`: Soft roundness gets the small Windows corner.
pub(crate) fn menu_corner_dip(roundness: usize) -> f32 {
    if roundness == 0 { 4.0 } else { 8.0 }
}

struct Category {
    name: &'static str,
    glyph: char,
    tile: u32,
}

const CATEGORIES: [Category; 15] = [
    Category { name: "General", glyph: icon::SETTINGS, tile: 0x8E8E93 },
    Category { name: "Display", glyph: icon::DISPLAY, tile: 0x5E5CE6 },
    Category { name: "Appearance & Glass", glyph: icon::COLOR, tile: 0x3BA7FF },
    Category { name: "Music & lyrics", glyph: icon::MUSIC, tile: 0xFF375F },
    Category { name: "Productivity", glyph: icon::CHECK, tile: 0x30B85A },
    Category { name: "Calendar", glyph: icon::CALENDAR, tile: 0xFF453A },
    Category { name: "Pomodoro", glyph: icon::TIMER, tile: 0xFF7A1A },
    Category { name: "Water", glyph: '\u{0}', tile: 0x0A84FF },
    Category { name: "Shelf & Clipboard", glyph: icon::FOLDER, tile: 0xF5B400 },
    Category { name: "Clipboard", glyph: icon::CLIPBOARD, tile: 0xBF5AF2 },
    Category { name: "HUD & popups", glyph: icon::BELL, tile: 0x32ADE6 },
    Category { name: "HUD & Sounds", glyph: icon::BELL, tile: 0xA78BFA },
    Category { name: "About", glyph: icon::INFO, tile: 0x636366 },
    Category { name: "Glass", glyph: icon::COLOR, tile: 0x3BA7FF },
    Category { name: "Updates", glyph: '\u{E777}', tile: 0x0A84FF },
];

/// Where a page sits in the sidebar; merged pages map to their combined tab, and subpages belong to About.
fn nav_pos(page: usize) -> usize {
    let canonical = match page {
        GLASS_PAGE => 2,
        5..=7 => 4,
        9 => 8,
        10 => SOUNDS_PAGE,
        _ => page,
    };
    NAV.iter().position(|p| *p == canonical).unwrap_or(NAV.len() - 1)
}

type BoolField = fn(&mut Config) -> &mut bool;
type IndexField = fn(&mut Config) -> &mut usize;
type NumField = fn(&mut Config) -> &mut u32;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Act {
    Sound(sounds::Action),
    Page(usize),
    /// An outline item under "On this page" that smoothly scrolls to that section.
    Section(usize),
    /// An in-page button that switches pages (scrolls with the content, unlike the sidebar).
    Link(usize),
    Close,
    Minimize,
    Toggle(BoolField),
    Seg(IndexField, usize),
    Step(NumField, i32, u32, u32),
    Display(Option<usize>),
    DisplayFollow,
    DisplayFollowMouse,
    /// Show or hide the notch page at this index of `Page::ALL`.
    PageToggle(usize),
    PasteCalendar,
    RefreshCalendar,
    RemoveCalendar,
    ClearClips,
    ClearLyricsCache,
    OpenLyricsFolder,
    LyricsSource,
    ClearRecent,
    /// A search result: its position in the search index.
    Found(usize),
    SearchClear,
    DebugUpdates,
    DebugHud,
    DebugNotice,
    DiagRefresh,
    DiagCopy,
    OpenLog,
    Accent(usize),
    OpenData,
    ClearShelf,
    ResetWater,
    /// Put every setting back to a fresh install's; the first press only asks to be pressed again.
    ResetAll,
    Website,
    Support,
    Coffee,
    CheckUpdate,
    InstallUpdate,
    Slider(crate::glass::Knob),
    KnobReset(crate::glass::Knob),
    Choice(glass::Choice, usize),
    Swatch(glass::Paint, usize),
    PickColor(glass::Paint),
    GlassReset,
}

struct ScrollDrag {
    start_y: f32,
    start_scroll: f32,
    last_y: f32,
    last_at: Instant,
    vel: f32,
    dragging: bool,
}

pub struct SettingsWindow {
    hwnd: HWND,
    rt: Option<ID2D1HwndRenderTarget>,
    page: usize,
    scroll: Spring,
    content_h: f32,
    /// Section headers and their scroll offsets collected while laying out the current page.
    outline: Vec<(String, f32)>,
    hits: Vec<(R, Act)>,
    hover: Option<Act>,
    pressed: Option<Act>,
    knobs: HashMap<usize, Spring>,
    segs: HashMap<usize, Spring>,
    side_sel: Spring,
    monitors: Vec<Monitor>,
    /// What is typed in the sidebar's search box; results replace the page while it isn't empty.
    query: String,
    /// Troubleshooting details for the Diagnostics page, taken when it opens or is refreshed.
    diag: diag::Diag,
    /// Reset all settings was pressed once and waits for a second press.
    confirm_reset: bool,
    sound: sounds::State,
    /// The slider being dragged, and the settings from before the drag began.
    drag: Option<(crate::glass::Knob, Config)>,
    /// Left-click drag-to-scroll state for the page content area.
    scroll_drag: Option<ScrollDrag>,
    /// Roundness step the window corners were last set for.
    corners: usize,
    anim_running: bool,
    mouse_tracked: bool,
    mouse: (f32, f32),
    last: Instant,
    scale: f32,
}

// ------------------------------------------------------------------ lifecycle

pub fn open(page: Option<usize>) {
    let existing = app::with(|app| app.settings.as_ref().map(|s| s.hwnd)).flatten();
    if let Some(hwnd) = existing {
        app::with(|app| {
            if let (Some(s), Some(p)) = (app.settings.as_mut(), page) {
                if p != SOUNDS_PAGE { s.sound.leave(); }
                s.page = p;
                s.query.clear();
                s.confirm_reset = false;
                s.scroll.snap(0.0);
            }
        });
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        return;
    }
    let hwnd = match create_window() {
        Ok(h) => h,
        Err(e) => return crate::log(&format!("cannot open settings: {e}")),
    };
    let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
    app::with(|app| {
        let page = page.unwrap_or(0);
        app.settings = Some(SettingsWindow {
            hwnd,
            rt: None,
            page,
            scroll: Spring::new(0.0, 0.32, 1.0),
            content_h: 0.0,
            outline: Vec::new(),
            hits: Vec::new(),
            hover: None,
            pressed: None,
            knobs: HashMap::new(),
            segs: HashMap::new(),
            side_sel: Spring::new(nav_pos(page) as f32, 0.3, 0.86),
            monitors: sys::monitors(),
            query: String::new(),
            diag: diag::Diag::default(),
            confirm_reset: false,
            sound: sounds::State::default(),
            corners: usize::MAX,
            anim_running: false,
            mouse_tracked: false,
            drag: None,
            scroll_drag: None,
            mouse: (-1.0, -1.0),
            last: Instant::now(),
            scale: scale.max(1.0),
        });
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn create_window() -> Result<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: w!("SuiNotchSettings"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut info);
        let mut dpi = (96, 96);
        let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(mon, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dpi.0, &mut dpi.1);
        let s = dpi.0 as f32 / 96.0;
        let wa = info.rcWork;
        let w = ((W * s) as i32).min(wa.right - wa.left - 24);
        let h = ((H * s) as i32).min(wa.bottom - wa.top - 24);
        let x = (wa.left + wa.right - w) / 2;
        let y = (wa.top + wa.bottom - h) / 2;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("SuiNotchSettings"),
            w!("SuiNotch Settings"),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;
        windows::Win32::UI::Shell::DragAcceptFiles(hwnd, true);
        let dark: BOOL = true.into();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        Ok(hwnd)
    }
}

pub fn refresh(app: &App) {
    if let Some(s) = &app.settings {
        unsafe {
            let _ = InvalidateRect(Some(s.hwnd), None, false);
        }
    }
}

fn close(app: &mut App) {
    crate::sound::stop_preview();
    end_drag(app);
    if let Some(s) = app.settings.take() {
        unsafe {
            let _ = KillTimer(Some(s.hwnd), T_ANIM);
            let _ = DestroyWindow(s.hwnd);
        }
    }
}

// ------------------------------------------------------------------ window procedure

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCALCSIZE && wparam.0 != 0 {
        return LRESULT(0);
    }
    let r = app::with(|app| handle(app, hwnd, msg, wparam, lparam)).flatten();
    r.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}

fn handle(app: &mut App, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if app.settings.as_ref().map(|s| s.hwnd) != Some(hwnd) {
        return None;
    }
    let scale = app.settings.as_ref().map(|s| s.scale).unwrap_or(1.0);
    let pt = |lp: LPARAM| ((lp.0 & 0xffff) as i16 as f32 / scale, ((lp.0 >> 16) & 0xffff) as i16 as f32 / scale);
    match msg {
        WM_DROPFILES => {
            let drop = windows::Win32::UI::Shell::HDROP(wparam.0 as *mut _);
            let paths = sys::paths_from_hdrop(drop);
            unsafe { windows::Win32::UI::Shell::DragFinish(drop); }
            sounds::drop_files(app, paths);
            Some(LRESULT(0))
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            paint(app);
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            Some(LRESULT(0))
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_NCHITTEST => {
            let mut p = POINT { x: (lparam.0 & 0xffff) as i16 as i32, y: ((lparam.0 >> 16) & 0xffff) as i16 as i32 };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut p);
            }
            let (x, y) = (p.x as f32 / scale, p.y as f32 / scale);
            let s = app.settings.as_ref()?;
            let on_button = s.hits.iter().any(|(r, a)| matches!(a, Act::Close | Act::Minimize) && r.contains(x, y));
            Some(LRESULT(if y < TITLE_H && !on_button { HTCAPTION as isize } else { HTCLIENT as isize }))
        }
        WM_SIZE => {
            let s = app.settings.as_mut()?;
            if let Some(rt) = &s.rt {
                let (w, h) = ((lparam.0 & 0xffff) as u32, ((lparam.0 >> 16) & 0xffff) as u32);
                unsafe {
                    let _ = rt.Resize(&D2D_SIZE_U { width: w, height: h });
                }
            }
            if wparam.0 != SIZE_MINIMIZED as usize {
                invalidate(s);
            }
            None
        }
        WM_DPICHANGED => {
            let s = app.settings.as_mut()?;
            s.scale = ((wparam.0 & 0xffff) as f32 / 96.0).max(1.0);
            s.rt = None;
            let r = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            Some(LRESULT(0))
        }
        WM_MOUSEMOVE => {
            let (x, y) = pt(lparam);
            if drag_slider(app, x) {
                return Some(LRESULT(0));
            }
            let s = app.settings.as_mut()?;
            s.mouse = (x, y);
            if let Some(d) = s.scroll_drag.as_mut() {
                let dy = y - d.start_y;
                let now = Instant::now();
                let dt = (now - d.last_at).as_secs_f32();
                if dt > 0.001 {
                    let inst_vel = (y - d.last_y) / dt;
                    d.vel = d.vel * 0.5 + inst_vel * 0.5;
                    d.last_y = y;
                    d.last_at = now;
                }
                if !d.dragging && dy.abs() > 4.0 {
                    d.dragging = true;
                    s.pressed = None;
                }
                if d.dragging {
                    let max = (s.content_h - (H - TITLE_H - 16.0)).max(0.0);
                    let target = (d.start_scroll - dy).clamp(0.0, max);
                    s.scroll.set(target);
                    invalidate(s);
                    return Some(LRESULT(0));
                }
            }
            let hover = s.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, a)| *a);
            if hover != s.hover {
                s.hover = hover;
                invalidate(s);
            }
            if !s.mouse_tracked {
                s.mouse_tracked = true;
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            Some(LRESULT(0))
        }
        WM_MOUSELEAVE => {
            let s = app.settings.as_mut()?;
            s.mouse_tracked = false;
            s.hover = None;
            invalidate(s);
            Some(LRESULT(0))
        }
        WM_LBUTTONDOWN => {
            let (x, y) = pt(lparam);
            let hover = app.settings.as_ref().and_then(|s| s.hover);
            if let Some(Act::Slider(k)) = hover {
                let before = app.cfg.clone();
                let s = app.settings.as_mut()?;
                s.pressed = s.hover;
                s.drag = Some((k, before));
                unsafe {
                    SetCapture(hwnd);
                }
                drag_slider(app, x);
                return Some(LRESULT(0));
            }
            let s = app.settings.as_mut()?;
            s.pressed = s.hover;
            if x > SIDEBAR && y >= TITLE_H {
                s.scroll_drag = Some(ScrollDrag {
                    start_y: y,
                    start_scroll: s.scroll.target,
                    last_y: y,
                    last_at: Instant::now(),
                    vel: 0.0,
                    dragging: false,
                });
                unsafe {
                    SetCapture(hwnd);
                }
            }
            invalidate(s);
            Some(LRESULT(0))
        }
        // Losing the pointer ends a drag too, keeping where the slider got to.
        WM_CAPTURECHANGED => {
            if let Some(s) = app.settings.as_mut() {
                s.scroll_drag = None;
            }
            end_drag(app);
            None
        }
        WM_LBUTTONUP => {
            let (x, y) = pt(lparam);
            if app.settings.as_ref().is_some_and(|s| s.drag.is_some()) {
                end_drag(app);
                // The drag is already over, so the capture message this sends finds nothing to do.
                unsafe {
                    let _ = ReleaseCapture();
                }
                return Some(LRESULT(0));
            }
            if let Some(d) = app.settings.as_mut().and_then(|s| s.scroll_drag.take()) {
                unsafe {
                    let _ = ReleaseCapture();
                }
                if d.dragging {
                    if let Some(s) = app.settings.as_mut() {
                        if d.last_at.elapsed().as_secs_f32() < 0.08 && d.vel.abs() > 40.0 {
                            let max = (s.content_h - (H - TITLE_H - 16.0)).max(0.0);
                            let target = (s.scroll.target - d.vel * 0.14).clamp(0.0, max);
                            s.scroll.set(target);
                        }
                        s.pressed = None;
                        invalidate(s);
                    }
                    return Some(LRESULT(0));
                }
            }
            let s = app.settings.as_mut()?;
            let hit = s.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, a)| *a);
            let pressed = s.pressed.take();
            invalidate(s);
            if let (Some(a), Some(p)) = (hit, pressed) {
                if a == p {
                    act(app, a);
                }
            }
            Some(LRESULT(0))
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as i16 as f32 / 120.0;
            let s = app.settings.as_mut()?;
            let max = (s.content_h - (H - TITLE_H - 16.0)).max(0.0);
            let t = (s.scroll.target - delta * 60.0).clamp(0.0, max);
            s.scroll.set(t);
            invalidate(s);
            Some(LRESULT(0))
        }
        WM_KEYDOWN => {
            if sounds::key(app, wparam.0 as u16) { return Some(LRESULT(0)); }
            let vk = VIRTUAL_KEY(wparam.0 as u16);
            let s = app.settings.as_mut()?;
            match vk {
                VK_ESCAPE if !s.query.is_empty() => {
                    s.query.clear();
                    invalidate(s);
                }
                VK_ESCAPE => close(app),
                VK_UP | VK_DOWN => {
                    s.sound.leave();
                    let n = NAV.len() as i32;
                    let d = if vk == VK_UP { -1 } else { 1 };
                    s.page = NAV[(nav_pos(s.page) as i32 + d).rem_euclid(n) as usize];
                    s.scroll.snap(0.0);
                    invalidate(s);
                }
                _ => {}
            }
            Some(LRESULT(0))
        }
        WM_CHAR => {
            if sounds::character(app, wparam.0 as u32) { return Some(LRESULT(0)); }
            // Typing anywhere in the window goes to the search box.
            let s = app.settings.as_mut()?;
            match wparam.0 as u32 {
                0x08 => {
                    s.query.pop();
                }
                c if c >= 0x20 && c != 0x7f => {
                    if let Some(ch) = char::from_u32(c).filter(|_| s.query.chars().count() < MAX_QUERY_CHARS) {
                        s.query.push(ch);
                    }
                }
                _ => return Some(LRESULT(0)),
            }
            s.scroll.snap(0.0);
            invalidate(s);
            Some(LRESULT(0))
        }
        WM_TIMER if wparam.0 == T_ANIM => {
            if unsafe { IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() } {
                if let Some(s) = app.settings.as_mut() {
                    s.anim_running = false;
                }
                unsafe {
                    let _ = KillTimer(Some(hwnd), T_ANIM);
                }
                return Some(LRESULT(0));
            }
            paint(app);
            Some(LRESULT(0))
        }
        WM_CLOSE => {
            close(app);
            Some(LRESULT(0))
        }
        WM_DESTROY => {
            unsafe {
                let _ = KillTimer(Some(hwnd), T_ANIM);
            }
            app.settings = None;
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// Moves the dragged slider to the pointer. The notch follows at once; nothing is saved until
/// the drag ends. False when no slider is being dragged.
fn drag_slider(app: &mut App, x: f32) -> bool {
    let Some(s) = app.settings.as_ref() else { return false };
    let Some(k) = s.drag.as_ref().map(|d| d.0) else { return false };
    if let Some((r, _)) = s.hits.iter().find(|(_, a)| *a == Act::Slider(k)) {
        let value = glass::knob_at(k, *r, x);
        app.cfg.liquid.set_knob(k, value);
        crate::notch::request_frame(app);
    }
    if let Some(s) = &app.settings {
        invalidate(s);
    }
    true
}

fn end_drag(app: &mut App) {
    let Some((_, before)) = app.settings.as_mut().and_then(|s| s.drag.take()) else { return };
    // Saved through the usual path, which compares against the settings from before the drag.
    let after = std::mem::replace(&mut app.cfg, before);
    app.set_config(after);
    if let Some(s) = app.settings.as_mut() {
        s.pressed = None;
        invalidate(s);
    }
}

fn invalidate(s: &SettingsWindow) {
    unsafe {
        let _ = InvalidateRect(Some(s.hwnd), None, false);
    }
}

fn act(app: &mut App, a: Act) {
    let mut c = app.cfg.clone();
    // Any other press cancels a reset that was waiting to be confirmed.
    if a != Act::ResetAll {
        if let Some(s) = app.settings.as_mut().filter(|s| s.confirm_reset) {
            s.confirm_reset = false;
            invalidate(s);
        }
    }
    match a {
        Act::Sound(action) => { sounds::act(app, action); return; }
        Act::Section(i) => {
            if let Some(s) = app.settings.as_mut() {
                if let Some(&(_, offset)) = s.outline.get(i) {
                    let max = (s.content_h - (H - TITLE_H - 16.0)).max(0.0);
                    s.scroll.set((offset - 12.0).clamp(0.0, max));
                    invalidate(s);
                }
            }
            return;
        }
        Act::Page(_) | Act::Link(_) | Act::Found(_) => {
            let p = match a {
                Act::Page(p) | Act::Link(p) => p,
                Act::Found(i) => search::INDEX.get(i).map_or(0, |e| e.page),
                _ => unreachable!(),
            };
            if p != SOUNDS_PAGE {
                if let Some(s) = app.settings.as_mut() { s.sound.leave(); }
            }
            let snapshot = (p == DIAG_PAGE).then(|| diag::snapshot(app));
            if let Some(s) = app.settings.as_mut() {
                s.page = p;
                s.query.clear();
                if let Some(d) = snapshot {
                    s.diag = d;
                }
                s.scroll.snap(0.0);
                invalidate(s);
            }
            return;
        }
        Act::SearchClear => {
            if let Some(s) = app.settings.as_mut() {
                s.query.clear();
                s.scroll.snap(0.0);
                invalidate(s);
            }
            return;
        }
        Act::DebugUpdates => { crate::notch::debug::open_updates(app); return; }
        Act::DebugHud => { crate::notch::debug::volume_hud(app); return; }
        Act::DebugNotice => { crate::notch::debug::notification(app); return; }
        Act::DiagRefresh => {
            let snapshot = diag::snapshot(app);
            if let Some(s) = app.settings.as_mut() {
                s.diag = snapshot;
                invalidate(s);
            }
            return;
        }
        Act::DiagCopy => {
            let text = app.settings.as_ref().map(|s| diag::to_text(&s.diag)).unwrap_or_default();
            if sys::copy_text(app.notch.hwnd, &text) {
                crate::notch::notice(app, "Debug info copied");
            }
            return;
        }
        Act::OpenLog => {
            sys::open(&diag::log_path());
            return;
        }
        Act::Close => return close(app),
        Act::Minimize => {
            if let Some(s) = &app.settings {
                unsafe {
                    let _ = ShowWindow(s.hwnd, SW_MINIMIZE);
                }
            }
            return;
        }
        Act::Toggle(f) => {
            let v = f(&mut c);
            *v = !*v;
        }
        // Lyric look rows are also recorded for the Custom lyrics mode; other rows leave it as it was.
        Act::Seg(f, i) => crate::lyric_style::settings_edit(&mut c, |c| *f(c) = i),
        Act::Step(f, d, lo, hi) => {
            let v = f(&mut c);
            *v = (*v as i64 + d as i64).clamp(lo as i64, hi as i64) as u32;
        }
        Act::Display(i) => {
            c.display = i.and_then(|i| app.settings.as_ref().and_then(|s| s.monitors.get(i)).map(|m| m.device.clone()));
            c.display_follow = false;
            c.display_follow_mouse = false;
        }
        Act::DisplayFollow => {
            c.display_follow = true;
            c.display_follow_mouse = false;
        }
        Act::DisplayFollowMouse => {
            c.display_follow_mouse = true;
            c.display_follow = false;
        }
        Act::PageToggle(i) => {
            let key = crate::notch::Page::ALL[i % crate::notch::Page::ALL.len()].key().to_string();
            if c.page_shown(&key) {
                c.hidden_pages.push(key);
                // At least one page stays in the notch.
                if crate::notch::Notch::pages(&c).is_empty() {
                    return;
                }
            } else {
                c.hidden_pages.retain(|k| *k != key);
            }
        }
        Act::PasteCalendar => match crate::notch::clipboard_text().as_deref().and_then(crate::feed::normalize) {
            Some(url) => {
                c.calendar_url = url.clone();
                app.calendar_error.clear();
                app.calendar_synced = None;
                app.calendar_alerted.clear();
                crate::feed::set_url(url);
            }
            None => {
                app.calendar_error = "Copy an iCal link or a Google embed link for one public calendar, then press Paste".into();
                if let Some(s) = &app.settings {
                    invalidate(s);
                }
                return;
            }
        },
        Act::RefreshCalendar => {
            crate::feed::refresh_now();
            return;
        }
        Act::RemoveCalendar => {
            c.calendar_url.clear();
            app.calendar.clear();
            app.calendar_error.clear();
            app.calendar_synced = None;
            crate::feed::set_url(String::new());
        }
        Act::ClearClips => {
            app.clips.clear();
            app.notch.bitmaps.clear();
            crate::notch::notice(app, "Clipboard history cleared");
            refresh(app);
            return;
        }
        Act::LyricsSource => {
            if let Some(info) = app.media.as_ref().map(|m| &m.info) {
                let current = crate::lyric_filter::policy(&c, info);
                let next = if crate::lyric_filter::is_browser(&info.app_id) {
                    if current == crate::lyric_filter::Policy::Never { crate::lyric_filter::Policy::Manual } else { crate::lyric_filter::Policy::Never }
                } else { current.next() };
                c.lyrics_sources.insert(info.app_id.clone(), next);
            }
        }
        Act::ClearLyricsCache => {
            let n = crate::lyrics_cache::clear();
            crate::notch::notice(app, &format!("Cleared {n} saved lyric{}", if n == 1 { "" } else { "s" }));
            return;
        }
        Act::OpenLyricsFolder => {
            let dir = crate::lyrics_local::dir();
            let _ = std::fs::create_dir_all(&dir);
            sys::open(&dir);
            return;
        }
        Act::ClearRecent => {
            app.recent.clear();
            config::save_json("recent.json", &app.recent);
            app.history.clear();
            app.save_history();
            crate::lyrics_prefetch::cancel();
            crate::notch::notice(app, "Recently played cleared");
            if let Some(s) = &app.settings {
                invalidate(s);
            }
            return;
        }
        // A press on a slider is handled by dragging.
        Act::Slider(_) => return,
        Act::KnobReset(k) => c.liquid.reset_knob(k),
        Act::Choice(which, i) => which.apply(&mut c.liquid, i),
        Act::Swatch(paint, i) => paint.pick(&mut c.liquid, i),
        Act::PickColor(paint) => {
            app::defer(app::Deferred::PickColor(paint));
            return;
        }
        Act::GlassReset => c.liquid.reset_optics(),
        Act::Accent(i) => {
            c.accent = i;
            c.accent_follow_system = false;
        }
        Act::OpenData => {
            let dir = config::data_dir();
            let _ = std::fs::create_dir_all(&dir);
            sys::open(&dir);
            return;
        }
        Act::ClearShelf => {
            app.shelf.items.clear();
            app.notch.bitmaps.clear();
            app.save_shelf();
            crate::dropped::sweep(&app.shelf);
            crate::notch::notice(app, "Shelf cleared");
            refresh(app);
            return;
        }
        Act::ResetAll => {
            let armed = app.settings.as_ref().is_some_and(|s| s.confirm_reset);
            if let Some(s) = app.settings.as_mut() {
                s.confirm_reset = !armed;
                invalidate(s);
            }
            if !armed {
                return;
            }
            // A fresh install's settings; only the release notes already seen stay, so they do not reopen.
            c = config::Config { notes_seen: c.notes_seen.clone(), ..config::Config::default() };
            // Imported audio is user data, like shelf files, rather than a setting to discard.
            c.sound_library.custom = app.cfg.sound_library.custom.clone();
            if !c.calendar_url.is_empty() || !app.cfg.calendar_url.is_empty() {
                app.calendar.clear();
                app.calendar_error.clear();
                app.calendar_synced = None;
                crate::feed::set_url(String::new());
            }
            crate::media::forget_preferred();
            crate::notch::notice(app, "Settings reset");
        }
        Act::ResetWater => {
            let now = crate::store::now();
            while app.water.undo_today(now) {}
            app.save_water();
            crate::notch::schedule(app);
            crate::notch::request_frame(app);
            return;
        }
        Act::Website => {
            sys::open_url("https://lrclib.net");
            return;
        }
        Act::Coffee => {
            sys::open_url(COFFEE_URL);
            return;
        }
        Act::Support => {
            sys::open_url(&format!("mailto:{SUPPORT_EMAIL}?subject=SuiNotch%20{}", env!("CARGO_PKG_VERSION")));
            return;
        }
        Act::CheckUpdate => {
            update::check_now();
            return;
        }
        Act::InstallUpdate => {
            match app.update.clone() {
                Status::Available(release) | Status::InstallFailed { release, .. } => update::install(release),
                Status::Ready(download) => update::install_ready(download),
                _ => {},
            }
            return;
        }
    }
    let accent_changed = c.accent_rgb() != app.cfg.accent_rgb();
    app.set_config(c);
    if accent_changed {
        crate::tray::refresh_icon(app);
    }
    if let Some(s) = &app.settings {
        invalidate(s);
    }
}

// ------------------------------------------------------------------ painting

fn paint(app: &mut App) {
    let Some(mut s) = app.settings.take() else { return };
    if let Err(e) = paint_window(app, &mut s) {
        crate::log(&format!("settings paint failed: {e}"));
        s.rt = None;
    }
    app.settings = Some(s);
}

fn paint_window(app: &mut App, s: &mut SettingsWindow) -> Result<()> {
    let now = Instant::now();
    let dt = (now - s.last).as_secs_f32().min(0.05);
    s.last = now;
    if s.rt.is_none() {
        let mut rc = RECT::default();
        unsafe { GetClientRect(s.hwnd, &mut rc)? };
        s.rt = Some(gfx::hwnd_render_target(&app.gfx, s.hwnd, rc.right as u32, rc.bottom as u32, 96.0 * s.scale)?);
    }
    let rt = s.rt.clone().expect("render target");
    let gfx = app.gfx.clone();
    if s.corners != app.cfg.roundness {
        s.corners = app.cfg.roundness;
        set_corners(s.hwnd, s.corners);
    }
    let round = app.cfg.roundness();
    s.side_sel.set(nav_pos(s.page) as f32);
    let mut moving = s.scroll.step(dt) | s.side_sel.step(dt);
    unsafe { rt.BeginDraw() };
    {
        let target: ID2D1RenderTarget = rt.cast()?;
        let mut cv = Canvas::new(&gfx, target)?;
        s.hits.clear();
        s.outline.clear();
        cv.clear(BG);
        let accent = C::hex(app.cfg.accent_rgb());
        let mut ui = Ui { cv: &mut cv, s, y: 0.0, x: SIDEBAR + CONTENT_PAD, w: W - SIDEBAR - CONTENT_PAD * 2.0, row_index: 0, moving: false, dt, round, page_start: 0.0 };
        ui.page(app);
        moving |= ui.moving;
        draw_scrollbar(&cv, s);
        draw_sidebar(&cv, s, round, accent);
        draw_title_buttons(&cv, s);
    }
    let end = unsafe { rt.EndDraw(None, None) };
    if end.is_err() {
        s.rt = None;
    }
    if moving != s.anim_running {
        s.anim_running = moving;
        unsafe {
            if moving {
                SetTimer(Some(s.hwnd), T_ANIM, 16, None);
            } else {
                let _ = KillTimer(Some(s.hwnd), T_ANIM);
            }
        }
    }
    Ok(())
}

fn hovered(s: &SettingsWindow, a: Act) -> bool {
    s.hover == Some(a)
}

/// Window corners follow the Appearance roundness: Soft gets Windows' small corners.
fn set_corners(hwnd: HWND, roundness: usize) {
    let corner = if roundness == 0 { DWMWCP_ROUNDSMALL } else { DWMWCP_ROUND };
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as *const _, 4);
    }
}

fn draw_scrollbar(cv: &Canvas, s: &SettingsWindow) {
    let view_h = H - TITLE_H - 16.0;
    if s.content_h <= view_h {
        return;
    }
    let track = R::new(W - 10.0, TITLE_H + 4.0, 4.0, H - TITLE_H - 12.0);
    let thumb_h = (view_h / s.content_h * track.h).clamp(28.0, track.h);
    let max_scroll = (s.content_h - view_h).max(1.0);
    let t = (s.scroll.value / max_scroll).clamp(0.0, 1.0);
    let thumb_y = track.y + t * (track.h - thumb_h);
    cv.fill_rrect(R::new(track.x, thumb_y, track.w, thumb_h), 2.0, C::WHITE.a(0.18));
}

fn draw_sidebar(cv: &Canvas, s: &mut SettingsWindow, round: f32, accent: C) {
    cv.fill_rect(R::new(0.0, 0.0, SIDEBAR, H), SIDE);
    cv.line(SIDEBAR, 0.0, SIDEBAR, H, LINE, 1.0);
    // Brand
    crate::tray::draw_mark_at(cv, 22.0, 14.0, 28.0);
    cv.display("SuiNotch", R::new(56.0, 12.0, 140.0, 30.0), 15.0, 700, C::WHITE, Align::Left);
    draw_search_box(cv, s, round);
    let item_h = 32.0;
    let top = 92.0;
    let last = NAV.len() - 1;
    let about_y = H - 18.0 - item_h;
    let y_of = |i: usize| if i == last { about_y } else { top + i as f32 * item_h };
    // Sliding selection highlight between two neighbours of the spring position.
    let p = s.side_sel.value.clamp(0.0, last as f32);
    let (a, b) = (p.floor() as usize, (p.ceil() as usize).min(last));
    let t = p - p.floor();
    let sel_y = y_of(a) + (y_of(b) - y_of(a)) * t;
    cv.fill_rrect(R::new(12.0, sel_y, SIDEBAR - 24.0, item_h - 1.0), 9.0 * round, C::WHITE.a(0.09));
    for (i, &page) in NAV.iter().enumerate() {
        let cat = &CATEGORIES[page];
        let r = R::new(12.0, y_of(i), SIDEBAR - 24.0, item_h - 1.0);
        s.hits.push((r, Act::Page(page)));
        let current = nav_pos(s.page) == i;
        if hovered(s, Act::Page(page)) && !current {
            cv.fill_rrect(r, 9.0 * round, C::WHITE.a(0.04));
        }
        let tile = R::new(r.x + 8.0, r.cy() - 11.0, 22.0, 22.0);
        cv.fill_rrect(tile, 6.0 * round, C::hex(cat.tile));
        if cat.glyph == '\u{0}' {
            crate::pages::water_icon(cv, tile.cx(), tile.cy(), 12.0, C::WHITE);
        } else {
            cv.glyph(cat.glyph, tile.cx(), tile.cy(), 11.5, C::WHITE);
        }
        cv.text(cat.name, R::new(tile.right() + 12.0, r.y, r.w - 50.0, r.h), 13.0, if current { 600 } else { 500 }, C::WHITE, Align::Left);
    }

    // "On this page" outline below the main tabs, above About.
    if s.query.is_empty() && !s.outline.is_empty() {
        let div_y = top + (last as f32) * item_h + 10.0;
        cv.line(18.0, div_y, SIDEBAR - 18.0, div_y, LINE, 1.0);
        cv.text("ON THIS PAGE", R::new(20.0, div_y + 10.0, SIDEBAR - 40.0, 16.0), 10.5, 650, C::WHITE.a(0.42), Align::Left);

        let max_scroll = (s.content_h - (H - TITLE_H - 16.0)).max(0.0);
        let scroll = s.scroll.value;
        let active = if max_scroll > 0.0 && scroll >= max_scroll - 4.0 {
            s.outline.len() - 1
        } else {
            s.outline.iter().rposition(|(_, off)| *off <= scroll + 56.0).unwrap_or(0)
        };

        let mut oy = div_y + 32.0;
        let row_h = 24.0;
        let max_y = about_y - 12.0;
        for i in 0..s.outline.len() {
            if oy + row_h > max_y {
                break;
            }
            let r = R::new(14.0, oy, SIDEBAR - 28.0, row_h);
            s.hits.push((r, Act::Section(i)));
            let is_active = i == active;
            if is_active {
                cv.fill_rrect(r, 7.0 * round, C::WHITE.a(0.06));
                cv.fill_rrect(R::new(r.x + 6.0, r.y + 5.0, 2.5, r.h - 10.0), 1.25, accent);
            } else if hovered(s, Act::Section(i)) {
                cv.fill_rrect(r, 7.0 * round, C::WHITE.a(0.04));
            }
            let title = &s.outline[i].0;
            cv.text(title, R::new(r.x + 16.0, r.y, r.w - 22.0, r.h), 12.0, if is_active { 600 } else { 500 }, if is_active { C::WHITE } else { DIM }, Align::Left);
            oy += row_h + 1.0;
        }
    }
    cv.line(18.0, about_y - 10.0, SIDEBAR - 18.0, about_y - 10.0, LINE, 1.0);
}

/// The search field under the brand: type anywhere in the window to fill it.
fn draw_search_box(cv: &Canvas, s: &mut SettingsWindow, round: f32) {
    let r = R::new(12.0, 50.0, SIDEBAR - 24.0, 30.0);
    cv.fill_rrect(r, 9.0 * round, C::WHITE.a(0.07));
    cv.glyph('\u{E721}', r.x + 16.0, r.cy(), 11.0, DIM);
    if s.query.is_empty() {
        cv.text("Search settings", R::new(r.x + 30.0, r.y, r.w - 40.0, r.h), 12.5, 500, C::WHITE.a(0.4), Align::Left);
        return;
    }
    cv.text(&s.query, R::new(r.x + 30.0, r.y, r.w - 60.0, r.h), 12.5, 500, C::WHITE, Align::Left);
    let clear = R::centered(r.right() - 16.0, r.cy(), 24.0, 24.0);
    s.hits.push((clear, Act::SearchClear));
    cv.glyph(icon::CLOSE, clear.cx(), clear.cy(), 8.0, if hovered(s, Act::SearchClear) { C::WHITE } else { DIM });
}

fn draw_title_buttons(cv: &Canvas, s: &mut SettingsWindow) {
    let close = R::new(W - 46.0, 0.0, 46.0, 34.0);
    let min = R::new(W - 92.0, 0.0, 46.0, 34.0);
    s.hits.push((close, Act::Close));
    s.hits.push((min, Act::Minimize));
    if hovered(s, Act::Close) {
        cv.fill_rect(close, C::hex(0xC42B1C));
    }
    if hovered(s, Act::Minimize) {
        cv.fill_rect(min, C::WHITE.a(0.07));
    }
    cv.glyph(icon::CLOSE, close.cx(), close.cy(), 10.0, C::WHITE);
    cv.glyph('\u{E921}', min.cx(), min.cy(), 10.0, C::WHITE);
}
