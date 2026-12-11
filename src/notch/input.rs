//! Mouse, wheel and keyboard input, plus the inline text field.

use super::*;

/// A mouse position in the notch's own space: the window point minus the gap above a floating notch.
pub(super) fn point(lparam: LPARAM, scale: f32, gap: f32) -> (f32, f32) {
    let x = (lparam.0 & 0xffff) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xffff) as i16 as f32;
    (x / scale, y / scale - gap)
}

pub(super) fn inside_body(app: &App, x: f32, y: f32) -> bool {
    let b = app.notch.body();
    // The gap above a top-edge notch counts too, so flicking the mouse to the screen edge opens it.
    let top = if app.cfg.free_move || app.notch.pos_y.value > 0.05 { 0.0 } else { -app.notch.gap.value };
    let pill_hit = app.notch.pill_alpha.value > 0.5
        && (x - b.cx()).abs() < app.notch.pill_w.value / 2.0
        && if views::outside_above(app) {
            y < b.y && y > b.y - app.cfg.lyric_look().room_below(app.notch.pill_h.value)
        } else {
            y > b.bottom() && y < b.bottom() + app.cfg.lyric_look().room_below(app.notch.pill_h.value)
        };
    R::new(b.x - FLARE, top, b.w + 2.0 * FLARE, b.h + 2.0 - top).contains(x, y) || pill_hit
}

fn snap_free_position(app: &App, bx: i32, by: i32, alt_held: bool) -> (f32, f32, Option<usize>) {
    let n = &app.notch;
    let scale = n.scale;
    let avail = avail_work_rect(&n.monitor, app.cfg.gap_px(), scale);
    let bw = (n.w.value * scale).round() as i32;
    let bh = (n.h.value * scale).round() as i32;
    let tx = (avail.right - avail.left - bw).max(1) as f32;
    let ty = (avail.bottom - avail.top - bh).max(1) as f32;
    if alt_held {
        let m = n.monitor.rect;
        let cx = bx.clamp(m.left, (m.right - bw).max(m.left));
        let cy = by.clamp(m.top, (m.bottom - bh).max(m.top));
        let nx = ((cx - avail.left) as f32 / tx).clamp(-0.2, 1.2);
        let ny = ((cy - avail.top) as f32 / ty).clamp(-0.2, 1.2);
        return (nx, ny, None);
    }
    let snap_px = 32.0 * scale;
    let x_cands = [
        ((bx - avail.left).abs() as f32, 0.0f32),
        (((bx + bw / 2) - (avail.left + avail.right) / 2).abs() as f32, 0.5f32),
        (((bx + bw) - avail.right).abs() as f32, 1.0f32),
    ];
    let y_cands = [
        ((by - avail.top).abs() as f32, 0.0f32),
        (((by + bh / 2) - (avail.top + avail.bottom) / 2).abs() as f32, 0.5f32),
        (((by + bh) - avail.bottom).abs() as f32, 1.0f32),
    ];
    let nx = x_cands
        .into_iter()
        .filter(|(d, _)| *d <= snap_px)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, v)| v)
        .unwrap_or_else(|| ((bx - avail.left) as f32 / tx).clamp(0.0, 1.0));
    let ny = y_cands
        .into_iter()
        .filter(|(d, _)| *d <= snap_px)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, v)| v)
        .unwrap_or_else(|| ((by - avail.top) as f32 / ty).clamp(0.0, 1.0));
    let snap_anchor = crate::config::FREE_ANCHORS
        .iter()
        .position(|&(ax, ay, _)| (ax - nx).abs() < 0.001 && (ay - ny).abs() < 0.001);
    (nx, ny, snap_anchor)
}

