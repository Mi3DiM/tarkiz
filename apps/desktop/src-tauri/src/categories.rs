use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Learning,
    Work,
    Entertainment,
    Social,
    Tools,
    Other,
}

impl Category {
    pub fn as_str(&self) -> &'static str {
        match self {
            Category::Learning => "learning",
            Category::Work => "work",
            Category::Entertainment => "entertainment",
            Category::Social => "social",
            Category::Tools => "tools",
            Category::Other => "other",
        }
    }
    pub fn from_str(s: &str) -> Category {
        match s {
            "learning" => Category::Learning,
            "work" => Category::Work,
            "entertainment" => Category::Entertainment,
            "social" => Category::Social,
            "tools" => Category::Tools,
            _ => Category::Other,
        }
    }
    pub fn color(&self) -> &'static str {
        match self {
            Category::Learning => "#2e9e6b",
            Category::Work => "#3b82c4",
            Category::Entertainment => "#e0713a",
            Category::Social => "#9b6dd6",
            Category::Tools => "#8a94a6",
            Category::Other => "#6b7a8d",
        }
    }
}

const BROWSERS: &[&str] = &["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe"];

pub fn is_browser(exe_lower: &str) -> bool {
    BROWSERS.contains(&exe_lower)
}

pub fn category_for_domain(domain: &str) -> Category {
    let d = domain.to_lowercase();
    let has = |s: &str| d.contains(s);
    if has("youtube") || has("youtu.be") || has("netflix") || has("twitch") || has("vimeo") || has("tiktok") || has("spotify") {
        Category::Entertainment
    } else if has("github") || has("stackoverflow") || has("wikipedia") || has("khanacademy") || has("coursera")
        || has("udemy") || has("edx.org") || has("developer.mozilla") || has("arxiv") || has("duolingo")
    {
        Category::Learning
    } else if has("mail.google") || has("docs.google") || has("linkedin") || has("slack") || has("notion")
        || has("linear.app") || has("figma") || has("atlassian") || has("outlook")
    {
        Category::Work
    } else if has("facebook") || has("instagram") || has("x.com") || has("twitter") || has("reddit") || has("whatsapp") || has("telegram") {
        Category::Social
    } else {
        Category::Other
    }
}

pub fn pretty_domain(domain: &str) -> String {
    let d = domain.to_lowercase();
    if d.contains("youtube") || d.contains("youtu.be") {
        "YouTube".into()
    } else if d.contains("github") {
        "GitHub".into()
    } else if d.contains("facebook") {
        "Facebook".into()
    } else if d.contains("instagram") {
        "Instagram".into()
    } else if d.contains("netflix") {
        "Netflix".into()
    } else if d.contains("wikipedia") {
        "Wikipedia".into()
    } else {
        let base = d.strip_prefix("www.").unwrap_or(&d);
        let host = base.split('.').next().unwrap_or(base);
        let mut chars = host.chars();
        match chars.next() {
            Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
            None => domain.to_string(),
        }
    }
}

/// Guess the site from a browser window title when no extension is present.
/// Returns None for generic titles — those stay attributed to the browser app
/// (labelled as an estimate in the UI), never as a false "playing" claim.
pub fn guess_domain_from_title(title: &str) -> Option<String> {
    let t = title.to_lowercase();
    // YouTube window titles look like: "<video title> - YouTube"
    if t.ends_with("- youtube") || t.ends_with("· youtube") || t.contains("youtube") && t.contains(" - ") {
        return Some("youtube.com".to_string());
    }
    if t.contains("github") && (t.contains('·') || t.starts_with("github")) {
        return Some("github.com".to_string());
    }
    None
}

