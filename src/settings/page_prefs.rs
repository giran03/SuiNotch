//! Dedicated Page Layout Customizer in Settings for all 12 notch pages.

use super::*;
use crate::notch::Page;
use crate::page_cfg::PRESET_LABELS;

impl Ui<'_, '_> {
    pub(super) fn page_prefs(&mut self, cfg: &mut Config) {
        self.title("Page Layout");
        self.page_selector_strip(cfg);

        let page = self.s.custom_page;
        let page_title = format!("{}  ·  Customize", page.label());
        self.section(&page_title);
        let r = self.card(&[ROW_SUB, ROW_SUB, ROW_SUB]);
        self.button(r[0], "Preview in notch", Some("Open the notch directly to this page to inspect changes live"), "Preview", Act::CustomPagePreview(page), false);
        self.button(r[1], "Reset this page", Some("Restore this page's layout, data and text options to defaults"), "Reset page", Act::CustomPageReset(page), false);
        self.button(r[2], "Reset all pages", Some("Restore customization for all 12 notch pages to defaults"), "Reset all", Act::CustomPageResetAll, true);

        self.section("Quick presets");
        let r = self.card(&[ROW_SEG]);
        let lr = R::new(r[0].x, r[0].y, r[0].w, 52.0);
        self.label_fit(lr, "Style preset", Some("Apply a curated Minimal, Balanced or Detailed setup to this page"), 16.0);
        self.segments(
            R::new(r[0].x + 16.0, r[0].bottom() - 40.0, r[0].w - 32.0, 30.0),
            &PRESET_LABELS,
            None,
            99_100 + page as usize,
            |i| Act::CustomPagePreset(page, i),
        );

        match page {
            Page::Music => self.prefs_music(cfg),
            Page::Timer => self.prefs_focus(cfg),
            Page::Water => self.prefs_water(cfg),
            Page::Shelf => self.prefs_shelf(cfg),
            Page::Clipboard => self.prefs_clipboard(cfg),
            Page::Todo => self.prefs_todo(cfg),
            Page::Calendar => self.prefs_calendar(cfg),
            Page::Stats => self.prefs_stats(cfg),
            Page::System => self.prefs_system(cfg),
            Page::Mixer => self.prefs_mixer(cfg),
            Page::Notes => self.prefs_notes(cfg),
            Page::Clock => self.prefs_clock(cfg),
            Page::Updates => {}
        }
    }

    fn page_selector_strip(&mut self, cfg: &Config) {
        let pages = crate::notch::Notch::ordered_pages(cfg);
        let cols = 6usize;
        let gap = 6.0;
        let w = (self.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let h = 30.0;
        for (i, &p) in pages.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let r = R::new(self.x + col as f32 * (w + gap), self.y + row as f32 * (h + gap), w, h);
            let act = Act::CustomPageTab(p);
            self.s.hits.push((r, act));
            let active = self.s.custom_page == p;
            let bg = if active {
                Self::accent(cfg).a(0.32)
            } else if hovered(self.s, act) {
                C::WHITE.a(0.12)
            } else {
                C::WHITE.a(0.05)
            };
            self.cv.fill_rrect(r, 8.0 * self.round, bg);
            if active {
                self.cv.stroke_rrect(r.inset(0.5, 0.5), 8.0 * self.round, Self::accent(cfg).a(0.75), 1.0);
            }
            self.cv.text(p.label(), r, 11.5, if active { 650 } else { 500 }, if active { C::WHITE } else { DIM }, Align::Center);
        }
        let rows = pages.len().div_ceil(cols) as f32;
        self.y += rows * (h + gap) + 10.0;
    }

