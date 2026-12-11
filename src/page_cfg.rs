//! Per-page layout, data visibility, text formatting, and interaction settings
//! for all 12 notch pages, plus Minimal / Balanced / Detailed presets.

use serde::{Deserialize, Serialize};

use crate::notch::Page;

pub const PRESET_LABELS: [&str; 3] = ["Minimal", "Balanced", "Detailed"];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PagePrefs {
    pub music: MusicPageCfg,
    pub focus: FocusPageCfg,
    pub water: WaterPageCfg,
    pub shelf: ShelfPageCfg,
    pub clipboard: ClipboardPageCfg,
    pub todo: TodoPageCfg,
    pub calendar: CalendarPageCfg,
    pub stats: StatsPageCfg,
    pub system: SystemPageCfg,
    pub mixer: MixerPageCfg,
    pub notes: NotesPageCfg,
    pub clock: ClockPageCfg,
}

impl PagePrefs {
    pub fn sanitize(&mut self) {
        self.music.sanitize();
        self.focus.sanitize();
        self.water.sanitize();
        self.shelf.sanitize();
        self.clipboard.sanitize();
        self.todo.sanitize();
        self.calendar.sanitize();
        self.stats.sanitize();
        self.system.sanitize();
        self.mixer.sanitize();
        self.notes.sanitize();
        self.clock.sanitize();
    }

    pub fn reset(&mut self, page: Page) {
        match page {
            Page::Music => self.music = MusicPageCfg::default(),
            Page::Timer => self.focus = FocusPageCfg::default(),
            Page::Water => self.water = WaterPageCfg::default(),
            Page::Shelf => self.shelf = ShelfPageCfg::default(),
            Page::Clipboard => self.clipboard = ClipboardPageCfg::default(),
            Page::Todo => self.todo = TodoPageCfg::default(),
            Page::Calendar => self.calendar = CalendarPageCfg::default(),
            Page::Stats => self.stats = StatsPageCfg::default(),
            Page::System => self.system = SystemPageCfg::default(),
            Page::Mixer => self.mixer = MixerPageCfg::default(),
            Page::Notes => self.notes = NotesPageCfg::default(),
            Page::Clock => self.clock = ClockPageCfg::default(),
            Page::Updates => {}
        }
    }