pub(super) fn on_mouse_move(app: &mut App, x: f32, y: f32) {
    if app.notch.island_drag.is_some() {
        let mut cur = POINT::default();
        unsafe { let _ = GetCursorPos(&mut cur); }
        let alt_held = unsafe { GetKeyState(VK_MENU.0 as i32) < 0 };
        let (dx, dy, active) = {
            let drag = app.notch.island_drag.as_mut().unwrap();
            let dx = cur.x - drag.start_cursor.0;
            let dy = cur.y - drag.start_cursor.1;
            if !drag.active && (dx.abs() + dy.abs()) > (5.0 * app.notch.scale).round() as i32 {
                drag.active = true;
                unsafe { let _ = KillTimer(Some(app.notch.hwnd), T_HOVER); }
            }
            (drag.start_body.0 + dx, drag.start_body.1 + dy, drag.active)
        };
        if active {
            let (nx, ny, snap_anchor) = snap_free_position(app, dx, dy, alt_held);
            app.notch.pos_x.snap(nx);
            app.notch.pos_y.snap(ny);
            if let Some(drag) = app.notch.island_drag.as_mut() {
                drag.snap_anchor = snap_anchor;
                drag.alt_held = alt_held;
            }
            request_frame(app);
            return;
        }
    }
    let prev_mouse = app.notch.mouse;
    app.notch.mouse = (x, y);
    let inside = inside_body(app, x, y);
    let mut dirty = false;
    if inside && !app.notch.hovering {
        app.notch.hovering = true;
        dirty = true;
        unsafe {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: app.notch.hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            KillTimer(Some(app.notch.hwnd), T_LEAVE).ok();
            if app.cfg.expand_on_hover && !app.cfg.click_to_open && !app.notch.expanded && app.notch.alert.is_none() {
                SetTimer(Some(app.notch.hwnd), T_HOVER, app.cfg.hover_delay_ms().max(1), None);
            }
        }
        if mascot_visible(app) {
            app.notch.mascot.poke();
        }
    } else if !inside && app.notch.hovering && app.notch.pressed.is_none() {
        on_mouse_leave(app);
    }
    let hover = app.notch.hit_at(x, y);
    if hover != app.notch.hover {
        app.notch.hover = hover;
        dirty = true;
    }
    let vol_target = if matches!(hover, Some(Hit::Volume | Hit::VolumeBar)) || app.notch.vol_drag { 1.0 } else { 0.0 };
    if (app.notch.volume_open.target - vol_target).abs() > 0.01 {
        app.notch.volume_open.set(vol_target);
        dirty = true;
    }
    if app.notch.vol_drag {
        set_volume_from(app, x, y);
        dirty = true;
    }
    if let Some(i) = app.notch.mixer_drag {
        set_mixer_from(app, i, x);
        dirty = true;
    }
    if app.notch.seek_drag.is_some() {
        if let Some(r) = views::seek_bar_rect(app) {
            app.notch.seek_drag = Some(((x - r.x) / r.w).clamp(0.0, 1.0));
        }
        dirty = true;
    }
    if let Some((Hit::ShelfItem(i), px, py)) = app.notch.pressed {
        if (x - px).abs() + (y - py).abs() > 6.0 {
            app.notch.pressed = None;
            let mut indices: Vec<usize> = if app.notch.shelf_sel.contains(&i) { app.notch.shelf_sel.iter().copied().collect() } else { vec![i] };
            indices.retain(|&k| k < app.shelf.items.len());
            unsafe {
                let _ = ReleaseCapture();
            }
            app::defer(Deferred::DragOut(indices));
        }
    }
    if let Some((Hit::ClipItem(i), px, py)) = app.notch.pressed {
        if (x - px).abs() + (y - py).abs() > 6.0 {
            app.notch.pressed = None;
            unsafe {
                let _ = ReleaseCapture();
            }
            app::defer(Deferred::DragClip(i));
        }
    }
    let body = app.notch.body();
    let bar_was = app.notch.hovering && prev_mouse.1 < 34.0 && (prev_mouse.0 - body.cx()).abs() < 140.0;
    let bar_now = app.notch.hovering && y < 34.0 && (x - body.cx()).abs() < 140.0;
    if bar_was != bar_now
        || (app.cfg.liquid.spotlight && app.notch.hovering && app.notch.glass.active(&app.cfg.liquid))
        || (app.notch.expanded && app.notch.shown_page() == Page::Music && app.notch.lyrics_view)
    {
        dirty = true;
    }
    if dirty {
        request_frame(app);
    }
}

