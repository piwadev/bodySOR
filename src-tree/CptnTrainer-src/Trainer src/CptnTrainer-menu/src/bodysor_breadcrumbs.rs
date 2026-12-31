//! Persisted breadcrumbs for bodySOR crashes and clothing failures.
//!
//! Each risky step is appended and flushed before the call, so the file
//! survives a crash. A session marker says whether the last run ended
//! cleanly. The troubleshooting report includes both.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static STARTED: Mutex<bool> = Mutex::new(false);

fn dir() -> PathBuf {
    bodysor_core::storage::default_data_dir()
}

pub fn breadcrumb_path() -> PathBuf {
    dir().join("breadcrumbs.log")
}

fn marker_path() -> PathBuf {
    dir().join("session.marker")
}

fn append(line: &str) {
    let _ = fs::create_dir_all(dir());
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(breadcrumb_path()) {
        let _ = writeln!(f, "{line}");
        let _ = f.flush();
    }
    // Keep the file small.
    if let Ok(meta) = fs::metadata(breadcrumb_path())
        && meta.len() > 256 * 1024
        && let Ok(text) = fs::read_to_string(breadcrumb_path())
    {
        let keep: String = text.lines().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        let _ = fs::write(breadcrumb_path(), keep);
    }
}

/// Call once at startup. Returns a short note if the previous session did not shut down cleanly.
pub fn begin_session() -> Option<String> {
    let mut started = STARTED.lock().unwrap_or_else(|e| e.into_inner());
    if *started {
        return None;
    }
    *started = true;
    let previous = fs::read_to_string(marker_path()).unwrap_or_default();
    let _ = fs::create_dir_all(dir());
    let _ = fs::write(marker_path(), "running");
    append("session: started");
    if previous.trim() == "running" {
        Some("bodySOR did not close cleanly last time. Save a troubleshooting report from Settings if something went wrong.".into())
    } else {
        None
    }
}

pub fn end_session() {
    let _ = fs::write(marker_path(), "closed");
    append("session: closed");
}

pub fn step(text: impl AsRef<str>) {
    append(&format!("step: {}", text.as_ref()));
}

pub fn clothing_failure(item_name: &str, item_id: u32, step: &str, reason: &str) {
    append(&format!(
        "clothing failed: {item_name} (id {item_id}, 0x{item_id:08X}) | step: {step} | reason: {reason}"
    ));
}

pub fn read_tail() -> String {
    let text = fs::read_to_string(breadcrumb_path()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(200);
    lines[start..].join("\n")
}

pub fn crash_text() -> Option<String> {
    let path = std::env::temp_dir().join("viseSOR-actions").join("crash.txt");
    fs::read_to_string(path).ok().filter(|s| !s.trim().is_empty())
}