pub fn category_for_exe(exe_lower: &str) -> Category {
    match exe_lower {
        "code.exe" | "devenv.exe" | "idea64.exe" | "studio64.exe" | "pycharm64.exe" | "winword.exe"
        | "excel.exe" | "powerpnt.exe" | "outlook.exe" | "ms-teams.exe" | "slack.exe" | "notion.exe"
        | "obsidian.exe" | "figma.exe" | "sublime_text.exe" | "photoshop.exe" | "illustrator.exe" => Category::Work,
        "spotify.exe" | "vlc.exe" | "steam.exe" | "netflix.exe" | "youtube.exe" | "ytmusic.exe" | "kodi.exe"
        | "mpv.exe" | "wmplayer.exe" => Category::Entertainment,
        "whatsapp.exe" | "whatsapp.root.exe" | "telegram.exe" | "discord.exe" | "skype.exe" | "signal.exe" => Category::Social,
        "calculator.exe" | "clock.exe" | "mspaint.exe" | "wordpad.exe" | "snippingtool.exe" => Category::Tools,
        _ => {
            if is_browser(exe_lower) {
                Category::Other
            } else if exe_lower.contains("learn") || exe_lower.contains("kindle") {
                Category::Learning
            } else {
                Category::Other
            }
        }
    }
}

pub fn pretty_exe_name(exe: &str) -> String {
    let lower = exe.to_lowercase();
    // Official/branded names that generic capitalization gets wrong.
    if lower.contains("opencode") {
        return "OpenCode".into();
    }
    if lower.contains("whatsapp") {
        return "WhatsApp".into();
    }
    match lower.as_str() {
        "chrome.exe" => "Google Chrome".into(),
        "doit.exe" => "DoIt".into(),
        "msedge.exe" => "Microsoft Edge".into(),
        "firefox.exe" => "Firefox".into(),
        "brave.exe" => "Brave".into(),
        "systemsettings.exe" => "Settings".into(),
        "calculatorapp.exe" => "Calculator".into(),
        "control.exe" => "Control Panel".into(),
        "taskmgr.exe" => "Task Manager".into(),
        "regedit.exe" => "Registry Editor".into(),
        "pickerhost.exe" => "File Picker".into(),
        "msiexec.exe" => "Windows Installer".into(),
        "mmc.exe" => "Management Console".into(),
        "explorer.exe" => "File Explorer".into(),
        "code.exe" => "VS Code".into(),
        "devenv.exe" => "Visual Studio".into(),
        "winword.exe" => "Word".into(),
        "excel.exe" => "Excel".into(),
        "powerpnt.exe" => "PowerPoint".into(),
        "outlook.exe" => "Outlook".into(),
        "spotify.exe" => "Spotify".into(),
        "vlc.exe" => "VLC".into(),
        "discord.exe" => "Discord".into(),
        "telegram.exe" => "Telegram".into(),
        "whatsapp.exe" => "WhatsApp".into(),
        "notion.exe" => "Notion".into(),
        "obsidian.exe" => "Obsidian".into(),
        _ => {
            // Generic cleanup: strip ".exe", ".root" (UWP full-trust stubs
            // like WhatsApp.Root.exe) and a trailing "-desktop", then
            // capitalize the first letter only ("zoom" -> "Zoom").
            let mut stem = lower.strip_suffix(".exe").unwrap_or(&lower).to_string();
            if let Some(s) = stem.strip_suffix(".root") {
                stem = s.to_string();
            }
            if let Some(s) = stem.strip_suffix("-desktop") {
                stem = s.to_string();
            }
            stem.chars().next().map(|c| c.to_uppercase().collect::<String>() + &stem[c.len_utf8()..]).unwrap_or_else(|| exe.to_string())
        }
    }
}