    /// Applies Minimal (0), Balanced (1, default), or Detailed (2) preset to one page.
    pub fn apply_preset(&mut self, page: Page, preset: usize) {
        self.reset(page);
        match (page, preset) {
            (_, 1) => {}
            (Page::Music, 0) => {
                self.music.layout = 2; // Minimal (No Art)
                self.music.show_source = false;
                self.music.show_timestamps = false;
                self.music.show_recent_btn = false;
                self.music.show_visualizer = false;
                self.music.progress_style = 0;
            }
            (Page::Music, 2) => {
                self.music.show_visualizer = true;
                self.music.art_spin = true;
                self.music.art_style = 2;
                self.music.progress_style = 1;
            }
            (Page::Timer, 0) => {
                self.focus.layout = 3; // Zen Ring
                self.focus.show_mode_tabs = false;
                self.focus.show_session_dots = false;
                self.focus.show_timer_eta = false;
            }
            (Page::Timer, 2) => {
                self.focus.lap_rows = 5;
                self.focus.show_lap_total = true;
                self.focus.show_timer_eta = true;
                self.focus.show_session_dots = true;
            }
            (Page::Water, 0) => {
                self.water.layout = 1; // Compact Gauge
                self.water.show_next_reminder = false;
                self.water.show_undo = false;
            }
            (Page::Water, 2) => {
                self.water.show_quick_half = true;
                self.water.show_goal_pace = true;
                self.water.show_hour_labels = true;
                self.water.show_scale_label = true;
            }
            (Page::Shelf, 0) => {
                self.shelf.layout = 2; // List View
                self.shelf.show_header_count = false;
                self.shelf.show_empty_hint = false;
            }
            (Page::Shelf, 2) => {
                self.shelf.layout = 1; // Compact Grid
                self.shelf.show_extensions = true;
                self.shelf.show_thumbnails = true;
            }
            (Page::Clipboard, 0) => {
                self.clipboard.layout = 1; // Compact List
                self.clipboard.show_header = false;
                self.clipboard.show_type_label = false;
                self.clipboard.show_image_dims = false;
            }
            (Page::Clipboard, 2) => {
                self.clipboard.preview_chars = 150;
                self.clipboard.show_type_label = true;
                self.clipboard.show_image_dims = true;
            }
            (Page::Todo, 0) => {
                self.todo.layout = 1; // Compact Dense
                self.todo.show_progress = false;
                self.todo.show_color_tags = false;
            }
            (Page::Todo, 2) => {
                self.todo.layout = 2; // Split Columns
                self.todo.sort_mode = 1;
                self.todo.show_due_chips = true;
            }
            (Page::Calendar, 0) => {
                self.calendar.layout = 1; // Agenda Only
                self.calendar.show_add_btn = false;
            }
            (Page::Calendar, 2) => {
                self.calendar.agenda_rows = 8;
                self.calendar.show_done_tasks = true;
            }
            (Page::Stats, 0) => {
                self.stats.layout = 1; // Summary Cards Only
                self.stats.show_streaks = false;
            }
            (Page::Stats, 2) => {
                self.stats.show_streaks = true;
                self.stats.show_bar_values = true;
                self.stats.show_water_drops = true;
            }
            (Page::System, 0) => {
                self.system.layout = 2; // Compact Bars
                self.system.show_disk = false;
                self.system.show_uptime = false;
                self.system.show_bluetooth = false;
            }
            (Page::System, 2) => {
                self.system.bt_max_devices = 6;
                self.system.alert_colors = true;
                self.system.ram_exact_gb = true;
            }
            (Page::Mixer, 0) => {
                self.mixer.max_apps = 3;
                self.mixer.show_device_name = false;
                self.mixer.show_pct = false;
                self.mixer.hide_muted = true;
            }
            (Page::Mixer, 2) => {
                self.mixer.layout = 1; // Slider Cards
                self.mixer.max_apps = 7;
                self.mixer.show_pct = true;
            }
            (Page::Notes, 0) => {
                self.notes.layout = 1; // List Only
                self.notes.show_paste_btn = false;
                self.notes.delete_on_hover_only = true;
            }
            (Page::Notes, 2) => {
                self.notes.layout = 2; // 2-Column Cards
                self.notes.max_notes = 6;
                self.notes.show_timestamps = true;
            }
            (Page::Clock, 0) => {
                self.clock.layout = 1; // Large Local Clock
                self.clock.show_seconds = false;
            }
            (Page::Clock, 2) => {
                self.clock.layout = 2; // World Grid
                self.clock.show_seconds = true;
                self.clock.show_tz_label = true;
                self.clock.show_day_diff = true;
            }
            _ => {}
        }
    }

    pub fn reset_all(&mut self) {
        *self = Self::default();
    }
}

// ------------------------------------------------------------------ 1. Music

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicPageCfg {
    /// 0 Classic (Art Left), 1 Mirrored (Art Right), 2 Minimal (No Art), 3 Lyrics Focus
    pub layout: usize,
    /// 0 Rounded, 1 Square, 2 Circle (Disc)
    pub art_style: usize,
    pub art_spin: bool,
    pub show_art_glow: bool,
    /// 0 Play/Pause, 1 Open Media App, 2 Toggle Lyrics
    pub art_click: usize,
    pub show_artist: bool,
    pub show_source: bool,
    pub show_timestamps: bool,
    /// 0 Thin, 1 Thick, 2 Hidden
    pub progress_style: usize,
    pub show_volume: bool,
    pub show_recent_btn: bool,
    pub show_lyrics_btn: bool,
    pub show_visualizer: bool,
    /// 0 Small, 1 Medium, 2 Large
    pub lyrics_size: usize,
    /// 0 Left, 1 Center
    pub lyrics_align: usize,
}

