use crate::db::{CooldownRow, PeerRow, Segment};
use crate::state::{Discovered, Inner};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::time::{timeout, Duration};

pub const SYNC_PORT: u16 = 49871;
pub const DISCOVERY_PORT: u16 = 49872;
pub const EXT_PORT: u16 = 17307;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn self_device(state: &Inner) -> Value {
    json!({
        "id": state.db.device_id(),
        "name": state.db.device_name(),
        "kind": "windows",
        "listenPort": SYNC_PORT,
    })
}

pub fn spawn_all(state: Arc<Inner>) {
    tokio::spawn(discovery_responder(state.clone()));
    tokio::spawn(discovery_announcer(state.clone()));
    tokio::spawn(tcp_server(state.clone()));
    tokio::spawn(ext_server(state.clone()));
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let _ = sync_all_peers(&state).await;
        }
    });
}

// ---------------------------------------------------------------------------
// Discovery (UDP broadcast; mDNS adapter can be added behind the same shape)
// ---------------------------------------------------------------------------

async fn discovery_responder(state: Arc<Inner>) {
    let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[tarkiz] discovery bind failed: {e}");
            return;
        }
    };
    let mut buf = [0u8; 2048];
    loop {
        let (len, peer) = match socket.recv_from(&mut buf).await {
            Ok(x) => x,
            Err(_) => continue,
        };
        let text = String::from_utf8_lossy(&buf[..len]).to_string();
        let val: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if msg_type == "announce" {
            if let Some(id) = val.get("id").and_then(|v| v.as_str()) {
                if id != state.db.device_id() {
                    let d = Discovered {
                        id: id.to_string(),
                        name: val.get("name").and_then(|v| v.as_str()).unwrap_or("جهاز").to_string(),
                        ip: peer.ip().to_string(),
                        port: val.get("listenPort").and_then(|v| v.as_u64()).unwrap_or(SYNC_PORT as u64) as u16,
                        kind: val.get("kind").and_then(|v| v.as_str()).unwrap_or("android").to_string(),
                        seen_ms: now_ms(),
                    };
                    if let Ok(mut list) = state.discovered.lock() {
                        list.retain(|x| x.id != d.id && now_ms() - x.seen_ms < 180_000);
                        list.push(d);
                    }
                }
            }
        } else if msg_type == "discover" {
            let reply = json!({
                "type": "announce",
                "id": state.db.device_id(),
                "name": state.db.device_name(),
                "kind": "windows",
                "listenPort": SYNC_PORT,
            });
            let _ = socket.send_to(reply.to_string().as_bytes(), peer).await;
        }
    }
}

async fn discovery_announcer(state: Arc<Inner>) {
    let socket = match UdpSocket::bind(("0.0.0.0", 0)).await {
        Ok(s) => s,
        Err(_) => return,
    };
    let _ = socket.set_broadcast(true);
    loop {
        let msg = json!({
            "type": "announce",
            "id": state.db.device_id(),
            "name": state.db.device_name(),
            "kind": "windows",
            "listenPort": SYNC_PORT,
        });
        let _ = socket.send_to(msg.to_string().as_bytes(), ("255.255.255.255", DISCOVERY_PORT)).await;
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

// ---------------------------------------------------------------------------
// TCP sync server (JSON lines)
// ---------------------------------------------------------------------------

async fn tcp_server(state: Arc<Inner>) {
    let listener = match TcpListener::bind(("0.0.0.0", SYNC_PORT)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[tarkiz] sync server bind failed: {e}");
            return;
        }
    };
    loop {
        match listener.accept().await {
            Ok((stream, addr)) => {
                let st = state.clone();
                tokio::spawn(async move {
                    let _ = handle_sync_conn(st, stream, addr.ip().to_string()).await;
                });
            }
            Err(_) => continue,
        }
    }
}

async fn handle_sync_conn(state: Arc<Inner>, stream: TcpStream, peer_ip: String) -> Result<(), Box<dyn std::error::Error>> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let resp = handle_message(&state, &req, &peer_ip);
        write_half.write_all(format!("{}\n", resp).as_bytes()).await?;
        write_half.flush().await?;
    }
    Ok(())
}

fn cooldowns_to_json(rows: &[CooldownRow]) -> Value {
    json!(rows
        .iter()
        .map(|c| json!({"id":c.id,"label":c.label,"targetKey":c.target_key,"until":c.until,"origin":c.origin,"cancelled":c.cancelled}))
        .collect::<Vec<_>>())
}

