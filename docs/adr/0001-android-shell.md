# ADR-0001: Android shell = WebView + native Kotlin tracker

Status: Accepted (v0.1)

## Context
The plan spike evaluated Tauri 2 Mobile (one Rust+web codebase for Windows
and Android). The Android side needs capabilities with no mature Tauri
plugins yet: `UsageStatsManager` event polling, a foreground service that
survives MIUI battery killers, boot receivers, UDP discovery and a TCP sync
server. Writing those as a Tauri mobile plugin (Rust + Kotlin sides, Gradle
plugin wiring) is doable but the riskiest path to a working v0.1 on a real
device.

## Decision
- Desktop: Tauri 2 + React (as planned) — tray, background residency and
  Win32 tracking are first-class there.
- Android: a thin native Kotlin shell. The **same built web UI** runs in a
  `WebView` from `assets/web/`; a `@JavascriptInterface` bridge
  (`AndroidBridge`) exposes the exact `Snapshot` JSON the UI consumes.
  Tracking/sync/DB are native Kotlin (`TrackerService`, `TarkizDb`,
  `SyncClient`), mirroring the Rust modules' semantics and the LAN protocol.

## Consequences
- One UI codebase, one i18n set, one protocol — near-zero duplication where
  it matters for users.
- Android native code can use platform idioms directly (notification
  channels, AppOps checks, battery-exemption intents) without plugin lag.
- Cost: segment/aggregation logic exists twice (Rust + Kotlin). Mitigated by
  shared protocol + test vectors in docs/PROTOCOL.md; revisit unification
  (shared Rust core via JNI) if a third platform joins.
- Migration path stays open: the bridge contract is already the Tauri
  command contract, so swapping the shell for Tauri Mobile later touches
  only the Android host, not the UI or protocol.