impl Default for MusicPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            art_style: 0,
            art_spin: false,
            show_art_glow: true,
            art_click: 0,
            show_artist: true,
            show_source: true,
            show_timestamps: true,
            progress_style: 0,
            show_volume: true,
            show_recent_btn: true,
            show_lyrics_btn: true,
            show_visualizer: false,
            lyrics_size: 1,
            lyrics_align: 0,
        }
    }
}

impl MusicPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(3);
        self.art_style = self.art_style.min(2);
        self.art_click = self.art_click.min(2);
        self.progress_style = self.progress_style.min(2);
        self.lyrics_size = self.lyrics_size.min(2);
        self.lyrics_align = self.lyrics_align.min(1);
    }
}

// ------------------------------------------------------------------ 2. Focus

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FocusPageCfg {
    /// 0 Ring Left, 1 Ring Right, 2 Compact Bar, 3 Zen Ring
    pub layout: usize,
    /// 0 Thin, 1 Normal, 2 Bold
    pub ring_thickness: usize,
    pub show_mode_tabs: bool,
    pub show_phase_label: bool,
    pub show_session_dots: bool,
    pub show_timer_eta: bool,
    pub show_elapsed: bool,
    /// 3, 4, or 5
    pub lap_rows: usize,
    pub show_lap_total: bool,
}

impl Default for FocusPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            ring_thickness: 1,
            show_mode_tabs: true,
            show_phase_label: true,
            show_session_dots: true,
            show_timer_eta: true,
            show_elapsed: false,
            lap_rows: 3,
            show_lap_total: true,
        }
    }
}

impl FocusPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(3);
        self.ring_thickness = self.ring_thickness.min(2);
        self.lap_rows = self.lap_rows.clamp(3, 5);
    }
}

// ------------------------------------------------------------------ 3. Water

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaterPageCfg {
    /// 0 Droplet + Chart, 1 Compact Gauge, 2 Chart Focus
    pub layout: usize,
    /// 0 Liters, 1 Milliliters, 2 Glasses
    pub unit: usize,
    pub show_status_pct: bool,
    pub show_next_reminder: bool,
    pub show_undo: bool,
    pub show_quick_half: bool,
    pub show_hour_labels: bool,
    pub show_scale_label: bool,
    pub show_goal_pace: bool,
}

impl Default for WaterPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            unit: 0,
            show_status_pct: true,
            show_next_reminder: true,
            show_undo: true,
            show_quick_half: false,
            show_hour_labels: true,
            show_scale_label: true,
            show_goal_pace: false,
        }
    }
}

impl WaterPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        self.unit = self.unit.min(2);
    }
}

// ------------------------------------------------------------------ 4. Shelf

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShelfPageCfg {
    /// 0 Horizontal Strip, 1 Compact Grid, 2 List View
    pub layout: usize,
    /// 0 Compact, 1 Normal, 2 Large
    pub tile_size: usize,
    /// 0 Open File, 1 Reveal in Explorer, 2 Copy Path
    pub click_action: usize,
    pub show_thumbnails: bool,
    pub show_extensions: bool,
    pub show_header_count: bool,
    pub show_clear_btn: bool,
    pub show_empty_hint: bool,
}

impl Default for ShelfPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            tile_size: 1,
            click_action: 0,
            show_thumbnails: true,
            show_extensions: true,
            show_header_count: true,
            show_clear_btn: true,
            show_empty_hint: true,
        }
    }
}

impl ShelfPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        self.tile_size = self.tile_size.min(2);
        self.click_action = self.click_action.min(2);
    }
}

// ------------------------------------------------------------------ 5. Clipboard

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardPageCfg {
    /// 0 Horizontal Cards, 1 Compact List, 2 Text-Only Strip
    pub layout: usize,
    /// 0 All, 1 Text Only, 2 Images Only
    pub filter: usize,
    /// 0 Copy Only, 1 Copy & Close Notch
    pub click_action: usize,
    /// 45, 90, or 150
    pub preview_chars: usize,
    pub show_type_label: bool,
    pub show_image_dims: bool,
    pub show_active_dot: bool,
    pub show_header: bool,
    pub show_clear_btn: bool,
}

impl Default for ClipboardPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            filter: 0,
            click_action: 0,
            preview_chars: 90,
            show_type_label: true,
            show_image_dims: true,
            show_active_dot: true,
            show_header: true,
            show_clear_btn: true,
        }
    }
}

