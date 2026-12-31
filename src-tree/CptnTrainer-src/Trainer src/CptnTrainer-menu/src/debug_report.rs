// viseSOR — built on CptnTrainer (Copyright (C) 2025-2026 CptnMath, AGPL-3.0).
// Compact, privacy-sanitized debug report writer and ring-buffer event logger.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VERSION: &str = env!("VISESOR_VERSION");
pub const BUILD_ID: &str = env!("VISESOR_BUILD_ID");

const MAX_EVENTS: usize = 64;
const MAX_LOG_TAIL: usize = 192 * 1024;
const MAX_CRASH_TAIL: usize = 64 * 1024;
const MAX_REPORT_BYTES: usize = 1024 * 1024; // 1 MB hard cap (well under 5 MB)

static EVENTS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static SAVE_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn request_save() {
    SAVE_REQUESTED.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn take_save_request() -> bool {
    SAVE_REQUESTED.swap(false, std::sync::atomic::Ordering::SeqCst)
}

fn utc_now() -> (u64, u32) {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (d.as_secs(), d.subsec_millis())
}

fn format_utc_datetime(secs: u64) -> String {
    let z = secs / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        secs / 3600 % 24,
        secs / 60 % 60,
        secs % 60
    )
}

fn format_utc_stamp(secs: u64) -> String {
    let z = secs / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        secs / 3600 % 24,
        secs / 60 % 60,
        secs % 60
    )
}

/// Records an event (action, error, UI/input issue, page change) in memory and in viseSOR.log.
pub fn record_event(kind: &str, msg: &str) {
    let (secs, ms) = utc_now();
    let line = format!(
        "{:02}:{:02}:{:02}.{ms:03} [{kind}] {}",
        secs / 3600 % 24,
        secs / 60 % 60,
        secs % 60,
        sanitize(msg)
    );
    if let Ok(mut q) = EVENTS.try_lock() {
        if q.len() >= MAX_EVENTS {
            q.pop_front();
        }
        q.push_back(line.clone());
    }
    crate::logfile::line(&format!("visesor:{kind}: "), &sanitize(msg));
}

/// Strips Windows usernames from paths and redacts secret-looking lines.
pub fn sanitize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for line in input.split_inclusive('\n') {
        let lower = line.to_ascii_lowercase();
        let is_secret = ["token=", "password=", "secret=", "api_key=", "authorization:", "bearer "]
            .iter()
            .any(|k| lower.contains(k));
        if is_secret {
            out.push_str("[REDACTED]\n");
            continue;
        }
        out.push_str(&strip_windows_users(line));
    }
    if let Ok(u) = std::env::var("USERNAME") {
        let u = u.trim();
        if u.len() >= 2 {
            out = out.replace(&format!("\\{u}\\"), "\\%USERNAME%\\");
            out = out.replace(&format!("/{u}/"), "/%USERNAME%/");
        }
    }
    out
}

fn strip_windows_users(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut res = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        // Match \Users\<name> or /Users/<name> case-insensitively
        if i + 7 <= bytes.len()
            && (bytes[i] == b'\\' || bytes[i] == b'/')
            && bytes[i + 1..i + 6].eq_ignore_ascii_case(b"users")
            && (bytes[i + 6] == b'\\' || bytes[i + 6] == b'/')
        {
            let sep = bytes[i] as char;
            res.push(sep);
            res.push_str("Users");
            res.push(sep);
            let mut j = i + 7;
            while j < bytes.len()
                && bytes[j] != b'\\'
                && bytes[j] != b'/'
                && !bytes[j].is_ascii_whitespace()
                && bytes[j] != b'"'
                && bytes[j] != b'\''
            {
                j += 1;
            }
            if j > i + 7 {
                res.push_str("%USERNAME%");
            }
            i = j;
        } else {
            let ch = s[i..].chars().next().unwrap();
            res.push(ch);
            i += ch.len_utf8();
        }
    }
    res
}