    fn prefs_music(&mut self, cfg: &mut Config) {
        self.section("Layout & artwork");
        let r = self.card(&[ROW_SEG, ROW_SEG, ROW_SEG, ROW_SUB, ROW_SUB]);
        self.pref_seg(cfg, r[0], "Music layout", Some("Arrange cover art, controls and lyrics"), &["Classic", "Mirrored", "Minimal", "Lyrics Focus"], |p| &mut p.music.layout);
        self.pref_seg(cfg, r[1], "Artwork shape", Some("Corner style for album covers"), &["Rounded", "Square", "Circle disc"], |p| &mut p.music.art_style);
        self.pref_seg(cfg, r[2], "Click artwork", Some("What clicking the cover art does"), &["Play/Pause", "Recent", "Lyrics"], |p| &mut p.music.art_click);
        self.pref_toggle(cfg, r[3], "Spin artwork while playing", Some("Smoothly rotate the album cover during playback"), |p| &mut p.music.art_spin);
        self.pref_toggle(cfg, r[4], "Ambient artwork glow", Some("Soft colour halo behind the album cover"), |p| &mut p.music.show_art_glow);

        self.section("Data & controls");
        let r = self.card(&[ROW_SEG, ROW, ROW_SUB, ROW_SUB, ROW, ROW, ROW, ROW_SUB]);
        self.pref_seg(cfg, r[0], "Progress bar style", Some("Playback scrub bar thickness"), &["Thin", "Thick", "Hidden"], |p| &mut p.music.progress_style);
        self.pref_toggle(cfg, r[1], "Show artist name", None, |p| &mut p.music.show_artist);
        self.pref_toggle(cfg, r[2], "Show source player", Some("Show active player badge such as Spotify or Apple Music"), |p| &mut p.music.show_source);
        self.pref_toggle(cfg, r[3], "Show timestamps", Some("Elapsed and remaining song duration"), |p| &mut p.music.show_timestamps);
        self.pref_toggle(cfg, r[4], "Show volume control", None, |p| &mut p.music.show_volume);
        self.pref_toggle(cfg, r[5], "Show recent tracks button", None, |p| &mut p.music.show_recent_btn);
        self.pref_toggle(cfg, r[6], "Show lyrics button", None, |p| &mut p.music.show_lyrics_btn);
        self.pref_toggle(cfg, r[7], "Show mini visualizer", Some("Show live equalizer bars inside the expanded Music page"), |p| &mut p.music.show_visualizer);

        self.section("Lyrics panel text");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Lyrics panel text size", None, &["Small", "Medium", "Large"], |p| &mut p.music.lyrics_size);
        self.pref_seg(cfg, r[1], "Lyrics panel alignment", None, &["Left", "Center"], |p| &mut p.music.lyrics_align);
    }

    fn prefs_focus(&mut self, cfg: &mut Config) {
        self.section("Layout & visuals");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Focus layout", None, &["Ring Left", "Ring Right", "Compact Bar", "Zen Ring"], |p| &mut p.focus.layout);
        self.pref_seg(cfg, r[1], "Ring thickness", None, &["Thin", "Normal", "Bold"], |p| &mut p.focus.ring_thickness);

        self.section("Data & text");
        let r = self.card(&[ROW_SUB, ROW_SUB, ROW_SUB, ROW_SUB, ROW_SUB, ROW_SEG, ROW]);
        self.pref_toggle(cfg, r[0], "Show mode switcher", Some("Pomodoro, Timer and Stopwatch tabs"), |p| &mut p.focus.show_mode_tabs);
        self.pref_toggle(cfg, r[1], "Show phase label", Some("Focus, Short break, Timer or Stopwatch label inside the gauge"), |p| &mut p.focus.show_phase_label);
        self.pref_toggle(cfg, r[2], "Show session progress", Some("Session counter and completion dots"), |p| &mut p.focus.show_session_dots);
        self.pref_toggle(cfg, r[3], "Show timer end time", Some("Display \"Ends at HH:MM\" while countdown is active"), |p| &mut p.focus.show_timer_eta);
        self.pref_toggle(cfg, r[4], "Show elapsed time", Some("Display elapsed time instead of remaining on Pomodoro and Timer"), |p| &mut p.focus.show_elapsed);
        self.pref_choices(cfg, r[5], "Stopwatch lap rows", None, &[("3 laps", 3), ("4 laps", 4), ("5 laps", 5)], |p| &mut p.focus.lap_rows);
        self.pref_toggle(cfg, r[6], "Show cumulative lap total", None, |p| &mut p.focus.show_lap_total);
    }

