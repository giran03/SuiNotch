# Development target

The current development version is **1.0.7**. Version 1.0.6 is frozen at tag
`v1.0.6`; record all upcoming changes in `changelogs/v1.0.7.md`. The app embeds
the notes matching the version in `Cargo.toml` through `build.rs`.

Add release-note entries as changes are implemented. Keep proposed work here
until it is implemented, so the app's What's new page describes shipped behavior.
Update the main `CHANGELOG.md` when preparing the next release.

## Candidates for 1.0.7 planning

These deferred ideas are routed to 1.0.7 planning; they are not promised release scope:

- Optional Spotify queue integration for exact next-track lyric prefetch.
- Optional LRCLIB app registration.
- Scheduled clock alarms, recurrence and sleep handling.
- Quiet-mode exceptions for sounds.
- Sound themes, per-event volume and per-task sound overrides.

The [lyrics fetching plan](plans/lyrics-fetching-plan.md) is implemented in 1.0.4
except its optional Spotify queue integration. Its opening status records the
decisions that supersede the original open questions near the end of that plan.

## Building

The glass shader (`src/glass/glass.hlsl`) is compiled at build time with `fxc.exe` from the
Windows 10/11 SDK. Install the SDK, or set `FXC` to the compiler path.

## Glass checks

`cargo test glass_notch_and_settings -- --ignored` renders the Glass page and every style
off screen (set `APPDATA` to a folder ending in `sound-test`). `cargo test duplication_fills
-- --ignored` checks live capture on the graphics card.