pub fn report_dir() -> PathBuf {
    crate::settings::dir().join("reports")
}

pub struct Snapshot {
    pub active_page: String,
    pub breadcrumbs: String,
    pub layout: String,
    pub theme_preset: String,
    pub category_tint: bool,
    pub icon_style: String,
    pub scale: f32,
    pub opacity: f32,
    pub language: String,
    pub active_toggles: Vec<String>,
    pub recent_items: Vec<String>,
    pub skeleton: String,
    pub aimbot: String,
    pub teleport: String,
}

fn extract_game_build(log_text: &str) -> String {
    for line in log_text.lines().rev() {
        let l = line.to_ascii_lowercase();
        if l.contains("build") && (l.contains("gta") || l.contains("game") || l.contains("version") || l.contains("exe")) {
            return sanitize(line.trim());
        }
    }
    "unknown (not yet attached or not logged)".to_owned()
}

fn tail_file(path: &std::path::Path, max_bytes: usize) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let slice = if bytes.len() > max_bytes {
        let start = bytes.len() - max_bytes;
        let nl = bytes[start..].iter().position(|&b| b == b'\n').map_or(start, |p| start + p + 1);
        &bytes[nl..]
    } else {
        &bytes[..]
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

pub fn save_report(snap: &Snapshot) -> Result<PathBuf, String> {
    let (secs, _) = utc_now();
    let dir = report_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create report dir: {e}"))?;
    let file = dir.join(format!("viseSOR-debug-{}.txt", format_utc_stamp(secs)));

    let log_path = crate::settings::log_file();
    let log_tail = tail_file(&log_path, MAX_LOG_TAIL).unwrap_or_default();
    let game_build = extract_game_build(&log_tail);

    let mut body = String::with_capacity(16 * 1024);
    body.push_str("================================================================\n");
    body.push_str(&format!("viseSOR Debug Report — {VERSION} (build {BUILD_ID})\n"));
    body.push_str(&format!("Generated: {}\n", format_utc_datetime(secs)));
    body.push_str(&format!("Game build: {game_build}\n"));
    body.push_str("================================================================\n\n");

    body.push_str("## Menu State\n");
    body.push_str(&format!("Active page: {}\n", snap.active_page));
    body.push_str(&format!("Breadcrumbs: {}\n", snap.breadcrumbs));
    body.push_str(&format!("Layout: {}\n", snap.layout));
    body.push_str(&format!(
        "Theme: {} (category_tint={}, icons={})\n",
        snap.theme_preset, snap.category_tint, snap.icon_style
    ));
    body.push_str(&format!(
        "Scale: {:.2} | Opacity: {:.2} | Language: {}\n",
        snap.scale, snap.opacity, snap.language
    ));
    body.push_str(&format!(
        "Active toggles ({}): {}\n",
        snap.active_toggles.len(),
        if snap.active_toggles.is_empty() {
            "none".into()
        } else {
            snap.active_toggles.join(", ")
        }
    ));
    body.push_str(&format!(
        "Recent items ({}): {}\n\n",
        snap.recent_items.len(),
        if snap.recent_items.is_empty() {
            "none".into()
        } else {
            snap.recent_items.join(", ")
        }
    ));

    body.push_str("## Aimbot\n");
    body.push_str(&snap.aimbot);
    body.push_str("\n\n");

    body.push_str("## Waypoint teleport\n");
    body.push_str(&snap.teleport);
    body.push_str("\n\n");

    body.push_str("## Skeleton ESP and FOV circle\n");
    body.push_str(&snap.skeleton);
    body.push_str("\n\n");

    body.push_str("## Performance overlay\n");
    body.push_str(&crate::perf_hud::debug_report_section());
    body.push('\n');

    body.push_str("## Remembered features\n");
    body.push_str(&crate::remember::debug_report_section());
    body.push('\n');

    body.push_str("## Input blocking\n");
    body.push_str(&crate::knobs::input_barrier_report());
    body.push('\n');

    body.push_str("## Keybinds\n");
    body.push_str(&crate::keybinds::debug_report_section());
    body.push('\n');

    body.push_str("## Recent viseSOR Events\n");
    if let Ok(q) = EVENTS.try_lock() {
        if q.is_empty() {
            body.push_str("(no events recorded yet)\n");
        } else {
            for e in q.iter() {
                body.push_str(e);
                body.push('\n');
            }
        }
    }
    body.push('\n');

    body.push_str("## Settings (viseSOR-Setting.toml)\n");
    match std::fs::read_to_string(crate::settings::settings_file()) {
        Ok(s) => {
            body.push_str(&sanitize(&s));
            if !body.ends_with('\n') { body.push('\n'); }
        }
        Err(_) => body.push_str("(no saved settings file yet)\n"),
    }
    body.push('\n');

    body.push_str("## Trainer Log (tail)\n");
    if log_tail.is_empty() {
        body.push_str("(no trainer log found)\n");
    } else {
        body.push_str(&sanitize(&log_tail));
        if !body.ends_with('\n') { body.push('\n'); }
    }
    body.push('\n');

    let crash_path = std::env::temp_dir().join("viseSOR-actions").join("crash.txt");
    if let Some(crash) = tail_file(&crash_path, MAX_CRASH_TAIL) {
        if !crash.trim().is_empty() {
            body.push_str("## Crash Guard Log (tail)\n");
            body.push_str(&sanitize(&crash));
            if !body.ends_with('\n') { body.push('\n'); }
            body.push('\n');
        }
    }

    let final_text = sanitize(&body);
    let capped = if final_text.len() > MAX_REPORT_BYTES {
        let mut end = MAX_REPORT_BYTES;
        while end > 0 && !final_text.is_char_boundary(end) { end -= 1; }
        &final_text[..end]
    } else {
        &final_text
    };
    std::fs::write(&file, capped.as_bytes()).map_err(|e| format!("cannot write report: {e}"))?;
    Ok(file)
}


pub struct BodySorReportSnapshot {
    pub active_tab: String,
    pub character: String,
    pub preview_while_browsing: bool,
    pub free_mode: bool,
    pub camera_summary: String,
    pub runtime_summary: String,
    pub diag_lines: Vec<String>,
    pub scale: f32,
}

/// Writes a sanitized bodySOR diagnostic report (Ctrl+Shift+F9) with every
/// recorded dressing, slider, and camera step and failure reason.
pub fn save_bodysor_report(snap: &BodySorReportSnapshot) -> Result<PathBuf, String> {
    let (secs, _) = utc_now();
    let dir = report_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create report dir: {e}"))?;
    let file = dir.join(format!("bodySOR-debug-{}.txt", format_utc_stamp(secs)));

    let log_path = crate::settings::log_file();
    let log_tail = tail_file(&log_path, MAX_LOG_TAIL).unwrap_or_default();
    let game_build = extract_game_build(&log_tail);

    let mut body = String::with_capacity(16 * 1024);
    body.push_str("================================================================\n");
    body.push_str(&format!("bodySOR Debug Report — v0.03 (build {BUILD_ID})\n"));
    body.push_str(&format!("Generated: {}\n", format_utc_datetime(secs)));
    body.push_str(&format!("Game build: {game_build}\n"));
    body.push_str("================================================================\n\n");

    body.push_str("## Studio State\n");
    body.push_str(&format!("Active tab: {}\n", snap.active_tab));
    body.push_str(&format!("Character: {}\n", snap.character));
    body.push_str(&format!(
        "Preview while browsing: {} | Free mode: {} | Scale: {:.2}\n",
        snap.preview_while_browsing, snap.free_mode, snap.scale
    ));
    body.push_str(&format!("Camera: {}\n", snap.camera_summary));
    body.push_str(&format!("Runtime: {}\n\n", snap.runtime_summary));

    body.push_str("## Crash and clothing failure log\n");
    body.push_str("Saved in the bodySOR data folder as breadcrumbs.log, next to state.toml.\n");
    let crumbs = crate::bodysor_breadcrumbs::read_tail();
    if crumbs.trim().is_empty() {
        body.push_str("(nothing recorded yet)\n");
    } else {
        body.push_str(&crumbs);
        body.push('\n');
    }
    if let Some(crash) = crate::bodysor_breadcrumbs::crash_text() {
        body.push_str("\n## Last crash record\n");
        body.push_str(&crash);
        body.push('\n');
    }
    body.push('\n');

    body.push_str("## Dressing, Slider & Camera Steps\n");
    if snap.diag_lines.is_empty() {
        body.push_str("(no runtime steps recorded yet)\n");
    } else {
        for line in &snap.diag_lines {
            body.push_str(&sanitize(line));
            body.push('\n');
        }
    }
    body.push('\n');

    body.push_str("## Recent UI Events\n");
    if let Ok(q) = EVENTS.try_lock() {
        if q.is_empty() {
            body.push_str("(no events recorded yet)\n");
        } else {
            for e in q.iter() {
                body.push_str(e);
                body.push('\n');
            }
        }
    }
    body.push('\n');

    body.push_str("## bodySOR Log (tail)\n");
    if log_tail.is_empty() {
        body.push_str("(no log file yet)\n");
    } else {
        body.push_str(&sanitize(&log_tail));
        if !body.ends_with('\n') { body.push('\n'); }
    }
    body.push('\n');

    let final_text = sanitize(&body);
    let capped = if final_text.len() > MAX_REPORT_BYTES {
        let mut end = MAX_REPORT_BYTES;
        while end > 0 && !final_text.is_char_boundary(end) { end -= 1; }
        &final_text[..end]
    } else {
        &final_text
    };
    std::fs::write(&file, capped.as_bytes()).map_err(|e| format!("cannot write report: {e}"))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_windows_usernames_and_secrets() {
        let raw = "Loaded C:\\Users\\Alice\\AppData\\Local\\CptnTrainer\\log.txt\n                   Path D:/Users/BobSmith/Documents/test.toml\n                   token=supersecret123\n                   normal line\n";
        let clean = sanitize(raw);
        assert!(!clean.contains("Alice"), "Alice leaked: {clean}");
        assert!(!clean.contains("BobSmith"), "BobSmith leaked: {clean}");
        assert!(!clean.contains("supersecret123"), "secret leaked: {clean}");
        assert!(clean.contains("C:\\Users\\%USERNAME%\\AppData"));
        assert!(clean.contains("D:/Users/%USERNAME%/Documents"));
        assert!(clean.contains("[REDACTED]"));
        assert!(clean.contains("normal line"));
    }

    #[test]
    fn save_report_writes_compact_sanitized_file() {
        record_event("action", "Opened Player -> God mode");
        let snap = Snapshot {
            active_page: "Player".into(),
            breadcrumbs: "Player".into(),
            layout: "viseSOR".into(),
            theme_preset: "viseSOR".into(),
            category_tint: true,
            icon_style: "Colorful".into(),
            scale: 1.0,
            opacity: 1.0,
            language: "en".into(),
            active_toggles: vec!["God mode".into()],
            recent_items: vec!["God mode".into()],
            skeleton: String::new(),
            aimbot: String::new(),
            teleport: String::new(),
        };
        let path = save_report(&snap).expect("report saved");
        let meta = std::fs::metadata(&path).expect("exists");
        assert!(meta.len() > 100 && meta.len() < 5 * 1024 * 1024);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(VERSION));
        assert!(text.contains(BUILD_ID));
        assert!(text.contains("God mode"));
        let _ = std::fs::remove_file(&path);
    }
}