fn parse_cooldowns(v: Option<&Value>) -> Vec<CooldownRow> {
    let mut out = Vec::new();
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        for c in arr {
            out.push(CooldownRow {
                id: c.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                label: c.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                target_key: c.get("targetKey").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                until: c.get("until").and_then(|x| x.as_i64()).unwrap_or(0),
                origin: c.get("origin").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                cancelled: c.get("cancelled").and_then(|x| x.as_bool()).unwrap_or(false),
            });
        }
    }
    out.into_iter().filter(|c| !c.id.is_empty()).collect()
}

fn handle_message(state: &Inner, req: &Value, peer_ip: &str) -> Value {
    let msg_type = req.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let device = req.get("device").cloned().unwrap_or(Value::Null);
    let device_id = device.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let device_name = device.get("name").and_then(|v| v.as_str()).unwrap_or("جهاز").to_string();
    let device_kind = device.get("kind").and_then(|v| v.as_str()).unwrap_or("android").to_string();
    let listen_port = device.get("listenPort").and_then(|v| v.as_u64()).unwrap_or(SYNC_PORT as u64) as i64;

    match msg_type {
        "pair_request" => {
            let code = req.get("code").and_then(|v| v.as_str()).unwrap_or("");
            let expected = state.pairing_code.lock().map(|g| g.clone()).unwrap_or_default();
            if code.is_empty() || code != expected || device_id.is_empty() {
                return json!({"type":"error","message":"invalid pairing code"});
            }
            let token = uuid::Uuid::new_v4().to_string();
            state.db.upsert_peer(&PeerRow {
                id: device_id.clone(),
                name: device_name.clone(),
                kind: device_kind.clone(),
                ip: peer_ip.to_string(),
                port: listen_port,
                token: token.clone(),
                last_seen: now_ms(),
                last_sync: now_ms(),
                last_pushed_seq: 0,
            });
            json!({"type":"paired","token":token,"device":self_device(state)})
        }
        "ping" => {
            if !authorized(state, &device_id, req) {
                return json!({"type":"error","message":"unauthorized"});
            }
            state.db.touch_peer(&device_id, peer_ip, now_ms(), None);
            json!({"type":"pong","device":self_device(state)})
        }
        "sync_push" => {
            if !authorized(state, &device_id, req) {
                return json!({"type":"error","message":"unauthorized"});
            }
            let mut max_seq = 0i64;
            if let Some(arr) = req.get("segments").and_then(|v| v.as_array()) {
                let segs: Vec<Segment> = arr
                    .iter()
                    .filter_map(|s| serde_json::from_value::<Segment>(s.clone()).ok())
                    .collect();
                for s in &segs {
                    max_seq = max_seq.max(s.origin_seq);
                }
                state.db.insert_remote_segments(&segs);
            }
            for c in parse_cooldowns(req.get("cooldowns")) {
                state.db.upsert_cooldown(&c);
            }
            state.db.touch_peer(&device_id, peer_ip, now_ms(), Some(now_ms()));
            json!({"type":"push_ack","maxSeq":max_seq})
        }
        "sync_pull" => {
            if !authorized(state, &device_id, req) {
                return json!({"type":"error","message":"unauthorized"});
            }
            let mut cursors: HashMap<String, i64> = HashMap::new();
            if let Some(obj) = req.get("cursors").and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    cursors.insert(k.clone(), v.as_i64().unwrap_or(0));
                }
            }
            let cutoff = now_ms() - state.db.retention_days().max(1) * 86_400_000;
            let all = state.db.segments_since(cutoff);
            let filtered: Vec<&Segment> = all
                .iter()
                .filter(|s| s.origin_seq > *cursors.get(&s.origin_device).unwrap_or(&0))
                .take(5000)
                .collect();
            state.db.touch_peer(&device_id, peer_ip, now_ms(), Some(now_ms()));
            json!({
                "type":"pull_data",
                "segments": filtered,
                "cooldowns": cooldowns_to_json(&state.db.cooldowns()),
            })
        }
        _ => json!({"type":"error","message":"unknown message"}),
    }
}

