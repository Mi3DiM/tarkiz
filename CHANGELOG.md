# Changelog

All notable changes to Tarkiz are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/) and semantic versioning.

## [0.1.0] — 2026-12-26

### Added
- Windows desktop tracker (Tauri 2 + Rust): foreground window + process,
  idle/lock-aware active-time measurement, SQLite segments, tray residency,
  compact 380×560 window expandable to full stats/settings.
- Android app (Kotlin shell + shared React UI): Usage Access foreground
  tracking via a foreground service, boot restart, battery-exemption guidance.
- Browser extension (MV3): active-tab domain + real video playing/paused
  detection forwarded to the desktop app over localhost; cooldown overlay.
- LAN sync: UDP discovery, 6-digit pairing with per-peer tokens, JSON-lines
  push/pull with per-origin sequence cursors; cross-device totals and groups
  («YouTube everywhere», social, entertainment).
- One-tap close & cooldown (5–120 min, synced), category silence, 25-minute
  focus sessions, daily category goals, gentle positive stats (7-day bars,
  device split, hour×day heatmap).
- Arabic (RTL) / English / French UI, light/dark themes.
- Default exclusions: Adhan/prayer apps, timers, file managers, shell components.

### Known limitations
- Android cannot see inside apps with Usage Access (YouTube counts as
  foreground time, labelled honestly) and cannot force-close other apps.
- Builds are unsigned (SmartScreen / Play Protect warnings possible).
- Xiaomi USB installs need «Install via USB» enabled in Developer options.
