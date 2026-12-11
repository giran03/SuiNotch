//! Settings search: an index of every setting by the page it lives on, matched against what is typed.
//! A test keeps the labels here in step with the ones the pages draw.

use super::{ABOUT_PAGE, CATEGORIES, CHANGELOG_PAGE, CUSTOMIZE_PAGE, DIAG_PAGE, SOUNDS_PAGE};
use crate::notch::Page;

pub(super) struct Entry {
    pub page: usize,
    pub sub_page: Option<Page>,
    pub label: &'static str,
    /// Words people may look for that the label doesn't contain.
    pub keywords: &'static str,
}

const fn e(page: usize, label: &'static str, keywords: &'static str) -> Entry {
    Entry { page, sub_page: None, label, keywords }
}

const fn ep(sub_page: Page, label: &'static str, keywords: &'static str) -> Entry {
    Entry { page: CUSTOMIZE_PAGE, sub_page: Some(sub_page), label, keywords }
}

pub(super) const INDEX: &[Entry] = &[
    e(SOUNDS_PAGE, "Sound volume", "audio loudness mute"),
    e(SOUNDS_PAGE, "Import sound", "custom upload wav mp3 ogg file ringtone"),
    e(SOUNDS_PAGE, "Repeat timer sound", "alarm loop ringing"),
    e(SOUNDS_PAGE, "Pause between rings", "alarm interval gap"),
    e(SOUNDS_PAGE, "Stop ringing after", "alarm maximum duration"),
    e(SOUNDS_PAGE, "Gradual volume", "alarm fade increase"),
    e(SOUNDS_PAGE, "Restore sound defaults", "reset assignments presets"),
    e(0, "Start with Windows", "startup boot login launch autostart"),
    e(CUSTOMIZE_PAGE, "Music", "page tab notch show hide"),
    e(CUSTOMIZE_PAGE, "Focus", "page tab notch show hide pomodoro"),
    e(CUSTOMIZE_PAGE, "Water", "page tab notch show hide"),
    e(CUSTOMIZE_PAGE, "Shelf", "page tab notch show hide files"),
    e(CUSTOMIZE_PAGE, "Clipboard", "page tab notch show hide history"),
    e(CUSTOMIZE_PAGE, "To-do", "page tab notch show hide tasks"),
    e(CUSTOMIZE_PAGE, "Calendar", "page tab notch show hide"),
    e(CUSTOMIZE_PAGE, "Stats", "page tab notch show hide streaks"),
    e(CUSTOMIZE_PAGE, "System", "page tab notch show hide cpu ram battery bluetooth"),
    e(CUSTOMIZE_PAGE, "Mixer", "page tab notch show hide audio volume apps"),
    e(CUSTOMIZE_PAGE, "Notes", "page tab notch show hide scratchpad memo"),
    e(CUSTOMIZE_PAGE, "Clock", "page tab notch show hide world timezone"),
    e(CUSTOMIZE_PAGE, "Compact tab bar", "hide empty idle tabs"),
    e(0, "Size", "notch bigger smaller scale"),
    e(0, "Closed notch priority", "music focus event clock"),
    e(0, "Event countdown", "calendar reminder upcoming minutes"),
    e(0, "Minimal notch", "thin line idle"),
    e(0, "Tooltips", "hints hover help labels buttons"),
    e(0, "Sui mascot", "droplet character"),
    e(0, "Sui reactions", "cheer mascot celebrate"),
    e(SOUNDS_PAGE, "Reminder sounds", "chime audio mute"),
    e(SOUNDS_PAGE, "Respect Do Not Disturb", "focus assist quiet gaming presenting"),
    e(0, "Hide in full screen", "games borderless videos slides auto hide"),
    e(1, "Main display", "monitor screen primary"),
    e(1, "Follow the active window", "monitor screen move multi"),
    e(1, "Follow the mouse", "monitor screen cursor pointer move multi"),
    e(1, "Click to open", "hover click expand notch"),
    e(1, "Open on hover", "click expand"),
    e(1, "Keep open when pointer leaves", "stay open click outside escape"),
    e(1, "Pin notch open", "pin open stay expanded lock"),
    e(1, "Hover delay", "wait expand"),
    e(1, "Hover close delay", "wait leave collapse hide"),
    e(2, "Accent colour", "color theme swatch"),
    e(2, "Use the Windows accent colour", "color system theme"),
    e(2, "Notch style", "docked floating flat"),
    e(2, "Floating gap", "space edge distance"),
    e(1, "Free move", "drag island anywhere snap edges corners alt"),
    e(1, "Screen anchor", "top bottom sides corners preset position"),
    e(2, "Corner roundness", "radius soft round"),
    e(2, "Surface style", "liquid glass midnight black white solid translucent transparent"),
    e(2, "Live capture", "live glass refraction screen"),
    e(2, "Capture rate", "fps frames live glass"),
    e(2, "Optical presets", "clear frost prism smoked custom glass"),
    e(2, "Reset glass", "default restore sliders"),
    e(2, "Blur / Frost", "frosted blur glass"),
    e(2, "Refractiveness (IOR)", "refraction lens glass"),
    e(2, "Dispersion", "chromatic colour fringe prism"),
    e(2, "Glass thickness", "lens depth"),
    e(2, "Bezel width", "edge lens"),
    e(2, "Rim highlight", "outline edge"),
    e(2, "Light angle", "rim shading direction"),
    e(2, "Fresnel reflection", "glossy shine"),
    e(2, "Hover swell", "lift pointer"),
    e(2, "Gradient presets", "ocean sunset aurora berry tint colour"),
    e(2, "Primary tint", "colour color glass"),
    e(2, "Gradient colour 2", "color two tone"),
    e(2, "Gradient angle", "tint direction"),
    e(2, "Tint opacity", "transparency colour"),
    e(2, "Backdrop vibrancy", "saturation"),
    e(2, "Drop shadow", "soft shadow depth"),
    e(2, "Liquid merge", "smooth melt lyric pill"),
    e(2, "Frosted grain", "noise texture etched"),
    e(2, "Text contrast", "light dark readable"),
    e(2, "Text colour mode", "accent font color"),
    e(2, "Custom text colour", "font color"),
    e(2, "Spotlight", "glow pointer effect"),
    e(2, "Liquid press", "dip click ripple effect"),
    e(2, "Droplet split and merge", "flow melt lyric effect"),
    e(2, "Prism hover", "colour fringing effect"),
    e(2, "Accent bleed", "album artwork tint effect"),
    e(2, "Colors from the playing song", "synced gradient cover art live glass"),
    e(2, "Animate song gradient", "gradient angle drift animation"),
    e(2, "Song tint intensity", "cover art gradient strength"),
    e(2, "Shadow", "drop"),
    e(2, "Text drop shadow", "text shadow legibility glass outline"),
    e(2, "Shadow on icons", "icon drop shadow"),
    e(2, "Animation style", "motion spring bouncy"),
    e(2, "Font family", "typography font segoe consolas bahnschrift"),
    e(2, "UI density", "compact spacious comfortable scale"),
    e(2, "Time format", "clock 12 24 hour"),
    e(ABOUT_PAGE, "Preview Updates tab", "debug test download install simulation"),
    e(ABOUT_PAGE, "Test volume HUD", "debug preview audio"),
    e(ABOUT_PAGE, "Test notification", "debug preview message"),
    e(3, "Open lyrics automatically", "panel"),
    e(3, "Show lyrics in the closed notch", "pill line under"),
    e(3, "Per-player lyric searches", "automatic manual never song video browser source filter"),
    e(3, "Keep searching for", "retry again seconds wait lyrics"),
    e(3, "Fetch the next song's lyrics ahead", "prefetch preload next track queue faster"),
    e(3, "Learn what plays next", "history playlist album predict next track"),
    e(3, "Your own lyric files", "lrc local folder custom offline"),
    e(3, "Lyric preset", "style look pill in the notch text only karaoke glow display custom"),
    e(3, "Placement", "lyrics under in the notch title position"),
    e(3, "Backdrop", "lyrics pill background tint black none shadow"),
    e(3, "Highlight", "lyrics karaoke fill sung colour words word by word syllable line"),
    e(3, "Text colour", "lyrics color album accent white"),
    e(3, "Text size", "lyrics font small large"),
    e(3, "New lines", "lyrics animation slide fade typewriter enter"),
    e(3, "Long lines", "lyrics shrink scroll cut marquee wide overflow"),
    e(3, "When paused", "lyrics keep hide dimmed"),
    e(3, "Second line", "romaji translation next line pill lyrics auto"),
    e(3, "Under each line in the panel", "romaji translation lyrics panel"),
    e(3, "Equalizer animation", "bars visualizer"),
    e(3, "Visualizer style", "bars mirror pulse audio equalizer"),
    e(3, "Artwork glow", "cover album tint colour"),
    e(3, "Show player name", "spotify apple music source"),
    e(3, "Lyrics come from LRCLIB", "privacy source service"),
    e(3, "Fall back to other services", "privacy source service backup lyrics apple"),
    e(3, "Keep lyrics on this PC", "cache offline save disk"),
    e(3, "Clear saved lyrics", "cache delete remove"),
    e(ABOUT_PAGE, "Reset all settings", "default factory restore fresh"),
    e(3, "Clear recently played", "history delete remove songs"),
    ep(Page::Todo, "Snooze for", "reminder time's up"),
    ep(Page::Todo, "Show completed tasks", "done finished crossed"),
    ep(Page::Todo, "Clear completed tasks daily", "done finished remove"),
    ep(Page::Calendar, "Week starts on", "monday sunday"),
    ep(Page::Calendar, "Day dots", "mark tasks events"),
    ep(Page::Calendar, "Add a calendar link", "ical ics outlook google paste url"),
    ep(Page::Calendar, "Heads-up before events", "reminder notify"),
    ep(Page::Timer, "Focus", "pomodoro minutes work"),
    ep(Page::Timer, "Short break", "pomodoro minutes rest"),
    ep(Page::Timer, "Long break", "pomodoro minutes rest"),
    ep(Page::Timer, "Sessions before a long break", "pomodoro cycles"),
    ep(Page::Timer, "Start breaks automatically", "pomodoro auto"),
    ep(Page::Timer, "Start focus automatically", "pomodoro auto"),
    ep(Page::Water, "Water reminders", "drink hydrate nudge"),
    ep(Page::Water, "Remind every", "water interval minutes"),
    ep(Page::Water, "From", "water hours start"),
    ep(Page::Water, "Until", "water hours end"),
    ep(Page::Water, "Glass size", "water ml amount"),
    ep(Page::Water, "Daily goal", "water litres target"),
    ep(Page::Water, "Reset today's log", "water clear"),
    ep(Page::Shelf, "Open the shelf when dragging", "files drop"),
    ep(Page::Shelf, "Remove after dragging out", "files"),
    ep(Page::Shelf, "Show file sizes", "files"),
    ep(Page::Shelf, "Clear the shelf", "files delete remove"),
    ep(Page::Clipboard, "Keep clipboard history", "copies"),
    ep(Page::Clipboard, "Items to keep", "clipboard limit"),
    ep(Page::Clipboard, "Keep after a restart", "clipboard remember"),
    ep(Page::Clipboard, "Show a popup", "clipboard copy hud"),
    ep(Page::Clipboard, "Clear clipboard history", "delete remove"),
    e(SOUNDS_PAGE, "Volume", "hud overlay popup"),
    e(SOUNDS_PAGE, "Brightness", "hud overlay popup"),
    e(SOUNDS_PAGE, "Caps Lock", "hud overlay popup"),
    e(SOUNDS_PAGE, "Keyboard language", "hud overlay popup input"),
    e(SOUNDS_PAGE, "Battery and charger", "hud overlay popup power"),
    e(SOUNDS_PAGE, "Wi-Fi", "hud overlay popup network"),
    e(SOUNDS_PAGE, "Headphones", "hud overlay popup bluetooth audio"),
    e(SOUNDS_PAGE, "Layout", "hud compact wide"),
    e(SOUNDS_PAGE, "Stays for", "hud duration"),
    e(ABOUT_PAGE, "Support", "help email contact"),
    e(ABOUT_PAGE, "Support the developers", "donate coffee"),
    e(CHANGELOG_PAGE, "Automatic updates", "install version changelog what's new"),
    e(ABOUT_PAGE, "Stored only on this PC", "data folder privacy"),
    e(DIAG_PAGE, "Diagnostics", "debug log troubleshoot problem bug fullscreen monitor"),
    ep(Page::Music, "Music layout", "customize page art mirrored minimal lyrics"),
    ep(Page::Music, "Spin artwork while playing", "music disc rotate cover"),
    ep(Page::Timer, "Focus layout", "customize page ring bar zen timer"),
    ep(Page::Water, "Water layout", "customize page droplet chart gauge"),
    ep(Page::Water, "Display unit", "water liters milliliters glasses"),
    ep(Page::Shelf, "Shelf layout", "customize page grid list strip"),
    ep(Page::Clipboard, "Clipboard layout", "customize page cards list filter"),
    ep(Page::Clipboard, "Click clip action", "clipboard copy close"),
    ep(Page::Todo, "To-do layout", "customize page compact split columns"),
    ep(Page::Todo, "Task sort order", "todo due time undone"),
    ep(Page::Calendar, "Calendar layout", "customize page agenda mirrored month"),
    ep(Page::Stats, "Stats layout", "customize page weekly chart cards"),
    ep(Page::System, "System layout", "customize page cpu ram bluetooth bars"),
    ep(Page::Mixer, "Mixer layout", "customize page audio apps volume"),
    ep(Page::Notes, "Notes layout", "customize page scratchpad cards edit"),
    ep(Page::Clock, "Clock layout", "customize page world timezone digital"),
    ep(Page::Clock, "Show seconds", "clock time seconds"),
];

