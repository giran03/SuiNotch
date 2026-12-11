//! Quick choices for music controls. Run the modal menu outside the app borrow so
//! Windows can keep dispatching frames and media events while the menu is open.
use super::*;
use crate::lyric_style::LyricsMode;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODT_MENU, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED, ODS_HOTLIGHT, ODS_CHECKED};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};

#[derive(Clone)]
struct GroupBtn {
    label: &'static str,
    ax: f32,
    ay: f32,
    checked: bool,
}

#[derive(Clone)]
struct Row {
    label: String,
    mode: Option<LyricsMode>,
    anchor: Option<(f32, f32)>,
    buttons: Vec<GroupBtn>,
    icon: Option<char>,
    separator: bool,
    danger: bool,
}

impl Row {
    fn plain(label: impl Into<String>, mode: Option<LyricsMode>, icon: Option<char>) -> Self {
        Row { label: label.into(), mode, anchor: None, buttons: Vec::new(), icon, separator: false, danger: false }
    }
    fn group(buttons: Vec<GroupBtn>) -> Self {
        Row { label: String::new(), mode: None, anchor: None, buttons, icon: None, separator: false, danger: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FrameShape {
    hwnd: isize,
    size: (i32, i32),
    radius: i32,
    inset: i32,
}

thread_local! {
    static PRESENTATION: std::cell::RefCell<Option<(HMENU, Vec<Row>)>> = const { std::cell::RefCell::new(None) };
    static FRAME: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((12, 1)) };
    static FRAME_SHAPED: std::cell::Cell<Option<FrameShape>> = const { std::cell::Cell::new(None) };
    static GROUP_HOVER: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
}

fn frame_region(width: i32, height: i32, radius: i32, inset: i32) -> HRGN {
    let diameter = (radius * 2).min(width - 2 * inset).min(height - 2 * inset);
    unsafe { CreateRoundRectRgn(inset, inset, width - inset, height - inset, diameter, diameter) }
}

/// Clip the native nonclient frame away, using the same roundness multiplier as the notch.
fn shape_popup(hwnd: HWND, radius: i32, inset: i32) {
    unsafe {
        let mut class = [0u16; 32];
        let length = GetClassNameW(hwnd, &mut class).max(0) as usize;
        if String::from_utf16_lossy(&class[..length]) != "#32768" { return; }
        let mut bounds = RECT::default();
        if GetWindowRect(hwnd, &mut bounds).is_err() { return; }
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        if width <= 2 * inset || height <= 2 * inset { return; }
        let signature = FrameShape { hwnd: hwnd.0 as isize, size: (width, height), radius, inset };
        // Windows can replace a menu's region when it repositions or shows it, so ask the window
        // instead of trusting a cached flag.
        let mut current = RECT::default();
        let have_region = GetWindowRgnBox(hwnd, &mut current).0 != 0;
        if have_region && current.left == inset && current.top == inset && current.right == width - inset && current.bottom == height - inset { return; }
        // DWM borders/corners are independent of the menu's own one-pixel frame.
        let none = DWMWA_COLOR_NONE;
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
        let region = frame_region(width, height, radius, inset);
        if !region.is_invalid() {
            // No forced repaint: this runs from inside row drawing, and repainting there would
            // restart the drawing and wipe the hover highlight.
            if SetWindowRgn(hwnd, Some(region), false) == 0 {
                crate::log("menu frame: SetWindowRgn failed");
                let _ = DeleteObject(region.into());
            } else {
                FRAME_SHAPED.with(|f| f.set(Some(signature)));
            }
        }
        // On success Windows owns the region and releases it with the popup window.
    }
}

unsafe extern "system" fn shape_enum(hwnd: HWND, _: LPARAM) -> windows::core::BOOL {
    let (radius, inset) = FRAME.with(|f| f.get());
    shape_popup(hwnd, radius, inset);
    windows::core::BOOL(1)
}

/// Finds this thread's open menu windows directly, whatever DC or event reached us.
fn shape_open_popups() {
    unsafe { let _ = EnumThreadWindows(GetCurrentThreadId(), Some(shape_enum), LPARAM(0)); }
}

pub(super) fn idle_popup(hwnd: HWND) {
    if PRESENTATION.with(|p| p.borrow().is_some()) {
        let (radius, inset) = FRAME.with(|f| f.get());
        shape_popup(hwnd, radius, inset);
    }
}

unsafe extern "system" fn popup_started(_: HWINEVENTHOOK, event: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    if event != EVENT_SYSTEM_MENUPOPUPSTART || hwnd.is_invalid() { return; }
    idle_popup(hwnd);
}

struct PopupHook(HWINEVENTHOOK);
impl Drop for PopupHook {
    fn drop(&mut self) {
        if !self.0.is_invalid() { unsafe { let _ = UnhookWinEvent(self.0); } }
    }
}

fn background(app: &App) -> C {
    // The Settings window's surface, fully opaque: menus never show what is behind them.
    let _ = app;
    crate::settings::menu_surface()
}

/// Keep native menu navigation and dismissal, while drawing with the notch's own renderer.
fn theme(menu: HMENU, rows: Vec<Row>, app: &App) -> HBRUSH {
    let radius = crate::settings::menu_corner_dip(app.cfg.roundness);
    FRAME.with(|f| f.set(((radius * app.notch.scale).round() as i32, app.notch.scale.ceil().max(1.0) as i32)));
    FRAME_SHAPED.with(|f| f.set(None));
    let color = background(app);
    let rgb = COLORREF((color.0 * 255.0) as u32 | ((color.1 * 255.0) as u32) << 8 | ((color.2 * 255.0) as u32) << 16);
    unsafe {
        let brush = CreateSolidBrush(rgb);
        let info = MENUINFO { cbSize: std::mem::size_of::<MENUINFO>() as u32, fMask: MIM_BACKGROUND | MIM_STYLE, hbrBack: brush, dwStyle: MNS_NOCHECK, ..Default::default() };
        let _ = SetMenuInfo(menu, &info);
        for (index, row) in rows.iter().enumerate() {
            let kind = if row.separator { MFT_OWNERDRAW | MFT_SEPARATOR } else { MFT_OWNERDRAW };
            let info = MENUITEMINFOW { cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_DATA, fType: kind, dwItemData: index + 1, ..Default::default() };
            let _ = SetMenuItemInfoW(menu, index as u32, true, &info);
        }
        PRESENTATION.with(|p| *p.borrow_mut() = Some((menu, rows)));
        brush
    }
}

pub(super) fn measure(app: &App, lparam: LPARAM) -> bool {
    if lparam.0 == 0 { return false; }
    let item = unsafe { &mut *(lparam.0 as *mut MEASUREITEMSTRUCT) };
    if item.CtlType != ODT_MENU { return false; }
    PRESENTATION.with(|p| {
        let p = p.borrow();
        let Some((_, rows)) = p.as_ref() else { return false };
        if item.itemData == 0 || item.itemData > rows.len() { return false; }
        let width = rows
            .iter()
            .map(|row| {
                if row.buttons.is_empty() {
                    app.gfx.text_width(&row.label, 12.0, 500) + 80.0
                } else {
                    268.0
                }
            })
            .fold(180.0_f32, f32::max)
            .min(440.0);
        item.itemWidth = (width * app.notch.scale).ceil() as u32;
        let row = &rows[item.itemData - 1];
        let height = if row.separator { SEPARATOR_HEIGHT } else if !row.buttons.is_empty() { 36.0 } else { ROW_HEIGHT };
        item.itemHeight = (height * app.notch.scale).ceil() as u32;
        true
    })
}

thread_local! {
    static SEEN_STATES: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Diagnostics: record each distinct item state Windows reports, once per process.
fn log_new_state(state: u32) {
    #[cfg(debug_assertions)]
    {
        let fresh = SEEN_STATES.with(|s| {
            let mut s = s.borrow_mut();
            if s.contains(&state) { false } else { s.push(state); true }
        });
        if fresh { crate::log(&format!("menu item state 0x{state:x}")); }
    }
    #[cfg(not(debug_assertions))]
    let _ = state;
}

fn draw_anchor_glyph(cv: &Canvas, cx: f32, cy: f32, color: C, ax: f32, ay: f32) {
    let frame = R::centered(cx, cy, 13.0, 9.5);
    cv.stroke_rrect(frame, 2.0, color.a(0.6), 1.1);
    let inner = frame.inset(2.4, 2.2);
    let pill = R::centered(inner.x + inner.w * ax, inner.y + inner.h * ay, 4.0, 2.2);
    cv.fill_rrect(pill, 1.1, color);
}

fn paint_row(cv: &Canvas, app: &App, row: &Row, area: R, selected: bool, checked: bool, disabled: bool, item_id: usize, hover_x: Option<f32>) {
    let accent = views::accent(app);
    cv.clear(background(app));
    if row.separator {
        cv.fill_rrect(R::new(14.0, area.cy() - 0.5, area.w - 28.0, 1.0), 0.5, views::FAINT);
        return;
    }
    if !row.buttons.is_empty() {
        let count = row.buttons.len() as f32;
        let outer = area.inset(7.0, 3.0);
        let gap = 5.0;
        let bw = (outer.w - gap * (count - 1.0)) / count;
        let radius = (6.0 * app.cfg.roundness()).min(10.0);
        for (idx, btn) in row.buttons.iter().enumerate() {
            let r = R::new(outer.x + idx as f32 * (bw + gap), outer.y, bw, outer.h);
            let hot = selected && hover_x.is_some_and(|hx| hx >= r.x - gap * 0.5 && hx <= r.right() + gap * 0.5);
            if hot {
                GROUP_HOVER.with(|g| g.set(Some((item_id, idx))));
            }
            let bg = if btn.checked {
                accent.a(if hot { 0.28 } else { 0.20 })
            } else if hot {
                C::WHITE.a(0.11)
            } else {
                C::WHITE.a(0.05)
            };
            cv.fill_rrect(r, radius, bg);
            if btn.checked {
                cv.stroke_rrect(r.inset(0.5, 0.5), radius, accent.a(0.65), 1.0);
            }
            let fg = if btn.checked || hot { C::WHITE } else { C::WHITE.a(0.84) };
            let icon_col = if btn.checked || hot { accent } else { fg };
            draw_anchor_glyph(cv, r.x + 15.0, r.cy(), icon_col, btn.ax, btn.ay);
            cv.text(btn.label, R::new(r.x + 25.0, r.y, r.w - 28.0, r.h), 11.5, if btn.checked { 600 } else { 500 }, fg, gfx::Align::Left);
        }
        return;
    }
    let danger = C::hex(0xFF6B6B);
    let hot = selected && !disabled;
    if hot {
        // Hover: soft rounded pill in the accent (red for Exit) with a thin accent bar on the left.
        let tint = if row.danger { danger } else { accent };
        let pill = area.inset(5.0, 2.0);
        let radius = (6.0 * app.cfg.roundness()).min(12.0);
        cv.fill_rrect(pill, radius, C::WHITE.a(0.05));
        cv.fill_rrect(pill, radius, tint.a(0.20));
        cv.fill_rrect(R::new(pill.x + 1.5, pill.y + 8.0, 3.0, pill.h - 16.0), 1.5, tint);
    }
    let ink = if disabled { views::DIM } else if row.danger { danger } else if hot { C::WHITE } else { C::WHITE.a(0.88) };
    let icon_color = if (checked || hot) && !disabled && !row.danger { accent } else { ink };
    if let Some(mode) = row.mode {
        views::lyrics_mode_glyph(cv, 22.0, area.cy(), 13.0, icon_color, mode);
    } else if let Some((ax, ay)) = row.anchor {
        draw_anchor_glyph(cv, 22.0, area.cy(), icon_color, ax, ay);
    } else if let Some(icon) = row.icon {
        cv.glyph(icon, 22.0, area.cy(), 13.0, icon_color);
    } else {
        cv.glyph(gfx::icon::MUSIC, 22.0, area.cy(), 13.0, icon_color);
    }
    cv.text(&row.label, R::new(43.0, area.y, area.w - 78.0, area.h), 12.0, 500, ink, gfx::Align::Left);
    if checked {
        cv.glyph(gfx::icon::CHECK, area.right() - 18.0, area.cy(), 11.0, accent);
    }
}

pub(super) fn draw(app: &App, lparam: LPARAM) -> bool {
    if lparam.0 == 0 { return false; }
    let item = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
    if item.CtlType != ODT_MENU { return false; }
    PRESENTATION.with(|p| {
        let p = p.borrow();
        let Some((menu, rows)) = p.as_ref() else { return false };
        if item.hwndItem.0 != menu.0 { return false; }
        let Some(row) = item.itemData.checked_sub(1).and_then(|i| rows.get(i)) else { return false };
        // Shape the frame from here too: the popup-start hook can miss, leaving a native border.
        shape_open_popups();
        let hover_x = if !row.buttons.is_empty() {
            let mut cur = POINT::default();
            let mut win_r = RECT::default();
            unsafe {
                let _ = GetCursorPos(&mut cur);
                let hwnd = WindowFromPoint(cur);
                if !hwnd.is_invalid() && GetWindowRect(hwnd, &mut win_r).is_ok() {
                    Some((cur.x - win_r.left - item.rcItem.left) as f32 / app.notch.scale)
                } else {
                    None
                }
            }
        } else {
            None
        };
        let rendered = (|| -> Result<()> {
            let rt = gfx::dc_render_target(&app.gfx)?;
            unsafe {
                rt.BindDC(item.hDC, &item.rcItem)?;
                rt.SetDpi(96.0 * app.notch.scale, 96.0 * app.notch.scale);
                rt.BeginDraw();
            }
            let cv = Canvas::new(&app.gfx, rt.cast()?)?;
            let area = R::new(0.0, 0.0, (item.rcItem.right - item.rcItem.left) as f32 / app.notch.scale, (item.rcItem.bottom - item.rcItem.top) as f32 / app.notch.scale);
            log_new_state(item.itemState.0);
            paint_row(&cv, app, row, area, item.itemState.0 & (ODS_SELECTED.0 | ODS_HOTLIGHT.0) != 0,item.itemState.0 & ODS_CHECKED.0 != 0, item.itemState.0 & (ODS_DISABLED.0 | ODS_GRAYED.0) != 0, item.itemID as usize, hover_x);
            unsafe { rt.EndDraw(None, None) }
        })();
        if let Err(error) = rendered { crate::log(&format!("music menu drawing failed: {error}")); }
        true
    })
}

const ROW_HEIGHT: f32 = 34.0;
const SEPARATOR_HEIGHT: f32 = 9.0;

const MODES: [(LyricsMode, &str); 5] = [
    (LyricsMode::Custom, "Custom"),
    (LyricsMode::Outside, "Outside"),
    (LyricsMode::Inside, "Inside"),
    (LyricsMode::Both, "Both"),
    (LyricsMode::Off, "Off"),
];

pub(super) fn open(app: &mut App, lparam: LPARAM) {
    if app.notch.menu_open { return; }
    let mut screen = POINT { x: (lparam.0 & 0xffff) as i16 as i32, y: ((lparam.0 >> 16) & 0xffff) as i16 as i32 };
    if screen.x == -1 && screen.y == -1 {
        unsafe { let _ = GetCursorPos(&mut screen); }
    }
    let mut client = screen;
    unsafe { let _ = ScreenToClient(app.notch.hwnd, &mut client); }
    let hit = app.notch.hit_at(client.x as f32 / app.notch.scale, client.y as f32 / app.notch.scale - effective_top_pad(app));
    if let Some(hit @ (Hit::LyricsToggle | Hit::Source | Hit::Volume | Hit::VolumeBar | Hit::Body)) = hit {
        let menu_hit = if hit == Hit::VolumeBar { Hit::Volume } else { hit };
        app.notch.menu_open = true;
        app.notch.pressed = None;
        app::defer(Deferred::MusicMenu(menu_hit, screen));
    }
}

fn append(menu: HMENU, id: usize, label: &str, selected: bool) {
    // Ampersands in player names are text, not Windows menu mnemonics.
    let label = HSTRING::from(label.replace('&', "&&"));
    let flags = MF_STRING | if selected { MF_CHECKED } else { MF_UNCHECKED };
    unsafe { let _ = AppendMenuW(menu, flags, id, PCWSTR(label.as_ptr())); }
}

pub(super) fn lyrics_menu(current: LyricsMode) -> Result<HMENU> {
    let menu = unsafe { CreatePopupMenu()? };
    for (index, (mode, label)) in MODES.iter().enumerate() {
        append(menu, index + 1, label, *mode == current);
    }
    Ok(menu)
}

/// Themes `menu`, runs it modally and returns the chosen command id (0 when dismissed).
fn track(menu: HMENU, rows: Vec<Row>, hwnd: HWND, point: POINT, flags: TRACK_POPUP_MENU_FLAGS) -> usize {
    let brush = app::with(|app| theme(menu, rows, app)).unwrap_or_default();
    // Scope the hook to this thread/process and only this popup's modal lifetime.
    let hook = PopupHook(unsafe { SetWinEventHook(EVENT_SYSTEM_MENUPOPUPSTART, EVENT_SYSTEM_MENUPOPUPSTART, None, Some(popup_started), GetCurrentProcessId(), GetCurrentThreadId(), WINEVENT_OUTOFCONTEXT) });
    let chosen = unsafe {
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(menu, flags, point.x, point.y, Some(0), hwnd, None).0 as usize;
        let _ = DestroyMenu(menu);
        PRESENTATION.with(|p| *p.borrow_mut() = None);
        let _ = DeleteObject(brush.into());
        chosen
    };
    drop(hook);
    chosen
}

/// One entry of the tray menu; `id` 0 with `separator` draws a divider.
pub(crate) struct TrayItem {
    pub id: u16,
    pub label: &'static str,
    pub icon: char,
    pub checked: bool,
    pub danger: bool,
    pub separator: bool,
}

/// The tray icon's right-click menu, drawn with the notch's theme and opened at the cursor,
/// growing away from the taskbar edge.
pub(crate) fn show_tray(items: Vec<TrayItem>, point: POINT) {
    let Some(hwnd) = app::with(|app| app.notch.hwnd) else { return };
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else { return };
    let mut rows = Vec::with_capacity(items.len());
    for item in &items {
        if item.separator {
            unsafe { let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None); }
            rows.push(Row { separator: true, ..Row::plain("", None, None) });
        } else {
            append(menu, item.id as usize, item.label, item.checked);
            rows.push(Row { danger: item.danger, ..Row::plain(item.label, None, Some(item.icon)) });
        }
    }
    // Anchor to the taskbar edge: open upward when the cursor is in the lower half of its monitor.
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let upward = unsafe { GetMonitorInfoW(monitor, &mut info).as_bool() } && point.y > (info.rcMonitor.top + info.rcMonitor.bottom) / 2;
    let flags = TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY | if upward { TPM_BOTTOMALIGN } else { TPM_TOPALIGN };
    let chosen = track(menu, rows, hwnd, point, flags);
    if chosen > 0 {
        app::with(|app| crate::tray::on_command(app, chosen as u16));
    }
}

const BODY_TOGGLE_EXPAND: usize = 1;
const BODY_PIN: usize = 2;
const BODY_CLICK_OPEN: usize = 3;
const BODY_MINIMAL: usize = 4;
const BODY_LIVE_CAPTURE: usize = 5;
const BODY_FREE_MOVE: usize = 6;
const BODY_GROUP_TOP: usize = 7;
const BODY_GROUP_SIDES: usize = 8;
const BODY_GROUP_BOTTOM: usize = 9;
const BODY_CUSTOMIZE: usize = 20;
const BODY_SETTINGS: usize = 21;
const BODY_EXIT: usize = 22;

pub(crate) fn show(hit: Hit, point: POINT) {
    GROUP_HOVER.with(|g| g.set(None));
    let Some((hwnd, mode, expanded, pin_open, click_to_open, minimal, live_on, free_move, free_anchor)) = app::with(|app| {
        (
            app.notch.hwnd,
            app.cfg.lyrics_mode(),
            app.notch.expanded,
            app.cfg.pin_open,
            app.cfg.click_to_open,
            app.cfg.minimal,
            app.cfg.liquid.live != crate::glass::LiveMode::Off,
            app.cfg.free_move,
            app.cfg.free_anchor,
        )
    }) else {
        return;
    };
    let sources = if hit == Hit::Source { crate::media::source_choices() } else { Vec::new() };
    let vol_sources = if hit == Hit::Volume {
        app::with(|app| app.audio.as_ref().map(|a| a.source_choices())).flatten().unwrap_or_default()
    } else {
        Vec::new()
    };
    let menu = if hit == Hit::Body {
        unsafe { CreatePopupMenu() }.inspect(|&menu| {
            append(menu, BODY_TOGGLE_EXPAND, if expanded { "Collapse notch" } else { "Open notch" }, false);
            append(menu, BODY_PIN, "Pin notch open", pin_open);
            append(menu, BODY_CLICK_OPEN, "Click to open", click_to_open);
            append(menu, BODY_MINIMAL, "Minimal notch", minimal);
            append(menu, BODY_LIVE_CAPTURE, "Live glass", live_on);
            unsafe { let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None); }
            append(menu, BODY_FREE_MOVE, "Free move", free_move);
            append(menu, BODY_GROUP_TOP, "Top", false);
            append(menu, BODY_GROUP_SIDES, "Sides", false);
            append(menu, BODY_GROUP_BOTTOM, "Bottom", false);
            unsafe { let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None); }
            append(menu, BODY_CUSTOMIZE, "Customize page", false);
            append(menu, BODY_SETTINGS, "Open settings", false);
            append(menu, BODY_EXIT, "Exit", false);
        })
    } else if hit == Hit::LyricsToggle {
        lyrics_menu(mode)
    } else if hit == Hit::Source {
        unsafe { CreatePopupMenu() }.inspect(|&menu| {
            for (index, choice) in sources.iter().enumerate() {
                append(menu, index + 1, &choice.label, choice.selected);
            }
            if sources.is_empty() {
                unsafe { let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("No audio sources available")); }
            }
        })
    } else {
        unsafe { CreatePopupMenu() }.inspect(|&menu| {
            for (index, choice) in vol_sources.iter().enumerate() {
                append(menu, index + 1, &choice.label, choice.selected);
            }
            if vol_sources.is_empty() {
                unsafe { let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("No audio outputs or apps available")); }
            }
        })
    };
    if let Ok(menu) = menu {
        let rows = if hit == Hit::Body {
            let btn = |label, idx| {
                let (ax, ay, _) = crate::config::FREE_ANCHORS[idx];
                GroupBtn { label, ax, ay, checked: free_anchor == idx }
            };
            vec![
                Row::plain(if expanded { "Collapse notch" } else { "Open notch" }, None, Some(if expanded { gfx::icon::UP } else { '\u{E70D}' })),
                Row::plain("Pin notch open", None, Some(gfx::icon::PIN)),
                Row::plain("Click to open", None, Some('\u{E8B0}')),
                Row::plain("Minimal notch", None, Some(gfx::icon::DISPLAY)),
                Row::plain("Live glass", None, Some(gfx::icon::COLOR)),
                Row { separator: true, ..Row::plain("", None, None) },
                Row::plain("Free move", None, Some('\u{E7C2}')),
                Row::group(vec![btn("Top L", 0), btn("Top C", 1), btn("Top R", 2)]),
                Row::group(vec![btn("Left", 3), btn("Right", 4)]),
                Row::group(vec![btn("Bot L", 5), btn("Bot C", 6), btn("Bot R", 7)]),
                Row { separator: true, ..Row::plain("", None, None) },
                Row::plain("Customize page", None, Some('\u{E8A9}')),
                Row::plain("Open settings", None, Some(gfx::icon::SETTINGS)),
                Row { danger: true, ..Row::plain("Exit", None, Some(gfx::icon::CLOSE)) },
            ]
        } else if hit == Hit::LyricsToggle {
            MODES.iter().map(|(mode, label)| Row::plain(*label, Some(*mode), None)).collect()
        } else if hit == Hit::Source {
            if sources.is_empty() {
                vec![Row::plain("No audio sources available", None, Some(gfx::icon::MUSIC))]
            } else {
                sources.iter().map(|choice| Row::plain(choice.label.clone(), None, Some(gfx::icon::MUSIC))).collect()
            }
        } else {
            if vol_sources.is_empty() {
                vec![Row::plain("No audio outputs or apps available", None, Some(gfx::icon::VOLUME))]
            } else {
                vol_sources.iter().map(|choice| Row::plain(choice.label.clone(), None, Some(choice.icon))).collect()
            }
        };
        let chosen = track(menu, rows, hwnd, point, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY);
        if chosen > 0 {
            if hit == Hit::Body {
                match chosen {
                    BODY_TOGGLE_EXPAND => {
                        app::with(|app| {
                            if app.notch.expanded {
                                collapse(app);
                            } else {
                                expand(app);
                            }
                        });
                    }
                    BODY_CUSTOMIZE => app::defer(Deferred::OpenSettings(Some(crate::settings::CUSTOMIZE_PAGE))),
                    BODY_SETTINGS => app::defer(Deferred::OpenSettings(None)),
                    BODY_EXIT => app::defer(Deferred::Exit),
                    _ => {
                        app::with(|app| {
                            match chosen {
                                BODY_PIN => {
                                    app.cfg.pin_open = !app.cfg.pin_open;
                                    if app.cfg.pin_open && !app.notch.expanded {
                                        expand(app);
                                    }
                                }
                                BODY_CLICK_OPEN => app.cfg.click_to_open = !app.cfg.click_to_open,
                                BODY_MINIMAL => app.cfg.minimal = !app.cfg.minimal,
                                BODY_LIVE_CAPTURE => {
                                    if app.cfg.liquid.live == crate::glass::LiveMode::Off {
                                        app.cfg.liquid.live = crate::glass::LiveMode::Always;
                                        app.cfg.liquid.style = crate::glass::Style::LiquidGlass;
                                    } else {
                                        app.cfg.liquid.live = crate::glass::LiveMode::Off;
                                    }
                                    crate::glass::host::sync_live(app);
                                }
                                BODY_FREE_MOVE => {
                                    app.cfg.free_move = !app.cfg.free_move;
                                    if app.cfg.free_move {
                                        app.cfg.notch_style = 1;
                                    }
                                }
                                BODY_GROUP_TOP | BODY_GROUP_SIDES | BODY_GROUP_BOTTOM => {
                                    let group: &[usize] = match chosen {
                                        BODY_GROUP_TOP => &[0, 1, 2],
                                        BODY_GROUP_SIDES => &[3, 4],
                                        _ => &[5, 6, 7],
                                    };
                                    let hovered_idx = GROUP_HOVER.with(|g| g.get()).and_then(|(id, bi)| (id == chosen).then_some(bi));
                                    let anchor = hovered_idx
                                        .and_then(|bi| group.get(bi).copied())
                                        .unwrap_or_else(|| {
                                            let cur = group.iter().position(|&a| a == app.cfg.free_anchor);
                                            group[cur.map_or(0, |i| (i + 1) % group.len())]
                                        });
                                    app.cfg.set_free_anchor(anchor);
                                }
                                _ => {}
                            }
                            crate::config::save_json("config.json", &app.cfg);
                            crate::settings::refresh(app);
                            request_frame(app);
                        });
                    }
                }
            } else if hit == Hit::LyricsToggle {
                if let Some((mode, _)) = MODES.get(chosen - 1) {
                    app::with(|app| views::select_lyrics_mode(app, *mode));
                }
            } else if hit == Hit::Source {
                if let Some(choice) = sources.into_iter().nth(chosen - 1) {
                    crate::media::select_source(choice);
                }
            } else if hit == Hit::Volume {
                if let Some(choice) = vol_sources.into_iter().nth(chosen - 1) {
                    app::with(|app| {
                        if let Some(a) = app.audio.as_mut() {
                            a.select_target(choice.id);
                        }
                    });
                }
            }
        }
    }
    app::with(|app| {
        app.notch.menu_open = false;
        let mut cursor = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut cursor);
            let _ = ScreenToClient(hwnd, &mut cursor);
        }
        let (x, y) = (cursor.x as f32 / app.notch.scale, cursor.y as f32 / app.notch.scale - effective_top_pad(app));
        on_mouse_move(app, x, y);
        if !inside_body(app, x, y) { on_mouse_leave(app); }
        request_frame(app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_region_removes_all_border_edges_and_follows_roundness() {
        for scale in [1.0_f32, 1.5, 2.0] {
            let (width, height, inset) = ((200.0 * scale) as i32, (140.0 * scale) as i32, scale.ceil() as i32);
            for round in crate::config::ROUNDNESS {
                let region = frame_region(width, height, (13.0 * round * scale).round() as i32, inset);
                unsafe {
                    assert!(!region.is_invalid());
                    for point in [(0, height / 2), (width - 1, height / 2), (width / 2, 0), (width / 2, height - 1), (inset, inset)] {
                        assert!(!PtInRegion(region, point.0, point.1).as_bool(), "border/corner must be clipped");
                    }
                    assert!(PtInRegion(region, width / 2, height / 2).as_bool());
                    let _ = DeleteObject(region.into());
                }
            }
            let flat = frame_region(width, height, 0, inset);
            unsafe {
                assert!(PtInRegion(flat, inset, inset).as_bool(), "Flat keeps square corners");
                let _ = DeleteObject(flat.into());
            }
        }
    }

    #[test]
    #[ignore = "native graphics; requires isolated APPDATA ending in lyrics-toggle-test"]
    fn music_menu_renders_icons_and_tracks_live_accent_at_each_scale() {
        let mut app = tasks::integration::fixture();
        let output = crate::config::data_dir();
        std::fs::create_dir_all(&output).unwrap();
        for scale in [1.0, 1.5, 2.0] {
            app.notch.scale = scale;
            let menu = lyrics_menu(LyricsMode::Inside).unwrap();
            let rows = MODES.iter().map(|(mode, label)| Row::plain(*label, Some(*mode), None)).collect();
            let brush = theme(menu, rows, &app);
            let mut size = MEASUREITEMSTRUCT { CtlType: ODT_MENU, itemData: 1, ..Default::default() };
            assert!(measure(&app, LPARAM(&mut size as *mut _ as isize)));
            assert!(size.itemWidth >= (180.0 * scale) as u32);
            assert_eq!(size.itemHeight, (34.0 * scale) as u32);
            let mut colors = Vec::new();
            for accent in [0, 4] {
                // Repaint the same open menu with a changed config: no theme snapshot is cached.
                app.cfg.accent_follow_system = false;
                app.cfg.accent = accent;
                render::dc_snapshot(&app.gfx, &output.join(format!("music-menu-{accent}-{scale}.png")), size.itemWidth as i32, size.itemHeight as i32 * 4, |dc| {
                    for index in 0..4 {
                        let item = DRAWITEMSTRUCT {
                            CtlType: ODT_MENU, itemID: index + 1, itemData: index as usize + 1,
                            hwndItem: HWND(menu.0), hDC: dc,
                            rcItem: RECT { left: 0, top: index as i32 * size.itemHeight as i32, right: size.itemWidth as i32, bottom: (index as i32 + 1) * size.itemHeight as i32 },
                            itemState: windows::Win32::UI::Controls::ODS_FLAGS(if index == 1 { ODS_SELECTED.0 | ODS_CHECKED.0 } else { 0 }), ..Default::default()
                        };
                        assert!(draw(&app, LPARAM(&item as *const _ as isize)));
                    }
                    colors.push(unsafe { GetPixel(dc, size.itemWidth as i32 - (40.0 * scale) as i32, (51.0 * scale) as i32) });
                }).unwrap();
            }
            assert_ne!(colors[0], colors[1], "highlight follows current accent while the menu remains open");
            unsafe { DestroyMenu(menu).unwrap(); let _ = DeleteObject(brush.into()); }
            PRESENTATION.with(|p| *p.borrow_mut() = None);
        }
        unsafe { DestroyWindow(app.notch.hwnd).unwrap(); }
    }

    #[test]
    fn lyrics_menu_exposes_every_mode_and_checks_only_the_current_choice() {
        for (current, _) in MODES {
            let menu = lyrics_menu(current).unwrap();
            unsafe {
                assert_eq!(GetMenuItemCount(Some(menu)), MODES.len() as i32);
                for (index, (mode, _)) in MODES.iter().enumerate() {
                    assert_eq!(GetMenuItemID(menu, index as i32), index as u32 + 1);
                    let state = GetMenuState(menu, index as u32, MF_BYPOSITION);
                    assert_eq!(state & MF_CHECKED.0 != 0, *mode == current);
                }
                DestroyMenu(menu).unwrap();
            }
        }
    }
}