/// Apps that are excluded by default: prayer/Adhan, timers/clocks, file manager,
/// and Windows shell components. Users can re-enable any of them in Settings.
pub fn is_default_ignored_exe(exe_lower: &str) -> bool {
    // Secondary/system utilities (instrumental, short-burst, goal-directed
    // use — not distraction): excluded from tracking by default, but the user
    // can re-enable any of them in Settings. See docs/SECONDARY-APPS.md.
    const SUBSTRINGS: &[&str] = &[
        "tarkiz", "adhan", "adan.exe", "athaan", "muezzin", "prayer", "salah", "muslimpro", "athkar", "timer", "countdown",
        "explorer.exe", "searchhost", "searchapp", "startmenuexperiencehost", "shellexperiencehost",
        "textinputhost", "lockapp", "applicationframehost", "runtimebroker", "dwm.exe", "csrss",
        "fontdrvhost", "sihost", "taskhostw", "winlogon", "userinit", "ctfmon", "smartscreen",
        "securityhealth", "microsoftstart", "widgetservice", "widgets.exe",
        // Settings / control / diagnostics / installers / pickers
        "pickerhost", "systemsettings", "control.exe", "taskmgr", "regedit", "mmc.exe",
        "msiexec", "trustedinstaller", "setup.exe", "install.exe", "consent.exe",
        "credentialuibroker", "dllhost.exe", "wmiprvse",
    ];
    SUBSTRINGS.iter().any(|s| exe_lower.contains(s))
}

/// One real-world app that may appear under several platform keys
/// (Windows exe, Android package). Display/aggregation merge these into a
/// single entry with the official name — no duplicate Chrome/WhatsApp rows.
pub struct CanonicalApp {
    pub id: &'static str,
    pub name: &'static str,
    pub exes: &'static [&'static str],
    pub pkgs: &'static [&'static str],
}

pub const CANONICAL_APPS: &[CanonicalApp] = &[
    CanonicalApp { id: "app:chrome", name: "Google Chrome", exes: &["chrome.exe"], pkgs: &["com.android.chrome"] },
    CanonicalApp { id: "app:edge", name: "Microsoft Edge", exes: &["msedge.exe"], pkgs: &["com.microsoft.edge"] },
    CanonicalApp { id: "app:firefox", name: "Mozilla Firefox", exes: &["firefox.exe"], pkgs: &["org.mozilla.firefox"] },
    CanonicalApp { id: "app:whatsapp", name: "WhatsApp", exes: &["whatsapp.exe", "whatsapp.root.exe"], pkgs: &["com.whatsapp", "com.whatsapp.w4b"] },
    CanonicalApp { id: "app:telegram", name: "Telegram", exes: &["telegram.exe"], pkgs: &["org.telegram.messenger"] },
    CanonicalApp { id: "app:spotify", name: "Spotify", exes: &["spotify.exe"], pkgs: &["com.spotify.music"] },
    CanonicalApp { id: "app:discord", name: "Discord", exes: &["discord.exe"], pkgs: &["com.discord"] },
    CanonicalApp { id: "app:vscode", name: "VS Code", exes: &["code.exe"], pkgs: &[] },
    CanonicalApp { id: "app:youtube", name: "YouTube", exes: &["youtube.exe"], pkgs: &["com.google.android.youtube"] },
];

pub fn canonical_for_key(key: &str) -> Option<&'static CanonicalApp> {
    if let Some(exe) = key.strip_prefix("exe:") {
        let l = exe.to_lowercase();
        return CANONICAL_APPS.iter().find(|c| c.exes.contains(&l.as_str()));
    }
    if let Some(pkg) = key.strip_prefix("pkg:") {
        let l = pkg.to_lowercase();
        return CANONICAL_APPS.iter().find(|c| c.pkgs.contains(&l.as_str()));
    }
    None
}

pub fn canonical_by_id(id: &str) -> Option<&'static CanonicalApp> {
    CANONICAL_APPS.iter().find(|c| c.id == id)
}

pub fn canonical_variant_keys(c: &CanonicalApp) -> Vec<String> {
    let mut out: Vec<String> = c.exes.iter().map(|e| format!("exe:{e}")).collect();
    out.extend(c.pkgs.iter().map(|p| format!("pkg:{p}")));
    out
}

