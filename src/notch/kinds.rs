//! The notch's pages, overlays, alerts and click targets.

use chrono::NaiveDate;

use crate::pomodoro::Phase;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Page {
    Music,
    Timer,
    Water,
    Shelf,
    Clipboard,
    Todo,
    Calendar,
    Stats,
    System,
    Mixer,
    Notes,
    Clock,
    /// Temporary page; not part of the configurable permanent pages in ALL.
    Updates,
}

impl Page {
    pub const ALL: [Page; 12] = [
        Page::Music,
        Page::Timer,
        Page::Water,
        Page::Shelf,
        Page::Clipboard,
        Page::Todo,
        Page::Calendar,
        Page::Stats,
        Page::System,
        Page::Mixer,
        Page::Notes,
        Page::Clock,
    ];
    /// Stable name used in settings.
    pub fn key(self) -> &'static str {
        match self {
            Page::Music => "music",
            Page::Timer => "focus",
            Page::Water => "water",
            Page::Shelf => "shelf",
            Page::Clipboard => "clipboard",
            Page::Todo => "todo",
            Page::Calendar => "calendar",
            Page::Stats => "stats",
            Page::System => "system",
            Page::Mixer => "mixer",
            Page::Notes => "notes",
            Page::Clock => "clock",
            Page::Updates => "updates",
        }
    }

    pub fn icon(self) -> char {
        use crate::gfx::icon;
        match self {
            Page::Music => icon::MUSIC,
            Page::Timer => icon::TIMER,
            Page::Water => '\u{E81E}',
            Page::Shelf => icon::FOLDER,
            Page::Clipboard => icon::CLIPBOARD,
            Page::Todo => icon::CHECK,
            Page::Calendar => icon::CALENDAR,
            Page::Stats => icon::CHART,
            Page::System => '\u{E9D9}',
            Page::Mixer => '\u{E767}',
            Page::Notes => '\u{E70B}',
            Page::Clock => '\u{E823}',
            Page::Updates => '\u{E895}',
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Page::Music => "Music",
            Page::Timer => "Focus",
            Page::Water => "Water",
            Page::Shelf => "Shelf",
            Page::Clipboard => "Clipboard",
            Page::Todo => "To-do",
            Page::Calendar => "Calendar",
            Page::Stats => "Stats",
            Page::System => "System",
            Page::Mixer => "Mixer",
            Page::Notes => "Notes",
            Page::Clock => "Clock",
            Page::Updates => "Updates",
        }
    }
    /// Expanded size in DIPs.
    pub fn size(self, lyrics_view: bool) -> (f32, f32) {
        match self {
            Page::Music if lyrics_view => (680.0, 214.0),
            Page::Music => (580.0, 190.0),
            Page::Timer => (560.0, 212.0),
            Page::Water => (600.0, 204.0),
            Page::Shelf | Page::Clipboard => (620.0, 200.0),
            Page::Todo => (600.0, 250.0),
            Page::Calendar => (640.0, 268.0),
            Page::Stats => (600.0, 226.0),
            Page::System => (620.0, 224.0),
            Page::Mixer => (600.0, 224.0),
            Page::Notes => (600.0, 234.0),
            Page::Clock => (600.0, 214.0),
            Page::Updates => (600.0, 236.0),
        }
    }

    /// Expanded size in DIPs when anchored vertically to the left or right screen edge.
    pub fn vertical_size(self, lyrics_view: bool) -> (f32, f32) {
        match self {
            Page::Music if lyrics_view => (340.0, 420.0),
            Page::Music => (320.0, 340.0),
            Page::Timer => (310.0, 330.0),
            Page::Water => (310.0, 320.0),
            Page::Shelf | Page::Clipboard => (320.0, 360.0),
            Page::Todo => (320.0, 390.0),
            Page::Calendar => (340.0, 410.0),
            Page::Stats => (320.0, 360.0),
            Page::System | Page::Mixer | Page::Notes => (320.0, 380.0),
            Page::Clock | Page::Updates => (310.0, 340.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hud {
    Volume { level: f32, muted: bool },
    Brightness(u8),
    Caps(bool),
    Language { short: String, name: String },
    Battery { percent: u8, charging: bool },
    Wifi { connected: bool, name: String },
    Headphones { name: String, connected: bool },
    /// Something new reached the clipboard history: its first line, or an image's size.
    Clipboard { image: bool, preview: String },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlertKind {
    Todo(u64),
    Water,
    Pomodoro(Phase),
    /// The plain countdown on the Focus tab finished.
    Timer,
    /// A calendar event starts soon (its occurrence id).
    Event(u64),
    LowBattery(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hit {
    UpdateAction,
    DebugUpdateNext,
    DebugUpdateClose,
    UpdateNotes,
    Body,
    PageDot(Page),
    Pin,
    Settings,
    Prev,
    PlayPause,
    MusicArt,
    Next,
    Seek,
    /// Cycles to the next open player.
    Source,
    LyricsToggle,
    Volume,
    VolumeBar,
    LyricLine(u64),
    /// Lyrics shift: show lines earlier or later than the song says.
    LyricsEarlier,
    LyricsLater,
    LyricsRetry,
    /// The lyrics on show are wrong for this song: never offer them again, and look for others.
    LyricsWrong,
    /// Keep the lyrics on show for this song through later lookups, or stop keeping them.
    LyricsKeep,
    /// Cycles what the lyrics panel shows under each line: nothing, romaji, a translation.
    LyricsAlt,
    /// Swaps the lyrics panel for the list of songs played lately.
    RecentToggle,
    /// A song in that list; clicking copies its name.
    Recent(usize),
    FocusMode(u8),
    TimerPreset(u8),
    TimerStep(i8),
    TimerToggle,
    TimerReset,
    WatchToggle,
    WatchLap,
    WatchReset,
    PomoToggle,
    PomoReset,
    PomoSkip,
    PomoPhase(u8),
    Drink,
    DrinkHalf,
    WaterUndo,
    ShelfItem(usize),
    ClipItem(usize),
    ClipClear,
    ShelfSelect,
    ShelfClear,
    ShelfRemove,
    TodoCheck(u64),
    /// The whole task row, under its controls, so moving between them keeps them visible.
    TodoRow(u64),
    TodoTitle(u64),
    TodoColor(u64),
    TodoDue(u64),
    TodoDelete(u64),
    TodoAdd,
    TodoField,
    NewColor,
    DueChip(u8),
    DueStep(i8),
    DueClear,
    DueEnable,
    DueTime,
    TodoCalendar,
    TodoAll,
    TodoDayStep(i8),
    ShowDone,
    CalPrev,
    CalNext,
    CalToday,
    CalDay(NaiveDate),
    CalAdd,
    MixerVol(usize),
    MixerMute(usize),
    NoteAdd,
    NoteField,
    NoteCopy(u64),
    NoteDelete(u64),
    NotePaste,
    ClockAdd,
    ClockPreset(usize),
    ClockDelete(usize),
    ClockCopy(usize),
    AlertPrimary,
    AlertSecondary,
    AlertClose,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EditTarget {
    NewTask,
    Rename(u64),
    ReminderTime,
    NewNote,
    EditNote(u64),
}

#[derive(Clone, Debug)]
pub struct TaskDraft {
    pub field: TextField,
    pub day: Option<NaiveDate>,
    pub due: Option<i64>,
    pub color: usize,
}

#[derive(Clone, Debug)]
pub struct TextField {
    pub target: EditTarget,
    pub text: String,
    pub caret: usize,
}
