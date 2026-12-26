# Tarkiz LAN Sync Protocol (v1)

Transport: TCP, newline-delimited JSON, UTF-8. One connection carries a
sequence of request/response lines. No TLS in v1 — the network is your own
LAN, pairing is protected by a 6-digit code and a per-peer token; a TLS/mTLS
upgrade is on the roadmap before any internet relay exists.

Ports:
- `49871/TCP` — sync server (both platforms listen; either side may initiate)
- `49872/UDP` — discovery broadcast
- `17307/TCP` — desktop↔browser-extension bridge on **127.0.0.1 only**

## Discovery (UDP 49872)

Request: `{"type":"discover"}`
Announce: `{"type":"announce","id":"<uuid>","name":"…","kind":"windows|android","listenPort":49871}`

Desktop also broadcasts `announce` every 15s. Receivers cache entries for 3 min.

## Pairing

Initiator → target:
```json
{"type":"pair_request","code":"123456",
 "device":{"id":"…","name":"…","kind":"android","listenPort":49871}}
```
Target validates `code` against the code displayed on itself. On success it
creates a token, stores the peer, and replies:
```json
{"type":"paired","token":"<uuid>",
 "device":{"id":"…","name":"…","kind":"windows","listenPort":49871}}
```
Errors: `{"type":"error","message":"invalid pairing code"}`

## Heartbeat

`{"type":"ping","token":"…","device":{…}}` → `{"type":"pong","device":{…}}`

## Push (segments + cooldowns)

```json
{"type":"sync_push","token":"…","device":{…},
 "segments":[ <Segment>… ],
 "cooldowns":[{"id":"…","label":"YouTube","targetKey":"domain:youtube.com",
               "until":1735…,"origin":"<deviceId>","cancelled":false}]}
```
→ `{"type":"push_ack","maxSeq":<highest originSeq received>}`

Segments are deduplicated by `UNIQUE(origin_device, origin_seq)`.

## Pull

```json
{"type":"sync_pull","token":"…","device":{…},"cursors":{"<originId>":42}}
```
→ `{"type":"pull_data","segments":[…],"cooldowns":[…]}` (retention-window
segments with `originSeq > cursor`, max 5000; all cooldown rows incl. cancelled)

Any message with a missing/wrong token gets `{"type":"error","message":"unauthorized"}`.

## Segment shape

```json
{"originDevice":"uuid","originSeq":7,"appKey":"pkg:com.google.android.youtube",
 "appName":"YouTube","exe":null,"domain":null,"title":null,
 "category":"entertainment","kind":"foreground",
 "startedAt":1735000000000,"endedAt":1735000030000}
```
`kind` ∈ `foreground | browsing | playing | paused`.
Keys: `exe:<name>` (Windows), `pkg:<package>` (Android), `domain:<host>` (extension/title-guess).

## Browser extension bridge (localhost:17307)

- `POST /tab` `{domain,title,playing,hasVideo,audible,active}` — active-tab heartbeat (5s while playing, on transitions).
- `GET /state` → `{"cooldowns":[{"domain":"youtube.com","until":…,"label":"…"}],"focusUntil":…}` — category cooldowns expand to known entertainment domains.

The extension never sends page text, form values, or full URLs with query strings.
