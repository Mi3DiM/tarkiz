use crate::db::Db;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct LiveState {
    pub key: String,
    pub name: String,
    pub detail: Option<String>,
    pub kind: String, // playing | browsing | foreground | paused
    pub started_at: i64,
    pub category: String,
    pub icon: String,
    pub color: String,
}

#[derive(Debug, Clone, Default)]
pub struct ExtensionState {
    pub domain: String,
    pub title: String,
    pub playing: bool,
    pub has_video: bool,
    pub audible: bool,
    pub active: bool,
    pub updated_ms: i64,
}

#[derive(Debug, Clone)]
pub struct Discovered {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub kind: String,
    pub seen_ms: i64,
}

pub struct Inner {
    /// Held for the process lifetime: a loopback bind acts as the
    /// single-instance lock (a second launch exits immediately).
    #[allow(dead_code)]
    pub _instance_lock: Option<std::net::TcpListener>,
    pub db: Db,
    pub live: Mutex<Option<LiveState>>,
    pub ext: Mutex<ExtensionState>,
    pub discovered: Mutex<Vec<Discovered>>,
    pub focus_until: Mutex<Option<i64>>,
    pub quitting: AtomicBool,
    pub pairing_code: Mutex<String>,
}
