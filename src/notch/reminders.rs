//! Reminder scheduling and events arriving from background threads.

use super::*;

/// How long before a calendar event its heads-up appears.
const EVENT_LEAD_S: i64 = 10 * 60;
/// While Windows is quiet, held reminders are checked again this often.
const QUIET_RECHECK_MS: u64 = 60_000;

/// Arms one timer for the earliest of: water reminder, task reminder, focus timer end.
pub fn schedule(app: &mut App) {
    let now = store::now();
    let quiet = app.cfg.respect_quiet && crate::quiet::active();
    let mut ms: u64 = 3_600_000;
    if let Some(end) = app.pomo.ends_at() {
        ms = ms.min(end.saturating_sub(app.now_ms()));
    }
    if let Some(end) = app.timer.ends_at() {
        ms = ms.min(end.saturating_sub(app.now_ms()));
    }
    if quiet {
        // Reminders held back by Do Not Disturb go out soon after it ends.
        ms = ms.min(QUIET_RECHECK_MS);
    } else {
        if let Some(t) = app.todos.next_due(now) {
            ms = ms.min(((t - now).max(0) as u64) * 1000);
        }
        if app.cfg.water_enabled {
            let c = &app.cfg;
            if let Some(t) = app.water.next_reminder(now, c.water_start_hour, c.water_end_hour, c.water_interval_min, c.goal_ml) {
                let wait = ((t - now).max(0) as u64) * 1000;
                // Do not spin while another alert is visible; wait until it clears or recheck slowly.
                ms = ms.min(if app.notch.alert.is_some() { wait.max(1_000) } else { wait });
            }
        }
        if let Some(t) = next_event_alert(app, now) {
            ms = ms.min(((t - now).max(0) as u64) * 1000);
        }
    }
    // Re-check at least hourly so a new day and sleep/resume are picked up.
    let ms = ms.clamp(50, 3_600_000);
    unsafe {
        SetTimer(Some(app.notch.hwnd), T_SCHED, ms as u32, None);
    }
}

pub(super) fn on_schedule(app: &mut App) {
    let now = store::now();
    let today = store::day_of(now);
    if today != app.last_day {
        app.last_day = today;
        app.water.snoozed_until = None;
        if app.cfg.todo_clear_done_daily {
            app.todos.clear_done_before(now);
            app.save_todos();
        }
    }
    let quiet = app.cfg.respect_quiet && crate::quiet::active();
    if let Some(phase) = app.pomo.poll(app.now_ms()) {
        let d = app.durations();
        if phase == Phase::Focus {
            app.stats.add_focus(today, (d.focus_ms / 60_000) as u32);
            app.save_stats();
            cheer(app);
        }
        let auto = if phase == Phase::Focus { app.cfg.auto_start_breaks } else { app.cfg.auto_start_focus };
        let now_ms = app.now_ms();
        app.pomo.advance(now_ms, &d, auto);
        show_alert(app, AlertKind::Pomodoro(phase));
    }
    if app.timer.poll(app.now_ms()) {
        show_alert(app, AlertKind::Timer);
    }
    if quiet {
        // Tasks, water and events wait; the Pomodoro and timer above still finish, silently.
        schedule(app);
        request_frame(app);
        return;
    }
    for id in due_events(app, now) {
        app.calendar_alerted.insert(id);
        if app.notch.alert.is_none() {
            show_alert(app, AlertKind::Event(id));
        }
    }
    let due = app.todos.due_alerts(now);
    for &id in &due {
        if let Some(t) = app.todos.get_mut(id) {
            t.alerted = true;
        }
        if app.notch.alert.is_none() {
            show_alert(app, AlertKind::Todo(id));
        }
    }
    if !due.is_empty() {
        app.save_todos();
    }
    if app.cfg.water_enabled && app.notch.alert.is_none() {
        let c = &app.cfg;
        if let Some(t) = app.water.next_reminder(now, c.water_start_hour, c.water_end_hour, c.water_interval_min, c.goal_ml) {
            if t <= now {
                app.water.snoozed_until = Some(now + c.water_interval_min as i64 * 60);
                app.save_water();
                show_alert(app, AlertKind::Water);
            }
        }
    }
    schedule(app);
    request_frame(app);
}

/// When the next event heads-up is due: an unannounced timed event, shortly before it starts.
fn next_event_alert(app: &App, now: i64) -> Option<i64> {
    if !app.cfg.calendar_reminders {
        return None;
    }
    app.calendar
        .iter()
        .filter(|e| !e.all_day && e.start > now && !app.calendar_alerted.contains(&e.id))
        .map(|e| (e.start - EVENT_LEAD_S).max(now))
        .min()
}

fn due_events(app: &App, now: i64) -> Vec<u64> {
    if !app.cfg.calendar_reminders {
        return Vec::new();
    }
    app.calendar
        .iter()
        .filter(|e| !e.all_day && e.start > now && e.start - EVENT_LEAD_S <= now && !app.calendar_alerted.contains(&e.id))
        .map(|e| e.id)
        .collect()
}

// ------------------------------------------------------------------ events from background threads

pub fn drain_events(app: &mut App) {
    crate::settings::refresh(app);
    let mut redraw = false;
    while let Ok(ev) = app.events.try_recv() {
        crate::profile::count("event");
        redraw |= on_event(app, ev);
    }
    if redraw || app.notch.alert.is_some() {
        request_frame(app);
    }
}