pub(super) fn on_mouse_leave(app: &mut App) {
    app.notch.hovering = false;
    app.notch.hover = None;
    app.notch.volume_open.set(0.0);
    unsafe {
        KillTimer(Some(app.notch.hwnd), T_HOVER).ok();
        if !app.cfg.keep_open_on_leave && !app.cfg.pin_open {
            SetTimer(Some(app.notch.hwnd), T_LEAVE, app.cfg.hover_close_delay_ms().max(1), None);
        }
    }
    request_frame(app);
}

pub(super) fn set_volume_from(app: &mut App, x: f32, y: f32) {
    if let (Some(r), Some(audio)) = (views::volume_bar_rect(app), app.audio.as_ref()) {
        audio.set(views::volume_fraction(r, x, y));
    }
}

pub(super) fn on_button_down(app: &mut App, x: f32, y: f32) {
    app.notch.glass.press(&app.cfg.liquid, x, y + effective_top_pad(app));
    let hit = app.notch.hit_at(x, y);
    app.notch.pressed = hit.map(|h| (h, x, y));
    if app.cfg.free_move && hit == Some(Hit::Body) && app.notch.alert.is_none() && app.notch.hud.is_none() {
        let mut cur = POINT::default();
        unsafe { let _ = GetCursorPos(&mut cur); }
        app.notch.island_drag = Some(IslandDrag {
            start_cursor: (cur.x, cur.y),
            start_body: body_origin_px(app),
            active: false,
            snap_anchor: None,
            alt_held: unsafe { GetKeyState(VK_MENU.0 as i32) < 0 },
            side: side_anchor(app),
        });
    }
    unsafe {
        SetCapture(app.notch.hwnd);
    }
    match hit {
        Some(Hit::VolumeBar) => {
            app.notch.vol_drag = true;
            set_volume_from(app, x, y);
        }
        Some(Hit::Seek) => {
            if let Some(r) = views::seek_bar_rect(app) {
                app.notch.seek_drag = Some(((x - r.x) / r.w).clamp(0.0, 1.0));
            }
        }
        Some(Hit::MixerVol(i)) => {
            app.notch.mixer_drag = Some(i);
            set_mixer_from(app, i, x);
        }
        _ => {}
    }
    request_frame(app);
}

pub(super) fn on_double_click(app: &mut App, x: f32, y: f32) {
    if app.notch.expanded && app.notch.shown_page() == Page::Calendar {
        if let Some(Hit::CalDay(day)) = app.notch.hit_at(x, y) {
            // Reuse Calendar's Add flow, including date context and draft restoration.
            // Consume the second press so its release cannot activate the new page.
            app.notch.pressed = None;
            app.notch.cal_sel = day;
            views::click(app, Hit::CalAdd, (false, false));
            return;
        }
    }
    // Windows replaces the second button-down with DBLCLK. Other controls still
    // need that press to retain their normal repeated-click behavior.
    on_button_down(app, x, y);
}