    fn prefs_water(&mut self, cfg: &mut Config) {
        self.section("Layout & units");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Water layout", None, &["Droplet + Chart", "Compact Gauge", "Chart Focus"], |p| &mut p.water.layout);
        self.pref_seg(cfg, r[1], "Display unit", None, &["Liters", "Milliliters", "Glasses"], |p| &mut p.water.unit);

        self.section("Data & chart");
        let r = self.card(&[ROW, ROW, ROW, ROW_SUB, ROW, ROW, ROW_SUB]);
        self.pref_toggle(cfg, r[0], "Show percentage status", None, |p| &mut p.water.show_status_pct);
        self.pref_toggle(cfg, r[1], "Show next reminder time", None, |p| &mut p.water.show_next_reminder);
        self.pref_toggle(cfg, r[2], "Show undo button", None, |p| &mut p.water.show_undo);
        self.pref_toggle(cfg, r[3], "Show quick +500 ml chip", Some("Add a quick half-litre sip button next to Drink"), |p| &mut p.water.show_quick_half);
        self.pref_toggle(cfg, r[4], "Show hourly axis labels", None, |p| &mut p.water.show_hour_labels);
        self.pref_toggle(cfg, r[5], "Show chart scale label", None, |p| &mut p.water.show_scale_label);
        self.pref_toggle(cfg, r[6], "Show goal pace line", Some("Draw a subtle target pace line across the hourly chart"), |p| &mut p.water.show_goal_pace);
    }

