use crate::categories;
use crate::db::Segment;
use crate::state::{ExtensionState, Inner, LiveState};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transition {
    Start,
    Continue,
    Switch,
}

/// Pure decision used by the sampling loop (unit-tested).
pub fn transition(current: Option<&(String, String)>, sample_key: &str, sample_kind: &str) -> Transition {
    match current {
        None => Transition::Start,
        Some((k, kind)) if k == sample_key && kind == sample_kind => Transition::Continue,
        Some(_) => Transition::Switch,
    }
}

pub fn segment_seconds(started_ms: i64, ended_ms: i64) -> i64 {
    ((ended_ms - started_ms) / 1000).max(0)
}

#[derive(Clone)]
struct Current {
    key: String,
    name: String,
    exe: Option<String>,
    domain: Option<String>,
    title: Option<String>,
    category: String,
    kind: String,
    started_ms: i64,
}

impl Current {
    fn identity(&self) -> (String, String) {
        (self.key.clone(), self.kind.clone())
    }
    fn flush(&self, db: &crate::db::Db, ended_ms: i64) {
        if ended_ms <= self.started_ms {
            return;
        }
        let mut seg = Segment {
            origin_device: String::new(),
            origin_seq: 0,
            app_key: self.key.clone(),
            app_name: self.name.clone(),
            exe: self.exe.clone(),
            domain: self.domain.clone(),
            title: self.title.clone(),
            category: self.category.clone(),
            kind: self.kind.clone(),
            started_at: self.started_ms,
            ended_at: ended_ms,
        };
        db.insert_local_segment(&mut seg);
    }
    fn live(&self) -> LiveState {
        LiveState {
            key: self.key.clone(),
            name: self.name.clone(),
            detail: self.title.clone().or_else(|| self.domain.clone()),
            kind: self.kind.clone(),
            started_at: self.started_ms,
            category: self.category.clone(),
            icon: categories::icon_for(&self.key, &self.name),
            color: self.category_color(),
        }
    }
    fn category_color(&self) -> String {
        categories::Category::from_str(&self.category).color().to_string()
    }
}

fn normalize_domain(raw: &str) -> String {
    let d = raw.trim().to_lowercase();
    let d = d.split('/').next().unwrap_or(&d).to_string();
    d.strip_prefix("www.").unwrap_or(&d).to_string()
}

pub async fn run_loop(state: Arc<Inner>) {
    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut current: Option<Current> = None;

    loop {
        ticker.tick().await;
        let now_ms = chrono::Utc::now().timestamp_millis();
        let threshold = state.db.idle_threshold_sec();
        let store_titles = state.db.store_titles();

        let idle_sec = idle_seconds().unwrap_or(0);
        let last_input_ms = now_ms - idle_sec * 1000;
        let locked = is_locked();
        let sample = sample_foreground();

        if locked || idle_sec > threshold || sample.is_none() {
            if let Some(cur) = current.take() {
                let ended = if idle_sec > threshold { last_input_ms } else { now_ms };
                cur.flush(&state.db, ended);
            }
            if let Ok(mut live) = state.live.lock() {
                *live = None;
            }
            continue;
        }

        let sample = sample.unwrap();
        let exe_key = format!("exe:{}", sample.exe_lower);
        let ignored = state.db.ignored_keys();
        // Record secondary/system apps too (snapshot layers filter them from
        // totals by default) so they appear in the tracking list and can be
        // re-enabled. Only our own window and explicitly ignored apps skip.
        if sample.exe_lower.contains("tarkiz")
            || (ignored.contains(&exe_key) && !categories::is_browser(&sample.exe_lower))
        {
            if let Some(cur) = current.take() {
                cur.flush(&state.db, now_ms);
            }
            if let Ok(mut live) = state.live.lock() {
                *live = None;
            }
            continue;
        }

        // Build the identity for this second.
        let ext: ExtensionState = state.ext.lock().map(|g| g.clone()).unwrap_or_default();
        let ext_fresh = ext.active && now_ms - ext.updated_ms < 15_000 && !ext.domain.is_empty();
        let is_browser = categories::is_browser(&sample.exe_lower);
        let title_opt = if store_titles && !sample.title.trim().is_empty() {
            Some(sample.title.clone())
        } else {
            None
        };

        let identity: Current = if is_browser && ext_fresh {
            let domain = normalize_domain(&ext.domain);
            let kind = if ext.playing { "playing" } else { "browsing" }.to_string();
            let title = if store_titles && !ext.title.is_empty() {
                Some(ext.title.clone())
            } else {
                None
            };
            Current {
                category: categories::category_for_domain(&domain).as_str().to_string(),
                key: format!("domain:{}", domain),
                name: categories::pretty_domain(&domain),
                exe: Some(sample.exe_name.clone()),
                domain: Some(domain),
                title,
                kind,
                started_ms: now_ms,
            }
        } else if is_browser {
            if let Some(domain) = categories::guess_domain_from_title(&sample.title) {
                Current {
                    category: categories::category_for_domain(&domain).as_str().to_string(),
                    key: format!("domain:{}", domain),
                    name: categories::pretty_domain(&domain),
                    exe: Some(sample.exe_name.clone()),
                    domain: Some(domain),
                    title: title_opt,
                    kind: "browsing".into(),
                    started_ms: now_ms,
                }
            } else {
                Current {
                    category: categories::category_for_exe(&sample.exe_lower).as_str().to_string(),
                    key: exe_key.clone(),
                    name: categories::pretty_exe_name(&sample.exe_name),
                    exe: Some(sample.exe_name.clone()),
                    domain: None,
                    title: title_opt,
                    kind: "browsing".into(),
                    started_ms: now_ms,
                }
            }
        } else {
            Current {
                category: categories::category_for_exe(&sample.exe_lower).as_str().to_string(),
                key: exe_key.clone(),
                name: categories::pretty_exe_name(&sample.exe_name),
                exe: Some(sample.exe_name.clone()),
                domain: None,
                title: title_opt,
                kind: "foreground".into(),
                started_ms: now_ms,
            }
        };

        // Browser domains can also be user-ignored (e.g. domain:youtube.com).
        if ignored.contains(&identity.key) {
            if let Some(cur) = current.take() {
                cur.flush(&state.db, now_ms);
            }
            if let Ok(mut live) = state.live.lock() {
                *live = None;
            }
            continue;
        }

        let cur_identity = current.as_ref().map(|c| c.identity());
        match transition(cur_identity.as_ref(), &identity.key, &identity.kind) {
            Transition::Start => {
                current = Some(identity);
            }
            Transition::Switch => {
                if let Some(old) = current.take() {
                    old.flush(&state.db, now_ms);
                }
                current = Some(identity);
            }
            Transition::Continue => {
                let mut split = false;
                if let Some(cur) = current.as_mut() {
                    // Refresh detail (new video title etc.) without splitting.
                    cur.title = identity.title.clone();
                    if now_ms - cur.started_ms >= 10_000 {
                        cur.flush(&state.db, now_ms);
                        cur.started_ms = now_ms;
                        split = true;
                    }
                }
                if current.is_none() {
                    current = Some(identity);
                }
                let _ = split;
            }
        }

        if let (Some(cur), Ok(mut live)) = (current.as_ref(), state.live.lock()) {
            *live = Some(cur.live());
        }
    }
}