impl ClipboardPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        self.filter = self.filter.min(2);
        self.click_action = self.click_action.min(1);
        if !matches!(self.preview_chars, 45 | 90 | 150) {
            self.preview_chars = 90;
        }
    }
}

// ------------------------------------------------------------------ 6. Todo

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TodoPageCfg {
    /// 0 Standard List, 1 Compact Dense, 2 Split Columns
    pub layout: usize,
    /// 0 Added Order, 1 Due Time First, 2 Undone First
    pub sort_mode: usize,
    pub show_color_tags: bool,
    pub show_due_chips: bool,
    pub show_overdue_highlight: bool,
    pub show_progress: bool,
    pub show_done_toggle: bool,
    pub strikethrough_done: bool,
    pub show_add_bar: bool,
}

impl Default for TodoPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            sort_mode: 0,
            show_color_tags: true,
            show_due_chips: true,
            show_overdue_highlight: true,
            show_progress: true,
            show_done_toggle: true,
            strikethrough_done: true,
            show_add_bar: true,
        }
    }
}

impl TodoPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        self.sort_mode = self.sort_mode.min(2);
    }
}

// ------------------------------------------------------------------ 7. Calendar

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarPageCfg {
    /// 0 Month + Agenda, 1 Agenda Only, 2 Mirrored (Agenda Left)
    pub layout: usize,
    pub show_events: bool,
    pub show_tasks: bool,
    pub show_done_tasks: bool,
    pub show_event_times: bool,
    pub dim_weekends: bool,
    pub show_add_btn: bool,
    /// 4, 6, or 8
    pub agenda_rows: usize,
}

impl Default for CalendarPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            show_events: true,
            show_tasks: true,
            show_done_tasks: true,
            show_event_times: true,
            dim_weekends: true,
            show_add_btn: true,
            agenda_rows: 6,
        }
    }
}

impl CalendarPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        if !matches!(self.agenda_rows, 4 | 6 | 8) {
            self.agenda_rows = 6;
        }
    }
}

// ------------------------------------------------------------------ 8. Stats

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsPageCfg {
    /// 0 Summary + Weekly Chart, 1 Summary Cards Only, 2 Chart Focus
    pub layout: usize,
    /// 0 Focus Minutes, 1 Water (ml), 2 Tasks Done
    pub chart_metric: usize,
    pub show_focus_row: bool,
    pub show_water_row: bool,
    pub show_tasks_row: bool,
    pub show_streaks: bool,
    pub show_bar_values: bool,
    pub show_water_drops: bool,
}

impl Default for StatsPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            chart_metric: 0,
            show_focus_row: true,
            show_water_row: true,
            show_tasks_row: true,
            show_streaks: true,
            show_bar_values: true,
            show_water_drops: true,
        }
    }
}

impl StatsPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        self.chart_metric = self.chart_metric.min(2);
    }
}

// ------------------------------------------------------------------ 9. System

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemPageCfg {
    /// 0 Split (Metrics + Devices), 1 Metrics Only, 2 Compact Bars
    pub layout: usize,
    pub show_cpu: bool,
    pub show_ram: bool,
    pub show_disk: bool,
    pub show_uptime: bool,
    pub ram_exact_gb: bool,
    pub show_battery: bool,
    pub show_bluetooth: bool,
    pub bt_battery_only: bool,
    /// 2, 4, or 6
    pub bt_max_devices: usize,
    pub alert_colors: bool,
}

impl Default for SystemPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            show_cpu: true,
            show_ram: true,
            show_disk: true,
            show_uptime: true,
            ram_exact_gb: true,
            show_battery: true,
            show_bluetooth: true,
            bt_battery_only: false,
            bt_max_devices: 4,
            alert_colors: true,
        }
    }
}

impl SystemPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        if !matches!(self.bt_max_devices, 2 | 4 | 6) {
            self.bt_max_devices = 4;
        }
    }
}