    fn prefs_shelf(&mut self, cfg: &mut Config) {
        self.section("Layout & actions");
        let r = self.card(&[ROW_SEG, ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Shelf layout", None, &["Strip", "Compact Grid", "List View"], |p| &mut p.shelf.layout);
        self.pref_seg(cfg, r[1], "Tile size", None, &["Compact", "Normal", "Large"], |p| &mut p.shelf.tile_size);
        self.pref_seg(cfg, r[2], "Click item action", None, &["Open file", "Show in folder", "Copy path"], |p| &mut p.shelf.click_action);

        self.section("Data & text");
        let r = self.card(&[ROW, ROW, ROW, ROW, ROW]);
        self.pref_toggle(cfg, r[0], "Show file thumbnails", None, |p| &mut p.shelf.show_thumbnails);
        self.pref_toggle(cfg, r[1], "Show file extensions", None, |p| &mut p.shelf.show_extensions);
        self.pref_toggle(cfg, r[2], "Show shelf item count", None, |p| &mut p.shelf.show_header_count);
        self.pref_toggle(cfg, r[3], "Show shelf Clear button", None, |p| &mut p.shelf.show_clear_btn);
        self.pref_toggle(cfg, r[4], "Show empty drop-zone hint", None, |p| &mut p.shelf.show_empty_hint);
    }

    fn prefs_clipboard(&mut self, cfg: &mut Config) {
        self.section("Layout & actions");
        let r = self.card(&[ROW_SEG, ROW_SEG, ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Clipboard layout", None, &["Cards", "Compact List", "Text Strip"], |p| &mut p.clipboard.layout);
        self.pref_seg(cfg, r[1], "Item filter", None, &["All", "Text only", "Images only"], |p| &mut p.clipboard.filter);
        self.pref_seg(cfg, r[2], "Click clip action", None, &["Copy only", "Copy & close"], |p| &mut p.clipboard.click_action);
        self.pref_choices(cfg, r[3], "Text preview length", None, &[("45 chars", 45), ("90 chars", 90), ("150 chars", 150)], |p| &mut p.clipboard.preview_chars);

        self.section("Data & text");
        let r = self.card(&[ROW_SUB, ROW, ROW, ROW, ROW]);
        self.pref_toggle(cfg, r[0], "Show type badge", Some("Show \"Text\" label on text items"), |p| &mut p.clipboard.show_type_label);
        self.pref_toggle(cfg, r[1], "Show image dimensions", None, |p| &mut p.clipboard.show_image_dims);
        self.pref_toggle(cfg, r[2], "Show active item dot", None, |p| &mut p.clipboard.show_active_dot);
        self.pref_toggle(cfg, r[3], "Show clipboard header", None, |p| &mut p.clipboard.show_header);
        self.pref_toggle(cfg, r[4], "Show clipboard Clear button", None, |p| &mut p.clipboard.show_clear_btn);
    }

    fn prefs_todo(&mut self, cfg: &mut Config) {
        self.section("Layout & sorting");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "To-do layout", None, &["Standard", "Compact", "Split Columns"], |p| &mut p.todo.layout);
        self.pref_seg(cfg, r[1], "Task sort order", None, &["Added order", "Due time first", "Undone first"], |p| &mut p.todo.sort_mode);

        self.section("Data & text");
        let r = self.card(&[ROW; 7]);
        self.pref_toggle(cfg, r[0], "Show colour tags", None, |p| &mut p.todo.show_color_tags);
        self.pref_toggle(cfg, r[1], "Show reminder chips", None, |p| &mut p.todo.show_due_chips);
        self.pref_toggle(cfg, r[2], "Highlight overdue tasks", None, |p| &mut p.todo.show_overdue_highlight);
        self.pref_toggle(cfg, r[3], "Show task progress count", None, |p| &mut p.todo.show_progress);
        self.pref_toggle(cfg, r[4], "Show Hide/Show done button", None, |p| &mut p.todo.show_done_toggle);
        self.pref_toggle(cfg, r[5], "Strikethrough done tasks", None, |p| &mut p.todo.strikethrough_done);
        self.pref_toggle(cfg, r[6], "Show quick-add bar", None, |p| &mut p.todo.show_add_bar);
    }

    fn prefs_calendar(&mut self, cfg: &mut Config) {
        self.section("Layout & rows");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Calendar layout", None, &["Month + Agenda", "Agenda Only", "Mirrored"], |p| &mut p.calendar.layout);
        self.pref_choices(cfg, r[1], "Agenda max rows", None, &[("4 rows", 4), ("6 rows", 6), ("8 rows", 8)], |p| &mut p.calendar.agenda_rows);

        self.section("Data & text");
        let r = self.card(&[ROW; 6]);
        self.pref_toggle(cfg, r[0], "Show calendar events", None, |p| &mut p.calendar.show_events);
        self.pref_toggle(cfg, r[1], "Show day tasks in agenda", None, |p| &mut p.calendar.show_tasks);
        self.pref_toggle(cfg, r[2], "Show completed tasks in agenda", None, |p| &mut p.calendar.show_done_tasks);
        self.pref_toggle(cfg, r[3], "Show event times", None, |p| &mut p.calendar.show_event_times);
        self.pref_toggle(cfg, r[4], "Dim weekend numbers", None, |p| &mut p.calendar.dim_weekends);
        self.pref_toggle(cfg, r[5], "Show agenda + Add button", None, |p| &mut p.calendar.show_add_btn);
    }

    fn prefs_stats(&mut self, cfg: &mut Config) {
        self.section("Layout & chart");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Stats layout", None, &["Summary + Chart", "Cards Only", "Chart Focus"], |p| &mut p.stats.layout);
        self.pref_seg(cfg, r[1], "Weekly chart metric", None, &["Focus min", "Water ml", "Tasks done"], |p| &mut p.stats.chart_metric);

        self.section("Data & text");
        let r = self.card(&[ROW; 6]);
        self.pref_toggle(cfg, r[0], "Show Focus summary", None, |p| &mut p.stats.show_focus_row);
        self.pref_toggle(cfg, r[1], "Show Water summary", None, |p| &mut p.stats.show_water_row);
        self.pref_toggle(cfg, r[2], "Show Tasks summary", None, |p| &mut p.stats.show_tasks_row);
        self.pref_toggle(cfg, r[3], "Show streak counts", None, |p| &mut p.stats.show_streaks);
        self.pref_toggle(cfg, r[4], "Show values above bars", None, |p| &mut p.stats.show_bar_values);
        self.pref_toggle(cfg, r[5], "Show water-goal droplets", None, |p| &mut p.stats.show_water_drops);
    }

    fn prefs_system(&mut self, cfg: &mut Config) {
        self.section("Layout & Bluetooth");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "System layout", None, &["Split", "Metrics Only", "Compact Bars"], |p| &mut p.system.layout);
        self.pref_choices(cfg, r[1], "Max Bluetooth devices", None, &[("2 devices", 2), ("4 devices", 4), ("6 devices", 6)], |p| &mut p.system.bt_max_devices);

        self.section("Telemetry & text");
        let r = self.card(&[ROW, ROW, ROW_SUB, ROW, ROW, ROW, ROW, ROW, ROW_SUB]);
        self.pref_toggle(cfg, r[0], "Show CPU usage", None, |p| &mut p.system.show_cpu);
        self.pref_toggle(cfg, r[1], "Show Memory usage", None, |p| &mut p.system.show_ram);
        self.pref_toggle(cfg, r[2], "Show exact RAM GB", Some("Show used / total GB alongside percentage"), |p| &mut p.system.ram_exact_gb);
        self.pref_toggle(cfg, r[3], "Show disk free space", None, |p| &mut p.system.show_disk);
        self.pref_toggle(cfg, r[4], "Show system uptime", None, |p| &mut p.system.show_uptime);
        self.pref_toggle(cfg, r[5], "Show battery card", None, |p| &mut p.system.show_battery);
        self.pref_toggle(cfg, r[6], "Show Bluetooth devices", None, |p| &mut p.system.show_bluetooth);
        self.pref_toggle(cfg, r[7], "Only battery-reporting devices", None, |p| &mut p.system.bt_battery_only);
        self.pref_toggle(cfg, r[8], "Highlight high usage alerts", Some("Tint CPU, RAM or low battery in amber/red"), |p| &mut p.system.alert_colors);
    }

    fn prefs_mixer(&mut self, cfg: &mut Config) {
        self.section("Layout & capacity");
        let r = self.card(&[ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Mixer layout", None, &["Compact Rows", "Slider Cards", "2-Column Grid"], |p| &mut p.mixer.layout);
        self.pref_choices(cfg, r[1], "Max visible sessions", None, &[("3 rows", 3), ("5 rows", 5), ("7 rows", 7)], |p| &mut p.mixer.max_apps);

        self.section("Data & controls");
        let r = self.card(&[ROW; 5]);
        self.pref_toggle(cfg, r[0], "Show Master volume row", None, |p| &mut p.mixer.show_master);
        self.pref_toggle(cfg, r[1], "Show output device name", None, |p| &mut p.mixer.show_device_name);
        self.pref_toggle(cfg, r[2], "Show volume percentages", None, |p| &mut p.mixer.show_pct);
        self.pref_toggle(cfg, r[3], "Show mute buttons", None, |p| &mut p.mixer.show_mute_btn);
        self.pref_toggle(cfg, r[4], "Hide muted app sessions", None, |p| &mut p.mixer.hide_muted);
    }

    fn prefs_notes(&mut self, cfg: &mut Config) {
        self.section("Layout & interaction");
        let r = self.card(&[ROW_SEG, ROW_SEG, ROW_SEG]);
        self.pref_seg(cfg, r[0], "Notes layout", None, &["Input + List", "List Only", "2-Column Cards"], |p| &mut p.notes.layout);
        self.pref_choices(cfg, r[1], "Max visible notes", None, &[("3 notes", 3), ("4 notes", 4), ("6 notes", 6)], |p| &mut p.notes.max_notes);
        self.pref_seg(cfg, r[2], "Click note action", None, &["Copy text", "Inline edit"], |p| &mut p.notes.click_action);

        self.section("Data & text");
        let r = self.card(&[ROW; 3]);
        self.pref_toggle(cfg, r[0], "Show Paste button", None, |p| &mut p.notes.show_paste_btn);
        self.pref_toggle(cfg, r[1], "Show relative timestamps", None, |p| &mut p.notes.show_timestamps);
        self.pref_toggle(cfg, r[2], "Show delete only on hover", None, |p| &mut p.notes.delete_on_hover_only);
    }

    fn prefs_clock(&mut self, cfg: &mut Config) {
        self.section("Layout");
        let r = self.card(&[ROW_SEG]);
        self.pref_seg(cfg, r[0], "Clock layout", None, &["Local + World", "Large Local", "World Grid"], |p| &mut p.clock.layout);

        self.section("Local & world clock text");
        let r = self.card(&[ROW; 7]);
        self.pref_toggle(cfg, r[0], "Show seconds", None, |p| &mut p.clock.show_seconds);
        self.pref_toggle(cfg, r[1], "Show date", None, |p| &mut p.clock.show_date);
        self.pref_toggle(cfg, r[2], "Show weekday", None, |p| &mut p.clock.show_weekday);
        self.pref_toggle(cfg, r[3], "Show local UTC offset", None, |p| &mut p.clock.show_tz_label);
        self.pref_toggle(cfg, r[4], "Show world offset badges", None, |p| &mut p.clock.show_offset);
        self.pref_toggle(cfg, r[5], "Show day difference (+1d/-1d)", None, |p| &mut p.clock.show_day_diff);
        self.pref_toggle(cfg, r[6], "Show + Add timezone button", None, |p| &mut p.clock.show_add_btn);
    }
}