pub(super) fn on_button_up(app: &mut App, x: f32, y: f32) {
    unsafe {
        let _ = ReleaseCapture();
    }
    let pressed = app.notch.pressed.take();
    app.notch.vol_drag = false;
    app.notch.mixer_drag = None;
    if let Some(drag) = app.notch.island_drag.take() {
        if drag.active {
            if let Some(idx) = drag.snap_anchor.filter(|_| !drag.alt_held) {
                app.cfg.set_free_anchor(idx);
            } else {
                app.cfg.free_anchor = crate::config::FREE_ANCHORS.len();
                app.cfg.free_x = app.notch.pos_x.value.clamp(-0.2, 1.2);
                app.cfg.free_y = app.notch.pos_y.value.clamp(-0.2, 1.2);
            }
            crate::config::save_json("config.json", &app.cfg);
            crate::settings::refresh(app);
            request_frame(app);
            return;
        }
    }
    if let Some(frac) = app.notch.seek_drag.take() {
        if let Some(m) = &app.media {
            let ms = (frac * m.info.duration_ms as f32) as u64;
            crate::media::command(crate::media::Command::Seek(ms));
            if let Some(m) = app.media.as_mut() {
                m.info.position_ms = ms;
                m.at = Instant::now();
            }
        }
        request_frame(app);
        return;
    }
    let hit = app.notch.hit_at(x, y);
    if let (Some((p, _, _)), Some(h)) = (pressed, hit) {
        if p == h {
            let mods = unsafe { (GetKeyState(VK_CONTROL.0 as i32) < 0, GetKeyState(VK_SHIFT.0 as i32) < 0) };
            views::click(app, h, mods);
        }
    }
    if !app.notch.expanded && hit.is_some_and(|h| h == Hit::Body) && app.notch.alert.is_none() {
        expand(app);
        if app.cfg.keep_open_on_leave {
            unsafe {
                let _ = SetForegroundWindow(app.notch.hwnd);
            }
        }
    }
    if app.notch.expanded && app.notch.page == Page::Todo {
        unsafe {
            let _ = SetForegroundWindow(app.notch.hwnd);
        }
    }
    request_frame(app);
}

pub(super) fn on_wheel(app: &mut App, delta: i16, horizontal: bool) {
    if delta == 0 {
        return;
    }
    let steps = delta as f32 / 120.0;
    if !app.notch.expanded {
        // Gesture / edge triggers on the closed notch: wheel adjusts volume, Shift/H-wheel skips tracks.
        if horizontal && app.cfg.music_shown() && app.media.is_some() {
            let next = steps > 0.0;
            crate::media::command(if next { crate::media::Command::Next } else { crate::media::Command::Previous });
            notice(app, if next { "Next track" } else { "Previous track" });
        } else if let Some(a) = app.audio.as_ref() {
            let (v, _) = a.get();
            let target = (v + steps * 0.04).clamp(0.0, 1.0);
            a.set(target);
            let (level, muted) = a.get();
            show_hud(app, Hud::Volume { level, muted });
        }
        request_frame(app);
        return;
    }
    let over_list = matches!(app.notch.hover, Some(Hit::ShelfItem(_) | Hit::ClipItem(_) | Hit::TodoRow(_) | Hit::TodoTitle(_) | Hit::TodoDelete(_) | Hit::TodoCheck(_) | Hit::TodoDue(_)));
    if !horizontal && over_list && app.notch.page == Page::Todo && views::todo_overflow(app) > 0.0 {
        let max = views::todo_overflow(app);
        let t = (app.notch.todo_scroll.target - steps * 36.0).clamp(0.0, max);
        app.notch.todo_scroll.set(t);
    } else if over_list && app.notch.page == Page::Shelf && views::shelf_overflow(app) > 0.0 {
        let max = views::shelf_overflow(app);
        let t = (app.notch.shelf_scroll.target - steps * 90.0).clamp(0.0, max);
        app.notch.shelf_scroll.set(t);
    } else if over_list && app.notch.page == Page::Clipboard && views::clip_overflow(app) > 0.0 {
        let max = views::clip_overflow(app);
        let t = (app.notch.clip_scroll.target - steps * 90.0).clamp(0.0, max);
        app.notch.clip_scroll.set(t);
    } else if matches!(app.notch.hover, Some(Hit::Volume | Hit::VolumeBar)) {
        if let Some(a) = app.audio.as_ref() {
            let (v, _) = a.get();
            a.set(v + steps * 0.04);
        }
    } else {
        step_page(app, if steps < 0.0 { 1 } else { -1 });
    }
    request_frame(app);
}