fn authorized(state: &Inner, device_id: &str, req: &Value) -> bool {
    if device_id.is_empty() {
        return false;
    }
    let token = req.get("token").and_then(|v| v.as_str()).unwrap_or("");
    match state.db.peer_by_id(device_id) {
        Some(p) => !token.is_empty() && p.token == token,
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Outbound: pairing + sync to a peer
// ---------------------------------------------------------------------------

pub async fn pair_with(state: &Arc<Inner>, ip: &str, port: u16, code: &str) -> Result<String, String> {
    let addr = format!("{}:{}", ip, port);
    let stream = timeout(Duration::from_secs(5), TcpStream::connect(&addr))
        .await
        .map_err(|_| "انتهت مهلة الاتصال".to_string())?
        .map_err(|e| format!("تعذر الاتصال: {e}"))?;
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let req = json!({"type":"pair_request","code":code,"device":self_device(state)});
    write_half.write_all(format!("{}\n", req).as_bytes()).await.map_err(|e| e.to_string())?;
    let mut line = String::new();
    timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .map_err(|_| "انتهت مهلة الاقتران".to_string())?
        .map_err(|e| e.to_string())?;
    let resp: Value = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
    if resp.get("type").and_then(|v| v.as_str()) != Some("paired") {
        return Err(resp.get("message").and_then(|v| v.as_str()).unwrap_or("فشل الاقتران").to_string());
    }
    let token = resp.get("token").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let dev = resp.get("device").cloned().unwrap_or(Value::Null);
    let peer = PeerRow {
        id: dev.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        name: dev.get("name").and_then(|v| v.as_str()).unwrap_or("جهاز").to_string(),
        kind: dev.get("kind").and_then(|v| v.as_str()).unwrap_or("android").to_string(),
        ip: ip.to_string(),
        port: dev.get("listenPort").and_then(|v| v.as_i64()).unwrap_or(port as i64),
        token,
        last_seen: now_ms(),
        last_sync: now_ms(),
        last_pushed_seq: 0,
    };
    if peer.id.is_empty() {
        return Err("رد غير صالح من الجهاز الآخر".into());
    }
    state.db.upsert_peer(&peer);
    Ok(peer.name)
}

pub async fn sync_all_peers(state: &Arc<Inner>) -> Result<(), String> {
    let peers = state.db.peers();
    let mut last_err: Option<String> = None;
    for peer in &peers {
        if let Err(e) = sync_one_peer(state, peer).await {
            last_err = Some(e);
        }
    }
    match last_err {
        Some(e) if peers.is_empty() => Ok(()),
        Some(e) => Err(e),
        None => Ok(()),
    }
}

async fn sync_one_peer(state: &Arc<Inner>, peer: &PeerRow) -> Result<(), String> {
    let addr = format!("{}:{}", peer.ip, peer.port);
    let stream = timeout(Duration::from_secs(6), TcpStream::connect(&addr))
        .await
        .map_err(|_| "مهلة اتصال".to_string())?
        .map_err(|e| e.to_string())?;
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    // Push local segments + cooldowns
    let segs = state.db.local_segments_after(peer.last_pushed_seq);
    let push = json!({
        "type":"sync_push",
        "token":peer.token,
        "device":self_device(state),
        "segments":segs,
        "cooldowns":cooldowns_to_json(&state.db.cooldowns()),
    });
    write_half.write_all(format!("{}\n", push).as_bytes()).await.map_err(|e| e.to_string())?;
    let mut line = String::new();
    timeout(Duration::from_secs(8), reader.read_line(&mut line))
        .await
        .map_err(|_| "مهلة الدفع".to_string())?
        .map_err(|e| e.to_string())?;
    let ack: Value = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
    if ack.get("type").and_then(|v| v.as_str()) == Some("error") {
        return Err(ack.get("message").and_then(|v| v.as_str()).unwrap_or("خطأ مزامنة").to_string());
    }
    let max_pushed = ack.get("maxSeq").and_then(|v| v.as_i64()).unwrap_or(peer.last_pushed_seq);
    state.db.set_peer_pushed_seq(&peer.id, max_pushed);

    // Pull what we are missing
    let cursors: HashMap<String, i64> = state.db.max_seq_by_origin();
    let pull = json!({"type":"sync_pull","token":peer.token,"device":self_device(state),"cursors":cursors});
    write_half.write_all(format!("{}\n", pull).as_bytes()).await.map_err(|e| e.to_string())?;
    let mut line2 = String::new();
    timeout(Duration::from_secs(10), reader.read_line(&mut line2))
        .await
        .map_err(|_| "مهلة السحب".to_string())?
        .map_err(|e| e.to_string())?;
    let data: Value = serde_json::from_str(line2.trim()).map_err(|e| e.to_string())?;
    if data.get("type").and_then(|v| v.as_str()) == Some("error") {
        return Err(data.get("message").and_then(|v| v.as_str()).unwrap_or("خطأ مزامنة").to_string());
    }
    if let Some(arr) = data.get("segments").and_then(|v| v.as_array()) {
        let segs: Vec<Segment> = arr.iter().filter_map(|s| serde_json::from_value::<Segment>(s.clone()).ok()).collect();
        state.db.insert_remote_segments(&segs);
    }
    for c in parse_cooldowns(data.get("cooldowns")) {
        state.db.upsert_cooldown(&c);
    }
    state.db.touch_peer(&peer.id, &peer.ip.clone(), now_ms(), Some(now_ms()));
    Ok(())
}

// ---------------------------------------------------------------------------
// Browser-extension localhost HTTP bridge
// ---------------------------------------------------------------------------

const ENTERTAINMENT_DOMAINS: &[&str] = &["youtube.com", "youtu.be", "tiktok.com", "twitch.tv", "netflix.com", "vimeo.com"];

async fn ext_server(state: Arc<Inner>) {
    let listener = match TcpListener::bind(("127.0.0.1", EXT_PORT)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[tarkiz] extension bridge bind failed: {e}");
            return;
        }
    };
    loop {
        match listener.accept().await {
            Ok((mut stream, _)) => {
                let st = state.clone();
                tokio::spawn(async move {
                    let _ = handle_http(&st, &mut stream).await;
                });
            }
            Err(_) => continue,
        }
    }
}

async fn read_request(stream: &mut TcpStream) -> Option<(String, String, String)> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("").to_string();
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    while buf.len() - header_end < content_length {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = String::from_utf8_lossy(&buf[header_end..(header_end + content_length).min(buf.len())]).to_string();
    Some((method, path, body))
}

fn find_subsequence(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

async fn write_http(stream: &mut TcpStream, status: u16, body: &str) -> Result<(), Box<dyn std::error::Error>> {
    let resp = format!(
        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET,POST,OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n{}",
        status,
        body.len(),
        body
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

async fn handle_http(state: &Arc<Inner>, stream: &mut TcpStream) -> Result<(), Box<dyn std::error::Error>> {
    let (method, path, body) = match read_request(stream).await {
        Some(x) => x,
        None => return Ok(()),
    };
    if method == "OPTIONS" {
        let _ = write_http(stream, 204, "").await;
        return Ok(());
    }
    if method == "POST" && path.starts_with("/tab") {
        if let Ok(v) = serde_json::from_str::<Value>(&body) {
            if let Ok(mut ext) = state.ext.lock() {
                ext.domain = v.get("domain").and_then(|x| x.as_str()).unwrap_or("").to_string();
                ext.title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
                ext.playing = v.get("playing").and_then(|x| x.as_bool()).unwrap_or(false);
                ext.has_video = v.get("hasVideo").and_then(|x| x.as_bool()).unwrap_or(false);
                ext.audible = v.get("audible").and_then(|x| x.as_bool()).unwrap_or(false);
                ext.active = v.get("active").and_then(|x| x.as_bool()).unwrap_or(true);
                ext.updated_ms = now_ms();
            }
        }
        let _ = write_http(stream, 200, "{\"ok\":true}").await;
        return Ok(());
    }
    if method == "POST" && path.starts_with("/cancel-id") {
        let mut cancelled = 0;
        if let Ok(v) = serde_json::from_str::<Value>(&body) {
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                state.db.cancel_cooldown(id);
                cancelled = 1;
            }
        }
        let _ = write_http(stream, 200, &json!({"ok":true,"cancelled":cancelled}).to_string()).await;
        return Ok(());
    }
    if method == "GET" && path.starts_with("/state") {
        let mut domains: Vec<Value> = Vec::new();
        for c in state.db.active_cooldowns() {
            if let Some(dom) = c.target_key.strip_prefix("domain:") {
                domains.push(json!({"id":c.id,"domain":dom,"until":c.until,"label":c.label}));
            } else if c.target_key == "category:entertainment" {
                for d in ENTERTAINMENT_DOMAINS {
                    domains.push(json!({"id":c.id,"domain":d,"until":c.until,"label":c.label}));
                }
            }
        }
        let focus_until = state.focus_until.lock().ok().and_then(|g| *g);
        let payload = json!({"cooldowns":domains,"focusUntil":focus_until.unwrap_or(0)});
        let _ = write_http(stream, 200, &payload.to_string()).await;
        return Ok(());
    }
    let _ = write_http(stream, 404, "{\"error\":\"not found\"}").await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_header_search() {
        assert_eq!(find_subsequence(b"abc\r\n\r\nrest", b"\r\n\r\n"), Some(3));
        assert_eq!(find_subsequence(b"abc", b"\r\n\r\n"), None);
    }
}
