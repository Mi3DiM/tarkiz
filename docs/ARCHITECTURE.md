# Tarkiz Architecture

## Overview

```
┌──────────────────────── Windows desktop ────────────────────────┐
│  React UI (WebView2) ──invoke──► Rust commands ──► SQLite        │
│        ▲                             │ └─► tracker loop (1s)     │
│        │ localhost:17307             ├─► LAN sync server :49871  │
│  Browser extension (MV3) ────────────┘    UDP discovery :49872   │
└──────────────────────────────────────────────────────────────────┘
                              ▲  JSON-lines over TCP (LAN only)
┌──────────────────────── Android ──────────────────────────────────┐
│  React UI (WebView) ──window.AndroidBridge──► Kotlin             │
│  TrackerService (foreground): UsageEvents poll 5s → SQLite       │
│  SyncClient + SyncServer :49871, UDP discovery :49872            │
└───────────────────────────────────────────────────────────────────┘
```

One web UI, two native shells. The UI only ever talks to a platform *bridge*
(Tauri commands / `window.AndroidBridge` / in-browser demo data) and renders a
single `Snapshot` shape. All durations, cooldowns and totals are computed
natively from stored segments, so the UI stays thin and both platforms agree.

## Tracking model

A **segment** is a maximal run of samples with the same identity+kind:

```json
{ "originDevice":"…","originSeq":42,"appKey":"domain:youtube.com",
  "appName":"YouTube","exe":"chrome.exe","domain":"youtube.com",
  "title":"…","category":"entertainment","kind":"playing",
  "startedAt":1735…,"endedAt":1735… }
```

- Windows (Rust, 1s sampling): `GetForegroundWindow` → pid → exe name/path,
  window title; `GetLastInputInfo` idle gate; locked-desktop gate. Segments
  flush on identity change or every 10s (small rows, crash-safe).
- Browser extension overrides the browser identity while fresh (<15s):
  domain + `video.playing` → `playing`, otherwise `browsing`. Without the
  extension, a YouTube window *title* maps to `domain:youtube.com` with kind
  `browsing` — labelled an estimate, never claimed as playing.
- Android (Kotlin, 5s polling): replays `UsageEvents` to find the last
  `ACTIVITY_RESUMED` package; screen-off/keyguard flushes. Package-level only
  — there is no honest way to distinguish in-app screens with Usage Access,
  so YouTube on Android is `foreground`, not `playing`.

Ignored-by-default: Tarkiz itself, the Adhan/prayer apps, timers/clocks, file
managers and shell components (lists in `categories.rs` / `Categories.kt`).
Users can flip any app in Settings; platform snapshots also apply the local
ignore set to *remote* segments before aggregating.

## Aggregation & honesty labels

Snapshots clip segments to the requested window (today / per-day), split
across hour buckets for the heatmap, and attribute `playingSeconds` only from
`kind=playing`. Groups are predicates over keys/categories (YouTube = any key
or domain containing `youtube`), so the same content summed across
extension/desktop/Android needs no schema change.

## Sync

Offline-first: every device appends segments locally with a per-device
sequence (`originSeq`). Sync (60s loop + on-demand) does:

1. UDP discovery (`discover` → `announce` replies, 15s desktop announcements).
2. TCP `sync_push`: local segments after the peer cursor + all cooldown rows.
3. TCP `sync_pull`: segments the peer lacks (per-origin cursors) + cooldowns.

Inserts are `INSERT OR IGNORE` on `UNIQUE(origin_device, origin_seq)` —
idempotent, order-insensitive, no conflicts for append-only data. Cooldowns
are small upserts with a `cancelled` flag (tombstones propagate like data).
Pairing: 6-digit code shown on the target device; exchange yields a per-peer
token required on every later message. See [PROTOCOL.md](PROTOCOL.md).

## Cooldown enforcement by platform (honest matrix)

| Target | Windows desktop | Browser tabs | Android app |
|---|---|---|---|
| Desktop exe | graceful close (`taskkill` WM_CLOSE), force only in strict mode | — | — |
| Domain | via extension overlay/close-on-poll | overlay with countdown + self override | — |
| Android pkg | — | — | `killBackgroundProcesses` attempt + cooldown recorded & shown; no forced kill (impossible without Accessibility/root) |
| Category | close matching exes | entertainment domains listed | recorded + synced |

## Project layout

```
apps/web        React+TS UI (i18n ar/en/fr inside src/i18n.ts)
apps/desktop    Tauri 2 app; src-tauri/src/{lib,db,tracker,lan,categories,state}.rs
apps/android    Kotlin app; java/app/tarkiz/{MainActivity,Bridge,TrackerService,TarkizDb,SyncClient,SnapshotBuilder,Categories,Permissions,BootReceiver}.kt
apps/extension  MV3 extension (content.js, background.js, popup)
docs/           this file set + ADRs
scripts/        build-all.ps1
```

## Key decisions

- **ADR-0001** (`docs/adr/0001-android-shell.md`): shared web UI in an Android
  WebView shell with a native Kotlin tracker, instead of Tauri Mobile plugins.
- **No cloud/account in v1:** LAN-only pairing keeps the privacy story simple
  and the backend zero-cost. The protocol is transport-agnostic JSON-lines if
  a relay is ever added.
- **No AccessibilityService in v1:** Play policy + battery cost; revisited as
  an opt-in phase for in-app screen detection and a delay overlay.
