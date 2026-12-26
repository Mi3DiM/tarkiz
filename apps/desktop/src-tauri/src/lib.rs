mod categories;
mod db;
mod icons;
mod lan;
mod state;
mod tracker;

use chrono::{Datelike, Local, TimeZone, Timelike};
use serde_json::{json, Value};
use state::Inner;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::TrayIconBuilder,
    Manager, State,
};

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn start_of_day_ms(ms: i64) -> i64 {
    let Some(dt) = Local.timestamp_millis_opt(ms).single() else {
        return ms;
    };
    let naive = dt.date_naive().and_hms_opt(0, 0, 0).unwrap();
    Local
        .from_local_datetime(&naive)
        .single()
        .map(|d| d.timestamp_millis())
        .unwrap_or(ms)
}

fn clipped_seconds(started: i64, ended: i64, from: i64, to: i64) -> i64 {
    let s = started.max(from);
    let e = ended.min(to);
    ((e - s) / 1000).max(0)
}

fn build_snapshot(state: &Inner) -> Value {
    let now = now_ms();
    let today_start = start_of_day_ms(now);
    let week_start = today_start - 6 * 86_400_000;
    let device_id = state.db.device_id();
    let ignored = state.db.ignored_keys();

    let allowed = state.db.allowed_keys();
    let default_ignored_seg = |s: &db::Segment| -> bool {
        if let Some(exe) = &s.exe {
            if categories::is_default_ignored_exe(&exe.to_lowercase()) {
                return true;
            }
        }
        if let Some(pkg) = s.app_key.strip_prefix("pkg:") {
            if categories::is_default_ignored_pkg(&pkg.to_lowercase()) {
                return true;
            }
        }
        false
    };
    let segments: Vec<db::Segment> = state
        .db
        .segments_since(week_start)
        .into_iter()
        .filter(|s| {
            if ignored.contains(&s.app_key) {
                return false;
            }
            let canon_allowed = categories::canonical_for_key(&s.app_key)
                .map(|c| allowed.contains(c.id))
                .unwrap_or(false);
            if allowed.contains(&s.app_key) || canon_allowed {
                return true;
            }
            !default_ignored_seg(s)
        })
        .collect();
    let today: Vec<&db::Segment> = segments.iter().filter(|s| s.ended_at >= today_start).collect();

    // Per-app totals (today)
    #[derive(Default)]
    struct Agg {
        name: String,
        detail: Option<String>,
        category: String,
        seconds: i64,
        playing: i64,
        source: String,
        exe: Option<String>,
    }
    let mut by_app: HashMap<String, Agg> = HashMap::new();
    let mut by_cat: HashMap<String, i64> = HashMap::new();
    let mut by_device: HashMap<String, i64> = HashMap::new();
    let mut today_total: i64 = 0;
    let mut today_this: i64 = 0;

    for seg in &today {
        let secs = clipped_seconds(seg.started_at, seg.ended_at, today_start, now);
        if secs <= 0 {
            continue;
        }
        today_total += secs;
        if seg.origin_device == device_id {
            today_this += secs;
        }
        *by_cat.entry(seg.category.clone()).or_default() += secs;
        *by_device.entry(seg.origin_device.clone()).or_default() += secs;
        // Merge platform variants of the same app (exe:/pkg:) into one row;
        // domains stay separate sites. Names derive at snapshot time so
        // improvements apply retroactively to old segments.
        let canon = categories::canonical_for_key(&seg.app_key);
        let agg_key = canon.map(|c| c.id.to_string()).unwrap_or_else(|| seg.app_key.clone());
        let e = by_app.entry(agg_key).or_default();
        e.name = if let Some(c) = canon {
            c.name.to_string()
        } else if let Some(dom) = seg.app_key.strip_prefix("domain:") {
            categories::pretty_domain(dom)
        } else if seg.app_key.starts_with("exe:") {
            seg.exe
                .as_deref()
                .map(categories::pretty_exe_name)
                .unwrap_or_else(|| seg.app_name.clone())
        } else {
            seg.app_name.clone()
        };
        e.category = seg.category.clone();
        if e.detail.is_none() {
            e.detail = seg.domain.clone().or_else(|| seg.exe.clone());
        }
        if e.exe.is_none() {
            e.exe = seg.exe.clone();
        }
        if e.source.is_empty() {
            e.source = if seg.app_key.starts_with("domain:") {
                "extension".into()
            } else if seg.app_key.starts_with("pkg:") {
                "android".into()
            } else {
                "desktop".into()
            };
        }
        e.seconds += secs;
        if seg.kind == "playing" {
            e.playing += secs;
        }
    }
    let mut by_app_vec: Vec<Value> = by_app
        .iter()
        .map(|(k, a)| {
            json!({
                "key": k,
                "name": a.name,
                "detail": a.detail,
                "category": a.category,
                "seconds": a.seconds,
                "playingSeconds": a.playing,
                "icon": categories::icon_for(k, &a.name),
                // Site (domain:) rows keep their letter tile — the browser's
                // exe icon would mislabel e.g. youtube.com as Chrome.
                "iconData": if k.starts_with("domain:") { None } else { a.exe.as_deref().and_then(icons::icon_data_uri_for_exe) },
                "color": categories::color_for_key(k),
                "source": a.source,
            })
        })
        .collect();
    by_app_vec.sort_by_key(|v| -v.get("seconds").and_then(|x| x.as_i64()).unwrap_or(0));

    // Week totals
    let mut week_secs = [0i64; 7];
    for seg in &segments {
        for (i, w) in week_secs.iter_mut().enumerate() {
            let from = week_start + (i as i64) * 86_400_000;
            *w += clipped_seconds(seg.started_at, seg.ended_at, from, from + 86_400_000);
        }
    }
    let week: Vec<Value> = (0..7)
        .map(|i| json!({"dayStart": week_start + i * 86_400_000, "seconds": week_secs[i as usize]}))
        .collect();

    // Heatmap: split segments across hour buckets
    let mut heat = vec![vec![0i64; 24]; 7];
    for seg in &segments {
        let mut t = seg.started_at.max(week_start);
        let end = seg.ended_at.min(now);
        while t < end {
            let Some(dt) = Local.timestamp_millis_opt(t).single() else { break };
            let into_hour = (dt.minute() * 60 + dt.second()) as i64;
            let to_hour_end = if into_hour == 0 { 3600 } else { 3600 - into_hour };
            let chunk_end = (t + to_hour_end * 1000).min(end);
            let secs = ((chunk_end - t) / 1000).max(0);
            let day_idx = ((start_of_day_ms(t) - week_start) / 86_400_000).clamp(0, 6) as usize;
            heat[day_idx][dt.hour() as usize] += secs;
            t = chunk_end;
        }
    }
    let mut heatmap: Vec<Value> = Vec::with_capacity(7 * 24);
    for d in 0..7 {
        for h in 0..24 {
            heatmap.push(json!({"day":d,"hour":h,"seconds":heat[d as usize][h as usize]}));
        }
    }

    let peers = state.db.peers();
    let device_name = |id: &str| -> String {
        if id == device_id {
            state.db.device_name()
        } else if let Some(p) = peers.iter().find(|p| p.id == id) {
            p.name.clone()
        } else {
            "جهاز آخر".to_string()
        }
    };
    let by_device_vec: Vec<Value> = by_device
        .iter()
        .map(|(id, secs)| json!({"deviceId":id,"name":device_name(id),"seconds":secs}))
        .collect();

    // Groups (cross-device definitions)
    let group_secs = |pred: &dyn Fn(&db::Segment) -> bool| -> i64 {
        today
            .iter()
            .filter(|s| pred(s))
            .map(|s| clipped_seconds(s.started_at, s.ended_at, today_start, now))
            .sum()
    };
    let groups = json!([
        {
            "id":"youtube-everywhere",
            "name":"YouTube — في كل مكان",
            "memberLabels":["youtube.com","YouTube (Android)","YouTube (PC)"],
            "secondsToday": group_secs(&|s| s.app_key.contains("youtube") || s.domain.as_deref().map(|d| d.contains("youtube") || d.contains("youtu.be")).unwrap_or(false)),
        },
        {
            "id":"social-all",
            "name":"التواصل الاجتماعي",
            "memberLabels":["WhatsApp","Instagram","Telegram","X / Facebook"],
            "secondsToday": group_secs(&|s| s.category == "social"),
        },
        {
            "id":"entertainment-all",
            "name":"الترفيه كله",
            "memberLabels":["YouTube","Netflix","Twitch","Spotify","TikTok"],
            "secondsToday": group_secs(&|s| s.category == "entertainment"),
        },
    ]);

    // Devices list
    let last_peer_sync = peers.iter().map(|p| p.last_sync).max().filter(|v| *v > 0);
    let mut devices = vec![json!({
        "id": device_id,
        "name": state.db.device_name(),
        "kind": "windows",
        "online": true,
        "lastSyncAt": last_peer_sync,
        "detail": "هذا الجهاز",
    })];
    for p in &peers {
        let online = now - p.last_seen < 180_000 || now - p.last_sync < 300_000;
        devices.push(json!({
            "id": p.id, "name": p.name, "kind": p.kind,
            "online": online,
            "lastSyncAt": if p.last_sync > 0 { Some(p.last_sync) } else { None },
            "detail": format!("{}:{}", p.ip, p.port),
        }));
    }
    if let Ok(ext) = state.ext.lock() {
        if now - ext.updated_ms < 30_000 && ext.updated_ms > 0 {
            devices.push(json!({
                "id":"browser-extension","name":"المتصفح (إضافة تركيز)","kind":"browser",
                "online":true,"lastSyncAt":ext.updated_ms,
            }));
        }
    }

    let discovered: Vec<Value> = state
        .discovered
        .lock()
        .map(|list| {
            list.iter()
                .filter(|d| now - d.seen_ms < 180_000 && d.id != device_id)
                .map(|d| json!({"id":d.id,"name":d.name,"ip":d.ip,"port":d.port,"kind":d.kind}))
                .collect()
        })
        .unwrap_or_default();

    // Known apps/sites: distinct segment keys grouped by canonical app
    // identity (exe+pkg variants merge into one entry); domains stay
    // per-site. IP/localhost domains are dev/test artifacts and stay out.
    #[derive(Default)]
    struct KnownGroup {
        name: String,
        category: String,
        keys: Vec<String>,
    }
    let mut all_known: Vec<(String, String, String)> = state.db.distinct_apps();
    for e in state.db.known_ignored() {
        if !all_known.iter().any(|(k, _, _)| k == &e.0) {
            all_known.push(e);
        }
    }
    let is_ip_or_local = |dom: &str| -> bool {
        dom == "localhost"
            || (dom.split('.').count() == 4
                && dom.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())))
    };
    let default_ignored_key = |k: &str| -> bool {
        if let Some(exe) = k.strip_prefix("exe:") {
            return categories::is_default_ignored_exe(&exe.to_lowercase());
        }
        if let Some(pkg) = k.strip_prefix("pkg:") {
            return categories::is_default_ignored_pkg(&pkg.to_lowercase());
        }
        false
    };
    let mut known_groups: HashMap<String, KnownGroup> = HashMap::new();
    for (k, stored_name, c) in all_known {
        if let Some(dom) = k.strip_prefix("domain:") {
            if is_ip_or_local(dom) {
                continue;
            }
            let g = known_groups.entry(k.clone()).or_default();
            g.name = categories::pretty_domain(dom);
            if g.category.is_empty() {
                g.category = c;
            }
            if !g.keys.contains(&k) {
                g.keys.push(k);
            }
        } else if let Some(canon) = categories::canonical_for_key(&k) {
            let g = known_groups.entry(canon.id.to_string()).or_default();
            g.name = canon.name.to_string();
            if g.category.is_empty() {
                g.category = c;
            }
            if !g.keys.contains(&k) {
                g.keys.push(k);
            }
        } else {
            let n = k
                .strip_prefix("exe:")
                .map(categories::pretty_exe_name)
                .unwrap_or(stored_name);
            let g = known_groups.entry(k.clone()).or_default();
            g.name = n;
            if g.category.is_empty() {
                g.category = c;
            }
            if !g.keys.contains(&k) {
                g.keys.push(k);
            }
        }
    }
    let mut group_ids: Vec<String> = known_groups.keys().cloned().collect();
    group_ids.sort();
    let known_apps: Vec<Value> = group_ids
        .iter()
        .map(|gid| {
            let g = known_groups.get(gid).unwrap();
            let is_ignored = g.keys.iter().all(|k| {
                ignored.contains(k)
                    || (!allowed.contains(k)
                        && !allowed.contains(gid)
                        && default_ignored_key(k))
            });
            let icon_data = g
                .keys
                .iter()
                .filter_map(|k| k.strip_prefix("exe:"))
                .find_map(icons::icon_data_uri_for_exe);
            json!({
                "key":gid,"name":g.name,"category":if g.category.is_empty() { "other".to_string() } else { g.category.clone() },
                "ignored":is_ignored,
                "icon":categories::icon_for(gid,&g.name),
                "iconData": icon_data,
                "color":categories::color_for_key(gid),
            })
        })
        .collect();

    let by_cat_get = |c: &str| *by_cat.get(c).unwrap_or(&0);
    let goals: Vec<Value> = state
        .db
        .goals()
        .into_iter()
        .map(|(cat, minutes)| json!({"category":cat,"minutes":minutes,"usedMinutes":(by_cat_get(&cat) + 59) / 60}))
        .collect();

    let cooldowns: Vec<Value> = state
        .db
        .active_cooldowns()
        .iter()
        .map(|c| json!({"id":c.id,"label":c.label,"targetKey":c.target_key,"until":c.until,"origin":c.origin}))
        .collect();

    let live_json = state.live.lock().ok().and_then(|g| g.as_ref().map(|l| {
        json!({
            "key":l.key,"name":l.name,"detail":l.detail,"kind":l.kind,
            "startedAt":l.started_at,"category":l.category,"icon":l.icon,
            "iconData": l.key.strip_prefix("exe:").and_then(icons::icon_data_uri_for_exe),
            "color":l.color,"deviceName":state.db.device_name(),"deviceKind":"windows",
        })
    }));

    let focus_until = state.focus_until.lock().ok().and_then(|g| *g).filter(|v| *v > now);

    json!({
        "platform": "desktop",
        "device": {"id":device_id,"name":state.db.device_name(),"kind":"windows","online":true,"lastSyncAt":last_peer_sync},
        "permissions": {},
        "pairingCode": state.pairing_code.lock().map(|g| g.clone()).unwrap_or_default(),
        "live": live_json,
        "todayTotalSec": today_total,
        "todayThisDeviceSec": today_this,
        "savedTodaySec": by_cat_get("learning") + by_cat_get("work"),
        "byApp": by_app_vec,
        "knownApps": known_apps,
        "byCategory": by_cat.iter().map(|(c,s)| json!({"category":c,"seconds":s})).collect::<Vec<_>>(),
        "byDevice": by_device_vec,
        "week": week,
        "heatmap": heatmap,
        "cooldowns": cooldowns,
        "devices": devices,
        "discovered": discovered,
        "groups": groups,
        "goals": goals,
        "ignoredKeys": ignored.iter().collect::<Vec<_>>(),
        "settings": {
            "idleSec": state.db.idle_threshold_sec(),
            "storeTitles": state.db.store_titles(),
            "retentionDays": state.db.retention_days(),
            "strictness": state.db.get_setting("strictness").unwrap_or_else(|| "gentle".into()),
        },
        "focusUntil": focus_until,
    })
}

