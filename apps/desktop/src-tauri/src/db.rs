use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub origin_device: String,
    pub origin_seq: i64,
    pub app_key: String,
    pub app_name: String,
    pub exe: Option<String>,
    pub domain: Option<String>,
    pub title: Option<String>,
    pub category: String,
    pub kind: String, // foreground | browsing | playing | paused
    pub started_at: i64,
    pub ended_at: i64,
}

#[derive(Debug, Clone)]
pub struct CooldownRow {
    pub id: String,
    pub label: String,
    pub target_key: String,
    pub until: i64,
    pub origin: String,
    pub cancelled: bool,
}

#[derive(Debug, Clone)]
pub struct PeerRow {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub ip: String,
    pub port: i64,
    pub token: String,
    pub last_seen: i64,
    pub last_sync: i64,
    pub last_pushed_seq: i64,
}

pub struct Db {
    conn: Mutex<Connection>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Db {
    pub fn open(path: &Path) -> Result<Db, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS segments(
               rowid INTEGER PRIMARY KEY AUTOINCREMENT,
               origin_device TEXT NOT NULL,
               origin_seq INTEGER NOT NULL,
               app_key TEXT NOT NULL,
               app_name TEXT NOT NULL,
               exe TEXT,
               domain TEXT,
               title TEXT,
               category TEXT NOT NULL,
               kind TEXT NOT NULL,
               started_at INTEGER NOT NULL,
               ended_at INTEGER NOT NULL,
               UNIQUE(origin_device, origin_seq)
             );
             CREATE INDEX IF NOT EXISTS idx_segments_time ON segments(ended_at);
             CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS ignored(app_key TEXT PRIMARY KEY, app_name TEXT, category TEXT);
             CREATE TABLE IF NOT EXISTS allowed(app_key TEXT PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS goals(category TEXT PRIMARY KEY, minutes INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS cooldowns(
               id TEXT PRIMARY KEY, label TEXT NOT NULL, target_key TEXT NOT NULL,
               until INTEGER NOT NULL, origin TEXT NOT NULL, cancelled INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS peers(
               id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'android',
               ip TEXT NOT NULL, port INTEGER NOT NULL DEFAULT 49871, token TEXT NOT NULL,
               last_seen INTEGER NOT NULL DEFAULT 0, last_sync INTEGER NOT NULL DEFAULT 0,
               last_pushed_seq INTEGER NOT NULL DEFAULT 0
             );",
        )
        .map_err(|e| e.to_string())?;
        let db = Db { conn: Mutex::new(conn) };
        db.seed_defaults();
        Ok(db)
    }

    fn seed_defaults(&self) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT OR IGNORE INTO goals(category, minutes) VALUES
             ('entertainment',60),('learning',60),('work',240),('social',60)",
            [],
        );
        // No phantom seeds: default exclusion comes from pattern matching at
        // snapshot time, so the tracking list only shows apps actually seen.
        // Clean up seed rows written by earlier versions for apps that were
        // never actually used (no segments), keeping real ones.
        let _ = conn.execute(
            "DELETE FROM ignored WHERE app_key IN (
             'exe:adhan.exe','exe:adan.exe','exe:explorer.exe','exe:searchhost.exe',
             'exe:clock.exe','exe:timer.exe','exe:systemsettings.exe','exe:pickerhost.exe',
             'exe:taskmgr.exe','exe:calculatorapp.exe','exe:control.exe','exe:regedit.exe',
             'exe:msiexec.exe')
             AND app_key NOT IN (SELECT DISTINCT app_key FROM segments)",
            [],
        );
        drop(conn);
        if self.get_setting("device_id").is_none() {
            let id = uuid::Uuid::new_v4().to_string();
            self.set_setting("device_id", &id);
        }
        if self.get_setting("pairing_code").is_none() {
            self.set_setting("pairing_code", &new_pairing_code());
        }
    }

    pub fn device_id(&self) -> String {
        self.get_setting("device_id").unwrap_or_else(|| "desktop".into())
    }

    pub fn device_name(&self) -> String {
        std::env::var("COMPUTERNAME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|s| format!("PC — {}", s))
            .unwrap_or_else(|| "PC — Windows".into())
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        );
    }

    pub fn idle_threshold_sec(&self) -> i64 {
        self.get_setting("idle_sec").and_then(|v| v.parse().ok()).unwrap_or(90)
    }

    pub fn store_titles(&self) -> bool {
        self.get_setting("store_titles").map(|v| v == "true").unwrap_or(true)
    }

    pub fn retention_days(&self) -> i64 {
        self.get_setting("retention_days").and_then(|v| v.parse().ok()).unwrap_or(90)
    }

    pub fn ignored_keys(&self) -> HashSet<String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT app_key FROM ignored").unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn set_ignored(&self, app_key: &str, app_name: &str, category: &str, ignored: bool) {
        let conn = self.conn.lock().unwrap();
        if ignored {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO ignored(app_key, app_name, category) VALUES(?1,?2,?3)",
                params![app_key, app_name, category],
            );
        } else {
            let _ = conn.execute("DELETE FROM ignored WHERE app_key=?1", [app_key]);
        }
    }

    /// Explicitly allowed keys: apps the user re-enabled even though they
    /// match a default-exclusion pattern.
    pub fn allowed_keys(&self) -> HashSet<String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare("SELECT app_key FROM allowed") {
            Ok(s) => s,
            Err(_) => return HashSet::new(),
        };
        let rows = match stmt.query_map([], |r| r.get::<_, String>(0)) {
            Ok(r) => r,
            Err(_) => return HashSet::new(),
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn set_allowed(&self, app_key: &str, allowed: bool) {
        let conn = self.conn.lock().unwrap();
        if allowed {
            let _ = conn.execute("INSERT OR IGNORE INTO allowed(app_key) VALUES(?1)", [app_key]);
        } else {
            let _ = conn.execute("DELETE FROM allowed WHERE app_key=?1", [app_key]);
        }
    }

    pub fn known_ignored(&self) -> Vec<(String, String, String)> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT app_key, COALESCE(app_name,''), COALESCE(category,'other') FROM ignored").unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn insert_local_segment(&self, seg: &mut Segment) {
        let device = self.device_id();
        seg.origin_device = device.clone();
        let conn = self.conn.lock().unwrap();
        let seq: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(origin_seq),0)+1 FROM segments WHERE origin_device=?1",
                [&device],
                |r| r.get(0),
            )
            .unwrap_or(1);
        seg.origin_seq = seq;
        let _ = conn.execute(
            "INSERT OR IGNORE INTO segments(origin_device,origin_seq,app_key,app_name,exe,domain,title,category,kind,started_at,ended_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![seg.origin_device, seg.origin_seq, seg.app_key, seg.app_name, seg.exe, seg.domain, seg.title, seg.category, seg.kind, seg.started_at, seg.ended_at],
        );
    }

    pub fn insert_remote_segments(&self, segs: &[Segment]) {
        let conn = self.conn.lock().unwrap();
        for s in segs {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO segments(origin_device,origin_seq,app_key,app_name,exe,domain,title,category,kind,started_at,ended_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![s.origin_device, s.origin_seq, s.app_key, s.app_name, s.exe, s.domain, s.title, s.category, s.kind, s.started_at, s.ended_at],
            );
        }
    }

    fn map_segment(r: &rusqlite::Row) -> rusqlite::Result<Segment> {
        Ok(Segment {
            origin_device: r.get(0)?,
            origin_seq: r.get(1)?,
            app_key: r.get(2)?,
            app_name: r.get(3)?,
            exe: r.get(4)?,
            domain: r.get(5)?,
            title: r.get(6)?,
            category: r.get(7)?,
            kind: r.get(8)?,
            started_at: r.get(9)?,
            ended_at: r.get(10)?,
        })
    }

    const SEG_COLS: &'static str =
        "origin_device,origin_seq,app_key,app_name,exe,domain,title,category,kind,started_at,ended_at";

    pub fn segments_since(&self, since_ms: i64) -> Vec<Segment> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(&format!("SELECT {} FROM segments WHERE ended_at>=?1 ORDER BY started_at", Self::SEG_COLS))
            .unwrap();
        let rows = stmt.query_map([since_ms], Self::map_segment).unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn local_segments_after(&self, after_seq: i64) -> Vec<Segment> {
        let device = self.device_id();
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM segments WHERE origin_device=?1 AND origin_seq>?2 ORDER BY origin_seq LIMIT 2000",
                Self::SEG_COLS
            ))
            .unwrap();
        let rows = stmt.query_map(params![device, after_seq], Self::map_segment).unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn max_seq_by_origin(&self) -> std::collections::HashMap<String, i64> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT origin_device, MAX(origin_seq) FROM segments GROUP BY origin_device").unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn distinct_apps(&self) -> Vec<(String, String, String)> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT app_key, MIN(app_name), MIN(category) FROM segments GROUP BY app_key ORDER BY app_key")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn upsert_cooldown(&self, c: &CooldownRow) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO cooldowns(id,label,target_key,until,origin,cancelled) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET label=excluded.label,target_key=excluded.target_key,until=excluded.until,cancelled=excluded.cancelled",
            params![c.id, c.label, c.target_key, c.until, c.origin, if c.cancelled { 1 } else { 0 }],
        );
    }

    pub fn cancel_cooldown(&self, id: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("UPDATE cooldowns SET cancelled=1 WHERE id=?1", [id]);
    }

    pub fn cooldowns(&self) -> Vec<CooldownRow> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id,label,target_key,until,origin,cancelled FROM cooldowns ORDER BY until DESC")
            .unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok(CooldownRow {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    target_key: r.get(2)?,
                    until: r.get(3)?,
                    origin: r.get(4)?,
                    cancelled: r.get::<_, i64>(5)? != 0,
                })
            })
            .unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn active_cooldowns(&self) -> Vec<CooldownRow> {
        let now = now_ms();
        self.cooldowns().into_iter().filter(|c| !c.cancelled && c.until > now).collect()
    }

    pub fn goals(&self) -> Vec<(String, i64)> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT category, minutes FROM goals ORDER BY category").unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn set_goal(&self, category: &str, minutes: i64) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO goals(category,minutes) VALUES(?1,?2) ON CONFLICT(category) DO UPDATE SET minutes=excluded.minutes",
            params![category, minutes],
        );
    }

    pub fn upsert_peer(&self, p: &PeerRow) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO peers(id,name,kind,ip,port,token,last_seen,last_sync,last_pushed_seq) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name,kind=excluded.kind,ip=excluded.ip,port=excluded.port,
               token=excluded.token,last_seen=MAX(peers.last_seen,excluded.last_seen),last_sync=MAX(peers.last_sync,excluded.last_sync)",
            params![p.id, p.name, p.kind, p.ip, p.port, p.token, p.last_seen, p.last_sync, p.last_pushed_seq],
        );
    }

    pub fn peers(&self) -> Vec<PeerRow> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id,name,kind,ip,port,token,last_seen,last_sync,last_pushed_seq FROM peers ORDER BY name")
            .unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok(PeerRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    kind: r.get(2)?,
                    ip: r.get(3)?,
                    port: r.get(4)?,
                    token: r.get(5)?,
                    last_seen: r.get(6)?,
                    last_sync: r.get(7)?,
                    last_pushed_seq: r.get(8)?,
                })
            })
            .unwrap();
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn peer_by_id(&self, id: &str) -> Option<PeerRow> {
        self.peers().into_iter().find(|p| p.id == id)
    }

    pub fn touch_peer(&self, id: &str, ip: &str, seen_ms: i64, sync_ms: Option<i64>) {
        let conn = self.conn.lock().unwrap();
        if let Some(sync) = sync_ms {
            let _ = conn.execute(
                "UPDATE peers SET last_seen=?2, last_sync=?3, ip=?4 WHERE id=?1",
                params![id, seen_ms, sync, ip],
            );
        } else {
            let _ = conn.execute("UPDATE peers SET last_seen=?2, ip=?3 WHERE id=?1", params![id, seen_ms, ip]);
        }
    }

    pub fn set_peer_pushed_seq(&self, id: &str, seq: i64) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("UPDATE peers SET last_pushed_seq=MAX(last_pushed_seq,?2) WHERE id=?1", params![id, seq]);
    }

    pub fn prune(&self) {
        let cutoff = now_ms() - self.retention_days().max(1) * 86_400_000;
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM segments WHERE ended_at<?1", [cutoff]);
        let _ = conn.execute("DELETE FROM cooldowns WHERE until<?1 AND cancelled=1", [cutoff]);
    }
}

pub fn new_pairing_code() -> String {
    let n = (now_ms() as u64).wrapping_mul(2654435761) % 1_000_000;
    format!("{:06}", n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_db_roundtrip_and_idempotent_remote() {
        let db = Db::open(Path::new(":memory:")).unwrap();
        let mut seg = Segment {
            origin_device: String::new(),
            origin_seq: 0,
            app_key: "exe:code.exe".into(),
            app_name: "VS Code".into(),
            exe: Some("code.exe".into()),
            domain: None,
            title: None,
            category: "work".into(),
            kind: "foreground".into(),
            started_at: 1000,
            ended_at: 61000,
        };
        db.insert_local_segment(&mut seg);
        assert_eq!(seg.origin_seq, 1);
        db.insert_remote_segments(&[seg.clone()]);
        db.insert_remote_segments(&[seg.clone()]);
        let rows = db.segments_since(0);
        assert_eq!(rows.len(), 1);
    }
}