/// Android packages excluded by default (secondary system utilities).
/// Mirrors Categories.kt isDefaultIgnored.
pub fn is_default_ignored_pkg(pkg_lower: &str) -> bool {
    if pkg_lower == "com.android.settings"
        || pkg_lower.starts_with("com.miui.securitycenter")
        || pkg_lower.starts_with("com.android.systemui")
    {
        return true;
    }
    const SUBSTRINGS: &[&str] = &[
        "adhan", "adan", "athaan", "muezzin", "prayer", "salah", "muslimpro", "athkar",
        "timer", "countdown", "stopwatch", "alarmclock", "clock", "calculator",
        "fileexplorer", "documentsui", "filemanager",
        "launcher", "inputmethod", "systemui", "permissioncontroller",
        "securitycenter", "packageinstaller",
    ];
    SUBSTRINGS.iter().any(|s| pkg_lower.contains(s))
}

pub fn icon_for(key: &str, name: &str) -> String {
    if key.starts_with("domain:") {
        let d = &key["domain:".len()..];
        if d.contains("youtube") || d.contains("youtu.be") {
            return "YT".into();
        }
        if d.contains("github") {
            return "GH".into();
        }
        if d.contains("facebook") {
            return "FB".into();
        }
        if d.contains("instagram") {
            return "IG".into();
        }
        if d.contains("netflix") {
            return "NF".into();
        }
        if d.contains("wikipedia") {
            return "WK".into();
        }
    }
    let cleaned: String = name.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    match parts.len() {
        0 => "•".into(),
        1 => parts[0].chars().take(2).collect(),
        _ => parts.iter().take(2).filter_map(|p| p.chars().next()).collect(),
    }
}

const PALETTE: &[&str] = &["#2e9e6b", "#3b82c4", "#e0713a", "#9b6dd6", "#c2517a", "#4a90a4", "#b7791f", "#5a7d4f"];

pub fn color_for_key(key: &str) -> &'static str {
    let mut h: u32 = 0;
    for b in key.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u32);
    }
    PALETTE[(h as usize) % PALETTE.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_is_entertainment_everywhere() {
        assert_eq!(category_for_domain("www.youtube.com"), Category::Entertainment);
        assert_eq!(category_for_domain("youtu.be"), Category::Entertainment);
        assert_eq!(category_for_exe("youtube.exe"), Category::Entertainment);
    }

    #[test]
    fn adhan_and_explorer_ignored_by_default() {
        assert!(is_default_ignored_exe("adhan.exe"));
        assert!(is_default_ignored_exe("adan.exe"));
        assert!(is_default_ignored_exe("explorer.exe"));
        assert!(is_default_ignored_exe("searchhost.exe"));
        assert!(!is_default_ignored_exe("code.exe"));
        assert!(!is_default_ignored_exe("chrome.exe"));
    }

    #[test]
    fn official_names() {
        assert_eq!(pretty_exe_name("opencode-desktop.exe"), "OpenCode");
        assert_eq!(pretty_exe_name("WhatsApp.Root.exe"), "WhatsApp");
        assert_eq!(pretty_exe_name("doit.exe"), "DoIt");
        assert_eq!(pretty_exe_name("chrome.exe"), "Google Chrome");
        assert_eq!(pretty_exe_name("zoom.exe"), "Zoom");
    }

    #[test]
    fn secondary_utilities_ignored() {
        for exe in ["pickerhost.exe", "systemsettings.exe", "taskmgr.exe", "msiexec.exe", "vscodeusersetup.exe", "uninstall.exe"] {
            assert!(is_default_ignored_exe(exe), "{exe} should be secondary");
        }
    }

    #[test]
    fn guess_youtube_title_without_extension() {
        assert_eq!(guess_domain_from_title("درس الرياضيات - YouTube"), Some("youtube.com".into()));
        assert_eq!(guess_domain_from_title("Some random window"), None);
    }
}