// ---------------------------------------------------------------------------
// Windows sampling
// ---------------------------------------------------------------------------

pub struct Sample {
    pub exe_lower: String,
    pub exe_name: String,
    pub title: String,
}

#[cfg(windows)]
pub fn sample_foreground() -> Option<Sample> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };

    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut rect = windows::Win32::Foundation::RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        if rect.right - rect.left < 8 || rect.bottom - rect.top < 8 {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        // Window title
        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };
        // Executable name from PID
        let exe_name = exe_name_for_pid(pid).unwrap_or_else(|| {
            let _ = (OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT(0));
            format!("pid{}.exe", pid)
        });
        let exe_lower = exe_name.to_lowercase();
        Some(Sample { exe_lower, exe_name, title })
    }
}

#[cfg(windows)]
fn exe_name_for_pid(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(handle, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);
        res.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(|s| s.to_string())
    }
}

#[cfg(not(windows))]
pub fn sample_foreground() -> Option<Sample> {
    None
}

#[cfg(windows)]
pub fn idle_seconds() -> Option<i64> {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if !GetLastInputInfo(&mut info).as_bool() {
            return None;
        }
        let now_tick = GetTickCount();
        let idle_ms = now_tick.wrapping_sub(info.dwTime);
        Some((idle_ms / 1000) as i64)
    }
}

#[cfg(not(windows))]
pub fn idle_seconds() -> Option<i64> {
    Some(0)
}

#[cfg(windows)]
pub fn is_locked() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::StationsAndDesktops::{
        OpenInputDesktop, DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS,
    };
    unsafe {
        // If we cannot open the input desktop, a secure desktop (lock/UAC) is up.
        // Additionally, when locked, the foreground process is LockApp/logon UI,
        // which the tracker ignores by default — belt and braces.
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(0x0001)) {
            Ok(hdesk) => {
                let _ = CloseHandle(HANDLE(hdesk.0));
                false
            }
            Err(_) => true,
        }
    }
}

#[cfg(not(windows))]
pub fn is_locked() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions() {
        let cur = ("exe:code.exe".to_string(), "foreground".to_string());
        assert_eq!(transition(Some(&cur), "exe:code.exe", "foreground"), Transition::Continue);
        assert_eq!(transition(Some(&cur), "exe:code.exe", "playing"), Transition::Switch);
        assert_eq!(transition(Some(&cur), "domain:youtube.com", "playing"), Transition::Switch);
        assert_eq!(transition(None, "exe:code.exe", "foreground"), Transition::Start);
    }

    #[test]
    fn segment_seconds_clamps() {
        assert_eq!(segment_seconds(1000, 61000), 60);
        assert_eq!(segment_seconds(61000, 1000), 0);
    }
}