/// Name of the page an entry lives on, as the sidebar shows it.
pub(super) fn page_name(page: usize) -> &'static str {
    if page == DIAG_PAGE {
        "About"
    } else {
        CATEGORIES.get(page).map_or("", |c| c.name)
    }
}

/// Entries that contain every word typed (in the label, its keywords or its page's name), best first:
/// those matching in the label itself come before those matching only in the keywords.
pub(super) fn matches(query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(usize, usize)> = INDEX
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| {
            let label = entry.label.to_lowercase();
            let all = format!("{label} {} {}", entry.keywords, page_name(entry.page).to_lowercase());
            words.iter().all(|w| all.contains(w.as_str())).then(|| (words.iter().filter(|w| label.contains(w.as_str())).count(), i))
        })
        .collect();
    hits.sort_by_key(|(in_label, _)| std::cmp::Reverse(*in_label));
    hits.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_label_is_one_the_pages_draw() {
        let drawn = [
            include_str!("pages.rs"),
            include_str!("page_prefs.rs"),
            include_str!("sounds.rs"),
            include_str!("glass.rs"),
            include_str!("../glass/mod.rs"),
            include_str!("../notch/kinds.rs"),
        ]
        .join("\n");
        for entry in INDEX {
            assert!(drawn.contains(&format!("\"{}\"", entry.label)), "no page draws \"{}\"", entry.label);
            assert!(entry.page < CATEGORIES.len() || entry.page == DIAG_PAGE, "{} points at a missing page", entry.label);
        }
    }

    #[test]
    fn finds_by_label_keyword_and_page_name() {
        let labels = |q: &str| matches(q).iter().map(|&i| INDEX[i].label).collect::<Vec<_>>();
        assert!(labels("lyrics").contains(&"Keep lyrics on this PC"));
        assert!(labels("borderless").contains(&"Hide in full screen"));
        assert!(labels("MOUSE").contains(&"Follow the mouse"));
        assert!(labels("close delay").contains(&"Hover close delay"));
        assert!(labels("hud brightness").contains(&"Brightness"));
        assert!(labels("zzzz").is_empty());
        assert!(labels("   ").is_empty());
    }

    #[test]
    fn label_matches_rank_above_keyword_matches() {
        let hits = matches("clipboard");
        assert_eq!(hits.first().map(|&i| INDEX[i].label), Some("Clipboard"));
    }
}