// ------------------------------------------------------------------ 10. Mixer

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MixerPageCfg {
    /// 0 Compact Rows, 1 Slider Cards, 2 2-Column Grid
    pub layout: usize,
    /// 3, 5, or 7
    pub max_apps: usize,
    pub show_master: bool,
    pub show_device_name: bool,
    pub show_pct: bool,
    pub show_mute_btn: bool,
    pub hide_muted: bool,
}

impl Default for MixerPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            max_apps: 5,
            show_master: true,
            show_device_name: true,
            show_pct: true,
            show_mute_btn: true,
            hide_muted: false,
        }
    }
}

impl MixerPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        if !matches!(self.max_apps, 3 | 5 | 7) {
            self.max_apps = 5;
        }
    }
}

// ------------------------------------------------------------------ 11. Notes

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotesPageCfg {
    /// 0 Input Top + List, 1 List Only, 2 2-Column Cards
    pub layout: usize,
    /// 3, 4, or 6
    pub max_notes: usize,
    pub show_paste_btn: bool,
    pub show_timestamps: bool,
    pub delete_on_hover_only: bool,
    /// 0 Copy to Clipboard, 1 Inline Edit
    pub click_action: usize,
}

impl Default for NotesPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            max_notes: 4,
            show_paste_btn: true,
            show_timestamps: false,
            delete_on_hover_only: false,
            click_action: 0,
        }
    }
}

impl NotesPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
        self.click_action = self.click_action.min(1);
        if !matches!(self.max_notes, 3 | 4 | 6) {
            self.max_notes = 4;
        }
    }
}

// ------------------------------------------------------------------ 12. Clock

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockPageCfg {
    /// 0 Local Left + World Right, 1 Large Local Clock, 2 World Grid
    pub layout: usize,
    pub show_seconds: bool,
    pub show_date: bool,
    pub show_weekday: bool,
    pub show_tz_label: bool,
    pub show_offset: bool,
    pub show_day_diff: bool,
    pub show_add_btn: bool,
}

impl Default for ClockPageCfg {
    fn default() -> Self {
        Self {
            layout: 0,
            show_seconds: true,
            show_date: true,
            show_weekday: true,
            show_tz_label: false,
            show_offset: true,
            show_day_diff: true,
            show_add_btn: true,
        }
    }
}

impl ClockPageCfg {
    pub fn sanitize(&mut self) {
        self.layout = self.layout.min(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_page_prefs_keeps_true_defaults() {
        let prefs: PagePrefs = serde_json::from_str(r#"{"music":{"layout":2},"todo":{"sort_mode":1}}"#).unwrap();
        assert_eq!(prefs.music.layout, 2);
        assert!(prefs.music.show_artist);
        assert!(prefs.music.show_art_glow);
        assert_eq!(prefs.todo.sort_mode, 1);
        assert!(prefs.todo.show_due_chips);
        assert!(prefs.clock.show_seconds);
    }

    #[test]
    fn sanitize_clamps_out_of_range_page_prefs() {
        let mut prefs = PagePrefs::default();
        prefs.music.layout = 99;
        prefs.focus.lap_rows = 99;
        prefs.clipboard.preview_chars = 77;
        prefs.calendar.agenda_rows = 2;
        prefs.system.bt_max_devices = 11;
        prefs.mixer.max_apps = 12;
        prefs.notes.max_notes = 99;
        prefs.sanitize();
        assert_eq!(prefs.music.layout, 3);
        assert_eq!(prefs.focus.lap_rows, 5);
        assert_eq!(prefs.clipboard.preview_chars, 90);
        assert_eq!(prefs.calendar.agenda_rows, 6);
        assert_eq!(prefs.system.bt_max_devices, 4);
        assert_eq!(prefs.mixer.max_apps, 5);
        assert_eq!(prefs.notes.max_notes, 4);
    }

    #[test]
    fn presets_and_reset_work() {
        let mut prefs = PagePrefs::default();
        prefs.apply_preset(Page::Clock, 0);
        assert_eq!(prefs.clock.layout, 1);
        assert!(!prefs.clock.show_seconds);
        prefs.reset(Page::Clock);
        assert_eq!(prefs.clock, ClockPageCfg::default());
    }
}