async fn sync_best_effort(state: &Arc<Inner>) {
    let _ = tokio::time::timeout(std::time::Duration::from_secs(4), lan::sync_all_peers(state)).await;
}

async fn close_exe_gracefully(exe: &str, force_if_stubborn: bool) {
    use tokio::process::Command;
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        Command::new("taskkill").args(["/IM", exe]).output(),
    )
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
    if force_if_stubborn {
        let check = Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {}", exe)]).output().await;
        if let Ok(out) = check {
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            if text.to_lowercase().contains(&exe.to_lowercase()) {
                let _ = Command::new("taskkill").args(["/F", "/IM", exe]).output().await;
            }
        }
    }
}

fn insert_cooldown(state: &Inner, label: &str, target_key: &str, minutes: i64) {
    state.db.upsert_cooldown(&db::CooldownRow {
        id: uuid::Uuid::new_v4().to_string(),
        label: label.to_string(),
        target_key: target_key.to_string(),
        until: now_ms() + minutes * 60_000,
        origin: state.db.device_id(),
        cancelled: false,
    });
}

#[tauri::command]
async fn get_snapshot(state: State<'_, Arc<Inner>>) -> Result<Value, String> {
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn update_setting(state: State<'_, Arc<Inner>>, key: String, value: String) -> Result<Value, String> {
    match key.as_str() {
        "idleSec" => state.db.set_setting("idle_sec", &value),
        "storeTitles" => state.db.set_setting("store_titles", &value),
        "retentionDays" => {
            state.db.set_setting("retention_days", &value);
            state.db.prune();
        }
        "strictness" => state.db.set_setting("strictness", &value),
        _ => {}
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn set_ignored(state: State<'_, Arc<Inner>>, app_key: String, ignored: bool) -> Result<Value, String> {
    // Canonical app entries (app:chrome) expand to all platform variants.
    let keys: Vec<String> = match categories::canonical_by_id(&app_key) {
        Some(c) => categories::canonical_variant_keys(c),
        None => vec![app_key.clone()],
    };
    let distinct = state.db.distinct_apps();
    let known_ig = state.db.known_ignored();
    for k in &keys {
        let (name, category) = distinct
            .iter()
            .find(|(dk, _, _)| dk == k)
            .map(|(_, n, c)| (n.clone(), c.clone()))
            .or_else(|| {
                known_ig
                    .iter()
                    .find(|(dk, _, _)| dk == k)
                    .map(|(_, n, c)| (n.clone(), c.clone()))
            })
            .unwrap_or_else(|| {
                (
                    k.strip_prefix("exe:")
                        .map(categories::pretty_exe_name)
                        .unwrap_or_else(|| k.clone()),
                    "other".into(),
                )
            });
        state.db.set_ignored(k, &name, &category, ignored);
        state.db.set_allowed(k, !ignored);
    }
    // Remember the choice at the canonical level too (covers variants not
    // seen on this device yet).
    state.db.set_allowed(&app_key, !ignored);
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn set_goal(state: State<'_, Arc<Inner>>, category: String, minutes: i64) -> Result<Value, String> {
    state.db.set_goal(&category, minutes.max(0));
    Ok(build_snapshot(&state))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CooldownTargetInput {
    pub key: String,
    pub name: String,
}

#[tauri::command]
async fn close_and_cooldown(
    state: State<'_, Arc<Inner>>,
    targets: Vec<CooldownTargetInput>,
    minutes: i64,
) -> Result<Value, String> {
    let minutes = minutes.clamp(1, 24 * 60);
    let strict_close = state.db.get_setting("strictness").as_deref() == Some("close");
    for t in &targets {
        // Canonical app targets (app:chrome) expand to per-platform variants:
        // close the desktop process here, and record cooldowns for every
        // variant so the phone/browser enforcement sees its own key.
        let variant_keys: Vec<String> = match categories::canonical_by_id(&t.key) {
            Some(c) => categories::canonical_variant_keys(c),
            None => vec![t.key.clone()],
        };
        for vk in &variant_keys {
            if let Some(exe) = vk.strip_prefix("exe:") {
                close_exe_gracefully(exe, strict_close).await;
            }
            // domain:/pkg: targets are enforced by the browser extension (tabs)
            // and, on Android, by the synced cooldown shown when the app opens.
            insert_cooldown(&state, &t.name, vk, minutes);
        }
    }
    sync_best_effort(&state).await;
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn cancel_cooldown(state: State<'_, Arc<Inner>>, id: String) -> Result<Value, String> {
    state.db.cancel_cooldown(&id);
    sync_best_effort(&state).await;
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn start_focus(state: State<'_, Arc<Inner>>, minutes: i64) -> Result<Value, String> {
    let until = now_ms() + minutes.clamp(1, 12 * 60) * 60_000;
    if let Ok(mut g) = state.focus_until.lock() {
        *g = Some(until);
    }
    state.db.set_setting("focus_until", &until.to_string());
    sync_best_effort(&state).await;
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn cancel_focus(state: State<'_, Arc<Inner>>) -> Result<Value, String> {
    if let Ok(mut g) = state.focus_until.lock() {
        *g = None;
    }
    state.db.set_setting("focus_until", "");
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn silence_category(state: State<'_, Arc<Inner>>, category: String, minutes: i64) -> Result<Value, String> {
    let minutes = minutes.clamp(1, 24 * 60);
    let strict_close = state.db.get_setting("strictness").as_deref() == Some("close");
    // Close matching desktop apps right away.
    let known = state.db.distinct_apps();
    for (key, _name, cat) in &known {
        if cat == &category {
            if let Some(exe) = key.strip_prefix("exe:") {
                close_exe_gracefully(exe, strict_close).await;
            }
        }
    }
    insert_cooldown(&state, &category, &format!("category:{}", category), minutes);
    sync_best_effort(&state).await;
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn sync_now(state: State<'_, Arc<Inner>>) -> Result<Value, String> {
    let _ = lan::sync_all_peers(&state).await;
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn rotate_pairing_code(state: State<'_, Arc<Inner>>) -> Result<Value, String> {
    let code = db::new_pairing_code();
    if let Ok(mut g) = state.pairing_code.lock() {
        *g = code.clone();
    }
    state.db.set_setting("pairing_code", &code);
    Ok(build_snapshot(&state))
}

#[tauri::command]
async fn pair_with(state: State<'_, Arc<Inner>>, ip: String, code: String) -> Result<Value, String> {
    let (host, port) = match ip.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
            (h.to_string(), p.parse::<u16>().unwrap_or(lan::SYNC_PORT))
        }
        _ => (ip.clone(), lan::SYNC_PORT),
    };
    if code.trim().len() != 6 {
        return Err("رمز الاقتران يجب أن يكون ٦ خانات".into());
    }
    lan::pair_with(&state, &host, port, code.trim()).await?;
    let _ = lan::sync_all_peers(&state).await;
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn set_window_expanded(window: tauri::Window, expanded: bool) {
    let (w, h) = if expanded { (980.0, 680.0) } else { (380.0, 560.0) };
    let _ = window.set_size(tauri::LogicalSize::new(w, h));
}

#[tauri::command]
async fn set_autostart(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let value = format!("\"{}\" --hidden", exe.display());
    let mut cmd = std::process::Command::new("reg");
    if enabled {
        cmd.args([
            "add", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v", "Tarkiz", "/t", "REG_SZ", "/d", &value, "/f",
        ]);
    } else {
        cmd.args([
            "delete", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v", "Tarkiz", "/f",
        ]);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}

#[tauri::command]
fn exit_app(app: tauri::AppHandle, state: State<'_, Arc<Inner>>) {
    state.quitting.store(true, Ordering::SeqCst);
    app.exit(0);
}

pub fn run() {
    // Single-instance guard: if our loopback lock port is taken, another
    // Tarkiz instance is already running — exit quietly instead of fighting
    // over DB/port binds.
    let instance_lock = match std::net::TcpListener::bind("127.0.0.1:17309") {
        Ok(l) => Some(l),
        Err(_) => {
            eprintln!("[tarkiz] another instance is already running; exiting");
            return;
        }
    };
    let base_dir = std::env::var("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("Tarkiz");
    let db_path = base_dir.join("tarkiz.db");
    let database = db::Db::open(&db_path).expect("failed to open Tarkiz database");
    database.prune();

    let pairing_code = database
        .get_setting("pairing_code")
        .unwrap_or_else(|| db::new_pairing_code());
    let focus_until = database
        .get_setting("focus_until")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > now_ms());

    let inner = Arc::new(Inner {
        _instance_lock: instance_lock,
        db: database,
        live: std::sync::Mutex::new(None),
        ext: std::sync::Mutex::new(state::ExtensionState::default()),
        discovered: std::sync::Mutex::new(Vec::new()),
        focus_until: std::sync::Mutex::new(focus_until),
        quitting: std::sync::atomic::AtomicBool::new(false),
        pairing_code: std::sync::Mutex::new(pairing_code),
    });

    let start_hidden = std::env::args().any(|a| a == "--hidden");

    let tracker_state = inner.clone();
    let lan_state = inner.clone();

    tauri::Builder::default()
        .manage(inner)
        .setup(move |app| {
            // Background tracker + LAN services
            tauri::async_runtime::spawn(async move {
                tracker::run_loop(tracker_state).await;
            });
            tauri::async_runtime::spawn(async move {
                lan::spawn_all(lan_state);
            });

            let window = app.get_webview_window("main").expect("main window");
            if start_hidden {
                let _ = window.hide();
            }
            let win_clone = window.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    let app_state = win_clone.state::<Arc<Inner>>();
                    if !app_state.quitting.load(Ordering::SeqCst) {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                }
            });

            // Tray
            let show_item = MenuItemBuilder::with_id("show", "إظهار تركيز").build(app)?;
            let focus_item = MenuItemBuilder::with_id("focus", "بدء تركيز ٢٥ دقيقة").build(app)?;
            let sync_item = MenuItemBuilder::with_id("sync", "مزامنة الآن").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "خروج كامل").build(app)?;
            let menu = MenuBuilder::new(app)
                .items(&[&show_item, &focus_item, &sync_item, &quit_item])
                .build()?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("تركيز — يعمل في الخلفية ويتتبّع بلطف")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().0.as_str() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "focus" => {
                        let st = app.state::<Arc<Inner>>();
                        let until = now_ms() + 25 * 60_000;
                        if let Ok(mut g) = st.focus_until.lock() {
                            *g = Some(until);
                        }
                        st.db.set_setting("focus_until", &until.to_string());
                    }
                    "sync" => {
                        let st: Arc<Inner> = (*app.state::<Arc<Inner>>()).clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = lan::sync_all_peers(&st).await;
                        });
                    }
                    "quit" => {
                        let st = app.state::<Arc<Inner>>();
                        st.quitting.store(true, Ordering::SeqCst);
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click {
                        button: tauri::tray::MouseButton::Left,
                        button_state: tauri::tray::MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            update_setting,
            set_ignored,
            set_goal,
            close_and_cooldown,
            cancel_cooldown,
            start_focus,
            cancel_focus,
            silence_category,
            sync_now,
            rotate_pairing_code,
            pair_with,
            set_window_expanded,
            set_autostart,
            exit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tarkiz");
}
