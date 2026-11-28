//! Background threads (WinRT callbacks, HTTP) hand results to the UI thread through this channel.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_EVENT: u32 = WM_APP + 1;
pub const WM_APP_TRAY: u32 = WM_APP + 2;
pub const WM_APP_CAPS: u32 = WM_APP + 3;
pub const WM_APP_LANG: u32 = WM_APP + 4;
pub const WM_APP_FOREGROUND: u32 = WM_APP + 5;
/// Sent by a second launch of the exe: the running copy opens Settings.
pub const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 6;
/// One per vertical blank while the notch animates (see ticker.rs).
pub const WM_APP_FRAME: u32 = WM_APP + 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaKind { #[default] Unknown, Music, Video }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaInfo {
    pub kind: MediaKind,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// What else the player says about the track, to tell songs from podcasts, ads and videos
    /// (see `song_gate`); empty or 0 when it says nothing.
    pub album_artist: String,
    pub track_number: u32,
    pub track_count: u32,
    pub genres: Vec<String>,
    pub subtitle: String,
    pub app_id: String,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    /// How many players have a media session open; above one, the Music page offers a toggle.
    pub sources: usize,
}

impl MediaInfo {
    pub fn track_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.title.hash(&mut h);
        self.artist.hash(&mut h);
        h.finish()
    }
}

#[derive(Debug)]
pub enum Event {
    SoundImported { result: Result<crate::sound::CustomSound, String>, replacement: Option<String> },
    SoundMessage(String),
    Media(Option<MediaInfo>),
    Artwork { key: u64, art: Option<crate::gfx::ArtPixels> },
    Lyrics { key: u64, generation: u64, outcome: crate::lyrics::Outcome },
    Volume { level: f32, muted: bool },
    AudioDeviceChanged,
    Network { connected: bool, name: String },
    Bluetooth { name: String, connected: bool },
    Update(crate::update::Status),
    /// The player picked with the Music page switch, to be remembered.
    PlayerPicked(String),
    /// The wallpaper behind the glass, read on a worker thread.
    Wallpaper { signature: String, pixels: crate::glass::backdrop::Pixels },
    /// Calendar link refreshed: new events, or an error that keeps the old ones.
    Calendar { events: Option<Vec<crate::ical::CalEvent>>, error: Option<String> },
}

static SENDER: OnceLock<Mutex<Sender<Event>>> = OnceLock::new();
static TARGET: AtomicIsize = AtomicIsize::new(0);

pub fn init() -> Receiver<Event> {
    let (tx, rx) = channel();
    let _ = SENDER.set(Mutex::new(tx));
    rx
}

pub fn set_target(hwnd: HWND) {
    TARGET.store(hwnd.0 as isize, Ordering::SeqCst);
}

pub fn target() -> HWND {
    HWND(TARGET.load(Ordering::SeqCst) as *mut _)
}

pub fn post(ev: Event) {
    if let Some(tx) = SENDER.get() {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(ev);
        }
    }
    wake(WM_APP_EVENT);
}

pub fn wake(msg: u32) {
    let hwnd = target();
    if !hwnd.0.is_null() {
        unsafe {
            let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
        }
    }
}