pub(super) fn set_mixer_from(app: &mut App, i: usize, x: f32) {
    if let (Some(r), Some(session), Some(audio)) = (app.notch.mixer_bars.get(i), app.notch.mixer_sessions.get_mut(i), app.audio.as_ref()) {
        let frac = ((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0);
        audio.set_target_volume(&session.id, frac);
        session.level = frac;
        if frac > 0.0 {
            session.muted = false;
        }
    }
}

pub(super) fn on_middle_click(app: &mut App) {
    if app.notch.expanded {
        return;
    }
    if app.cfg.music_shown() && app.media.is_some() {
        let was_playing = app.media.as_ref().is_some_and(|m| m.info.playing);
        crate::media::command(crate::media::Command::PlayPause);
        notice(app, if was_playing { "Paused" } else { "Playing" });
    } else if app.focus_running() {
        let d = app.durations();
        if app.pomo.is_running() { app.pomo.toggle(app.now_ms(), &d); }
        else if app.timer.is_running() { app.timer.toggle(app.now_ms()); }
        else if app.stopwatch.is_running() { app.stopwatch.toggle(app.now_ms()); }
        notice(app, "Focus toggled");
    }
    request_frame(app);
}

pub(super) fn on_key(app: &mut App, vk: VIRTUAL_KEY) {
    if !app.notch.expanded {
        return;
    }
    if app.notch.field.is_some() && matches!(app.notch.page, Page::Todo | Page::Notes) {
        let selected = app.notch.time_select_all && app.notch.field.as_ref().is_some_and(|f| f.target == EditTarget::ReminderTime);
        if selected && matches!(vk, VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_DELETE) {
            let field = app.notch.field.as_mut().unwrap();
            if vk == VK_DELETE { field.text.clear(); }
            field.caret = if matches!(vk, VK_LEFT | VK_HOME | VK_DELETE) { 0 } else { field.text.chars().count() };
            app.notch.time_select_all = false;
            request_frame(app);
            return;
        }
        let f = app.notch.field.as_mut().expect("field");
        let len = f.text.chars().count();
        match vk {
            VK_LEFT => f.caret = f.caret.saturating_sub(1),
            VK_RIGHT => f.caret = (f.caret + 1).min(len),
            VK_HOME => f.caret = 0,
            VK_END => f.caret = len,
            VK_DELETE if f.caret < len => {
                let mut chars: Vec<char> = f.text.chars().collect();
                chars.remove(f.caret);
                f.text = chars.into_iter().collect();
            }
            VK_RETURN => {
                let renaming = matches!(f.target, EditTarget::Rename(_));
                commit_field(app);
                if renaming {
                    app.notch.field = None;
                }
            }
            VK_ESCAPE => {
                if f.target == EditTarget::ReminderTime {
                    cancel_time_edit(app);
                } else {
                    app.notch.field = None;
                    app.notch.new_due = None;
                    app.notch.task_error = None;
                }
            }
            _ => {}
        }
        request_frame(app);
        return;
    }
    match vk {
        VK_LEFT => step_page(app, -1),
        VK_RIGHT => step_page(app, 1),
        VK_ESCAPE => collapse(app),
        VK_SPACE if app.notch.page == Page::Music => crate::media::command(crate::media::Command::PlayPause),
        VK_SPACE if app.notch.page == Page::Timer => {
            let hit = match app.cfg.focus_mode {
                1 => Hit::TimerToggle,
                2 => Hit::WatchToggle,
                _ => Hit::PomoToggle,
            };
            views::click(app, hit, (false, false));
        }
        _ => {}
    }
    request_frame(app);
}

pub(super) fn on_char(app: &mut App, ch: u16) {
    if !app.notch.expanded || !matches!(app.notch.page, Page::Todo | Page::Notes) {
        return;
    }
    let Some(f) = app.notch.field.as_mut() else { return };
    let Some(c) = char::from_u32(ch as u32) else { return };
    if f.target == EditTarget::ReminderTime {
        if c == '\u{1}' {
            app.notch.time_select_all = true;
            request_frame(app);
            return;
        }
        if app.notch.time_select_all && (!c.is_control() || matches!(c, '\u{8}' | '\u{16}')) {
            f.text.clear();
            f.caret = 0;
            app.notch.time_select_all = false;
        }
    }
    let mut chars: Vec<char> = f.text.chars().collect();
    match c {
        '\u{8}' => {
            if f.caret > 0 {
                chars.remove(f.caret - 1);
                f.caret -= 1;
            }
        }
        '\r' | '\n' | '\u{1b}' | '\t' => return,
        '\u{16}' => {
            // Ctrl+V
            if let Some(text) = clipboard_text() {
                let room = 200usize.saturating_sub(chars.len());
                let insert: Vec<char> = text.chars().filter(|c| !c.is_control()).take(room).collect();
                for (k, c) in insert.iter().enumerate() {
                    chars.insert(f.caret + k, *c);
                }
                f.caret += insert.len();
            }
        }
        c if c.is_control() => return,
        c => {
            if chars.len() < 200 {
                chars.insert(f.caret, c);
                f.caret += 1;
            }
        }
    }
    f.text = chars.into_iter().collect();
    request_frame(app);
}

pub fn clipboard_text() -> Option<String> {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    unsafe {
        OpenClipboard(None).ok()?;
        let result = (|| {
            let h = GetClipboardData(13).ok()?;
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        })();
        let _ = CloseClipboard();
        result
    }
}

pub fn commit_field(app: &mut App) {
    let Some(f) = app.notch.field.clone() else { return };
    match f.target {
        EditTarget::NewTask => {
            if f.text.trim().is_empty() {
                return;
            }
            let due = app.notch.new_due;
            if due.is_some_and(|due| due <= store::now()) {
                app.notch.task_error = Some("The reminder has passed; choose a future time or turn it off".into());
                return;
            }
            if let Some(id) = app.todos.add(&f.text, due, app.notch.new_color) {
                if let Some(day) = app.notch.task_day {
                    app.todos.get_mut(id).unwrap().scheduled_day = Some(day);
                }
                app.notch.field = Some(TextField { target: EditTarget::NewTask, text: String::new(), caret: 0 });
                app.notch.new_due = None;
                app.notch.due_edit = None;
                app.notch.task_error = None;
                app.save_todos();
                schedule(app);
                let max = views::todo_overflow(app);
                app.notch.todo_scroll.set(max);
            }
        }
        EditTarget::Rename(id) => {
            app.todos.rename(id, &f.text);
            app.save_todos();
        }
        EditTarget::NewNote => {
            if app.notes.add(&f.text, store::now()).is_some() {
                app.save_notes();
                app.notch.field = Some(TextField { target: EditTarget::NewNote, text: String::new(), caret: 0 });
            }
        }
        EditTarget::EditNote(id) => {
            if app.notes.update(id, &f.text, store::now()) {
                app.save_notes();
            }
        }
        EditTarget::ReminderTime => {
            let day = views::reminder_day(app)
                .or_else(|| views::current_due(app).map(store::day_of))
                .unwrap_or_else(|| store::day_of(store::now()));
            let result = parse_time(&f.text)
                .ok_or("Enter a valid time, such as 09:00 or 2:30 pm")
                .and_then(|(hour, minute)| reminder_at(day, hour, minute, store::now()));
            match result {
                Ok(due) => {
                    views::apply_due(app, Some(due));
                    app.notch.field = app.notch.time_return.take();
                    app.notch.time_select_all = false;
                }
                Err(error) => app.notch.task_error = Some(error.into()),
            }
        }
    }
}

