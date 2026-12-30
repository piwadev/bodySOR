//! bodySOR-Injector.exe — Standalone SOR-style installer & loader for bodySOR.
//! Embeds bodySOR.dll and installs it into the vodka-continued.exe runner's mods/ folder
//! alongside viseSOR.dll without conflict.

mod update;

#[cfg(windows)]
static EMBEDDED_DLL: &[u8] = include_bytes!("../../../target/release/bodySOR.dll");
static CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

use std::path::{Path, PathBuf};

fn find_mods_folder() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("mods"));
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join("mods"));
            }
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join("vodka-continued").join("mods"));
    }
    for c in candidates {
        if c.is_dir() {
            return Some(c);
        }
    }
    None
}

#[cfg(windows)]
fn install_to(mods_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(mods_dir).map_err(|e| e.to_string())?;
    let dest = mods_dir.join("bodySOR.dll");
    let tmp = mods_dir.join("bodySOR.dll.tmp");
    std::fs::write(&tmp, EMBEDDED_DLL).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

#[cfg(windows)]
fn msg_box(title: &str, body: &str, flags: u32) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let b: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { MessageBoxW(std::ptr::null_mut(), b.as_ptr(), t.as_ptr(), flags) }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--changelog") {
        println!("{CHANGELOG}");
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("bodySOR {} (channel: {})", update::VERSION, update::resolve_repo());
        return;
    }

    let custom_dir = args
        .windows(2)
        .find(|w| w[0] == "--mods-dir")
        .map(|w| PathBuf::from(&w[1]));

    let target_dir = custom_dir.or_else(find_mods_folder).unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("mods")))
            .unwrap_or_else(|| PathBuf::from("mods"))
    });

    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONINFORMATION, MB_YESNO};
        let prompt = format!(
            "bodySOR {} Installer\n\nInstall bodySOR.dll to:\n{}\n\nDefault in-game keybind: F3 (rebindable)\nDebug report: Ctrl+Shift+F9\nUpdate channel: {}\n\nRuns alongside viseSOR without conflict. Proceed?",
            update::VERSION,
            target_dir.display(),
            update::resolve_repo()
        );
        let silent = args.iter().any(|a| a == "--install");
        if silent || msg_box("bodySOR Installer", &prompt, MB_YESNO | MB_ICONINFORMATION) == IDYES {
            match install_to(&target_dir) {
                Ok(dest) => {
                    if !silent {
                        let done = format!(
                            "bodySOR {} installed successfully!\n\nLocation: {}\n\nLaunch GTA VI (1.0.2.1) via vodka-continued.exe and press F3.",
                            update::VERSION,
                            dest.display()
                        );
                        msg_box("bodySOR Installed", &done, MB_ICONINFORMATION);
                    }
                }
                Err(e) => {
                    let err = format!("Install failed: {e}");
                    if !silent {
                        msg_box("bodySOR Error", &err, 0x10);
                    } else {
                        eprintln!("{err}");
                    }
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        println!(
            "bodySOR {} (target mods dir: {}, channel: {})",
            update::VERSION,
            target_dir.display(),
            update::resolve_repo()
        );
    }
}
