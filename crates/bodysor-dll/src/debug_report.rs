//! Logging and Ctrl+Shift+F9 debug report writer under %LOCALAPPDATA%\bodySOR\.

use bodysor_core::storage::default_data_dir;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

static LOG_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(msg: &str) {
    let line = format!("[bodySOR] {msg}");
    if let Ok(mut buf) = LOG_LINES.lock() {
        buf.push(line.clone());
        if buf.len() > 400 {
            let excess = buf.len() - 400;
            buf.drain(0..excess);
        }
    }
    let dir = default_data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(dir.join("bodySOR.log")) {
        let _ = writeln!(f, "{line}");
    }
}

pub fn write_debug_report(extra_status: &str) -> Option<String> {
    let dir = default_data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("debug_report.txt");
    let mut out = String::new();
    out.push_str("=== bodySOR v0.01 Debug Report ===\n");
    out.push_str(extra_status);
    out.push_str("\n\n=== Recent Log ===\n");
    if let Ok(buf) = LOG_LINES.lock() {
        for l in buf.iter() {
            out.push_str(l);
            out.push('\n');
        }
    }
    if fs::write(&path, out).is_ok() {
        Some(path.display().to_string())
    } else {
        None
    }
}