/// A long pause between two songs breaks the chain: what plays after it says nothing about the first.
const TRANSITION_GAP: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Notes that `next` followed the song on screen, so its lyrics can be fetched ahead next time.
fn learn_transition(app: &mut App, next: &crate::events::MediaInfo) {
    if !app.cfg.music_shown() { return; }
    let Some(prev) = app.media.as_ref() else { return };
    let paused_long = !prev.info.playing && prev.at.elapsed() > TRANSITION_GAP;
    // Only songs in one automatic player: a browser tab or a podcast after a song must never become
    // something fetched ahead under that player's name.
    let automatic = |i: &crate::events::MediaInfo| crate::lyric_filter::policy(&app.cfg, i) == crate::lyric_filter::Policy::Automatic;
    let song = crate::lyric_filter::assessment(next).verdict != crate::song_gate::Verdict::NotSong;
    if !app.cfg.lyrics_learn || paused_long || prev.info.app_id != next.app_id || !automatic(&prev.info) || !automatic(next) || !song {
        return;
    }
    let (info, played) = (prev.info.clone(), prev.position_ms());
    if app.history.record(&info, played, next, store::now()) {
        app.save_history();
    }
}

/// Applies one background event; returns true when the notch looks different afterwards.
pub(super) fn on_event(app: &mut App, ev: Event) -> bool {
    match ev {
        Event::SoundImported { result, replacement } => { crate::settings::sounds::import_finished(app, result, replacement); false },
        Event::SoundMessage(message) => { crate::settings::sounds::message(app, &message); false },
        Event::Media(info) => {
            if let Some(info) = &info {
                let changed = app.media.as_ref().is_none_or(|m| m.info.track_key() != info.track_key());
                if changed && app.recent.played(&info.title, &info.artist, store::now()) {
                    crate::config::save_json("recent.json", &app.recent);
                }
                if changed {
                    learn_transition(app, info);
                }
            }
            app.media = info.map(|info| app::Media { info, at: Instant::now() });
            crate::lyric_filter::reconcile(app);
            true
        }
        Event::Artwork { key, art } => {
            app.art_color = art.as_ref().and_then(|a| a.color);
            app.art_colors = art.as_ref().and_then(|a| a.colors);
            app.artwork = art.and_then(|a| app.gfx.bitmap_from_pixels(&a)).map(|s| (key, s));
            app.notch.art = None;
            true
        }
        Event::Lyrics { key, generation, outcome } => {
            crate::lyric_filter::apply(app, key, generation, outcome);
            true
        }
        Event::Volume { level, muted } => {
            if app.cfg.hud_volume {
                show_hud(app, Hud::Volume { level, muted });
            }
            false
        }
        Event::AudioDeviceChanged => {
            if let Some(a) = app.audio.as_mut() {
                a.rebind();
            }
            false
        }
        Event::Network { connected, name } => {
            let state = (connected, name.clone());
            let previous = app.network.replace(state.clone());
            if connected && previous.as_ref().is_some_and(|p| !p.0) {
                crate::lyric_filter::reconnected(app);
            }
            if previous.is_some_and(|p| p != state) && app.cfg.hud_wifi {
                show_hud(app, Hud::Wifi { connected, name });
            }
            false
        }
        Event::Bluetooth { name, connected } => {
            if app.cfg.hud_headphones {
                show_hud(app, Hud::Headphones { name, connected });
            }
            false
        }
        Event::Update(status) => {
            use crate::update::{Status, MODE_AUTO, MODE_OFF};
            if let Status::Available(r) = &status {
                let known = app.update.version() == Some(r.version.as_str());
                if !known && app.cfg.update_mode != MODE_OFF {
                    let text = if app.cfg.update_mode == MODE_AUTO {
                        format!("SuiNotch {} installs when you're away", r.version)
                    } else {
                        format!("SuiNotch {} is available", r.version)
                    };
                    notice(app, &text);
                }
            }
            if let Status::Failed(message) = &status {
                if app.update.tab_visible() { notice(app, message); }
            }
            if let Status::Installed(version) = &status {
                notice(app, &format!("SuiNotch {version} installed"));
            }
            update_status(app, status);
            crate::settings::refresh(app);
            true
        }
        Event::PlayerPicked(id) => {
            app.cfg.preferred_player = id;
            app.save_config();
            false
        }
        Event::Wallpaper { signature, pixels } => app.notch.glass.wallpaper_ready(&signature, pixels),
        Event::Calendar { events, error } => {
            if let Some(events) = events {
                app.calendar = events;
                app.calendar_alerted.retain(|id| app.calendar.iter().any(|e| e.id == *id));
                app.calendar_synced = Some(store::now());
                app.calendar_error.clear();
            }
            if let Some(e) = error {
                app.calendar_error = e;
            }
            schedule(app);
            crate::settings::refresh(app);
            true
        }
    }
}

pub(super) fn on_power(app: &mut App, lparam: LPARAM) {
    use windows::Win32::System::Power::POWERBROADCAST_SETTING;
    let Some(setting) = (unsafe { (lparam.0 as *const POWERBROADCAST_SETTING).as_ref() }) else { return };
    let value = if setting.DataLength >= 4 { unsafe { *(setting.Data.as_ptr() as *const u32) } } else { 0 };
    if setting.PowerSetting == sys::GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS {
        if app.cfg.hud_brightness {
            show_hud(app, Hud::Brightness(value.min(100) as u8));
        }
    } else if setting.PowerSetting == sys::GUID_ACDC_SOURCE || setting.PowerSetting == sys::GUID_BATTERY_PERCENT {
        let (percent, charging, has) = sys::battery();
        if !has {
            return;
        }
        let prev = app.last_battery.replace((percent, charging));
        let Some((prev_pct, prev_charging)) = prev else { return };
        if prev_charging != charging && app.cfg.hud_battery {
            show_hud(app, Hud::Battery { percent, charging });
        } else if !charging && prev_pct > LOW_BATTERY && percent <= LOW_BATTERY && app.cfg.hud_battery {
            show_alert(app, AlertKind::LowBattery(percent));
        }
    }
}

