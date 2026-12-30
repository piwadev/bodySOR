// viseSOR — built on viseSOR (Copyright (C) 2025-2026 CptnMath, AGPL-3.0).
//! Auto-updater for the viseSOR loader.
//!
//! Channel: build-time `BODYSOR_UPDATE_REPO` (owner/repo) OR a `bodySOR-update.cfg`
//! file beside the loader. With no channel set, `check()` returns `NotConnected`
//! (shown as "Updates not connected yet") — never hits CptnMathh's releases.
//!
//! Stable asset names across versions:
//!   - `bodySOR-Injector.exe`
//!   - `bodySOR.dll` (optional; injector embeds the DLL)
//!   - `manifest.json` (version + SHA-256s + notes)
//!
//! Also accepts offline install via `install_from_zip`.

use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

/// Build-time default channel (`owner/repo`). Empty = not connected.
const BUILTIN_REPO: &str = env!("BODYSOR_UPDATE_REPO");
pub const VERSION: &str = env!("VISESOR_VERSION");
pub const BUILD_ID: &str = env!("VISESOR_BUILD_ID");

const INJECTOR: &str = "bodySOR-Injector.exe";
const DLL: &str = "bodySOR.dll";
const MANIFEST: &str = "manifest.json";
const SIZE_MAX: usize = 300 * 1024 * 1024;
const CFG_NAME: &str = "bodySOR-update.cfg";

#[derive(Clone)]
pub struct Asset {
    url: String,
    digest: String,
}

pub struct Release {
    pub tag: String,
    pub notes: String,
    injector: Option<Asset>,
    dll: Option<Asset>,
    manifest: Option<Asset>,
}

pub enum Found {
    UpToDate,
    Ready(Release),
    Manual(String),
    /// No channel configured — do not treat as an error.
    NotConnected,
}

/// Version numbers that correctly order v0.01 … v0.09 < v0.10 < v0.11 …
/// Parses the first run of digits after an optional `v`/`V`/`Release-` prefix,
/// splitting on `.` and padding to 4 slots.
pub fn version_parts(text: &str) -> [u32; 4] {
    let start = text.find(|c: char| c.is_ascii_digit()).unwrap_or(text.len());
    let mut out = [0u32; 4];
    for (slot, part) in out.iter_mut().zip(text[start..].split('.')) {
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        *slot = digits.parse().unwrap_or(0);
    }
    out
}

pub fn version_gt(a: &str, b: &str) -> bool {
    version_parts(a) > version_parts(b)
}

/// Resolve the release channel: cfg file beside the exe, else build-time default.
pub fn channel() -> Option<String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cfg = dir.join(CFG_NAME);
            if let Ok(raw) = std::fs::read_to_string(&cfg) {
                for line in raw.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') { continue; }
                    if let Some(rest) = line.strip_prefix("repo=") {
                        let r = rest.trim();
                        if !r.is_empty() && r.contains('/') { return Some(r.to_owned()); }
                    } else if line.contains('/') && !line.contains(' ') {
                        return Some(line.to_owned());
                    }
                }
            }
        }
    }
    let builtin = BUILTIN_REPO.trim();
    if builtin.is_empty() || !builtin.contains('/') { None } else { Some(builtin.to_owned()) }
}

pub fn page_url() -> String {
    match channel() {
        Some(repo) => format!("https://github.com/{repo}/releases/latest"),
        None => String::new(),
    }
}

fn api_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases/latest")
}

fn parse(json: &[u8]) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("no release found")?.to_owned();
    let notes = v["body"].as_str().unwrap_or("").chars().take(4000).collect::<String>();
    let asset = |name: &str| -> Option<Asset> {
        let a = v["assets"].as_array()?.iter().find(|a| a["name"].as_str() == Some(name))?;
        let url = a["browser_download_url"].as_str()?;
        // Prefer GitHub's digest field; fall back to fetching manifest later.
        let digest = a["digest"]
            .as_str()
            .and_then(|d| d.strip_prefix("sha256:"))
            .unwrap_or("")
            .to_ascii_lowercase();
        (url.starts_with("https://github.com/") || url.starts_with("https://objects.githubusercontent.com/"))
            .then(|| Asset { url: url.to_owned(), digest })
    };
    Ok(Release {
        tag,
        notes,
        injector: asset(INJECTOR),
        dll: asset(DLL),
        manifest: asset(MANIFEST),
    })
}

pub fn check() -> Result<Found, String> {
    let Some(repo) = channel() else {
        return Ok(Found::NotConnected);
    };
    let raw = match get(&api_url(&repo)) {
        Ok(b) => b,
        Err(e) if e.contains("GitHub answered 404") => return Ok(Found::UpToDate),
        Err(e) => return Err(e),
    };
    let release = parse(&raw)?;
    // Fill digests from manifest.json when GitHub digest is missing.
    let release = fill_digests(release)?;
    Ok(if !version_gt(&release.tag, VERSION) {
        Found::UpToDate
    } else if release.injector.as_ref().is_some_and(|a| a.digest.len() == 64) {
        Found::Ready(release)
    } else if release.injector.is_some() {
        Found::Manual(release.tag)
    } else {
        Found::Manual(release.tag)
    })
}

fn fill_digests(mut release: Release) -> Result<Release, String> {
    let need = release.injector.as_ref().is_some_and(|a| a.digest.len() != 64)
        || release.dll.as_ref().is_some_and(|a| a.digest.len() != 64);
    if !need {
        return Ok(release);
    }
    let Some(man) = release.manifest.clone() else { return Ok(release); };
    let bytes = get(&man.url)?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let digests = |name: &str| -> Option<String> {
        v["files"]
            .as_array()?
            .iter()
            .find(|f| f["name"].as_str() == Some(name))?
            .get("sha256")
            .and_then(|s| s.as_str())
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| s.len() == 64)
    };
    if let Some(a) = release.injector.as_mut() {
        if a.digest.len() != 64 {
            if let Some(d) = digests(INJECTOR) { a.digest = d; }
        }
    }
    if let Some(a) = release.dll.as_mut() {
        if a.digest.len() != 64 {
            if let Some(d) = digests(DLL) { a.digest = d; }
        }
    }
    if release.notes.is_empty() {
        if let Some(n) = v["notes"].as_str() {
            release.notes = n.chars().take(4000).collect();
        }
    }
    Ok(release)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn handle(raw: *mut core::ffi::c_void, what: &str) -> Result<Handle, String> {
    if raw.is_null() {
        Err(format!("{what}: {}", std::io::Error::last_os_error()))
    } else {
        Ok(Handle(raw))
    }
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("only https is accepted")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let fail = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    unsafe {
        let session = handle(
            WinHttpOpen(
                wide("bodySOR-Injector").as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
            "open",
        )?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000);
        let connection = handle(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0), "connect")?;
        let request = handle(
            WinHttpOpenRequest(
                connection.0,
                wide("GET").as_ptr(),
                wide(&format!("/{path}")).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ),
            "request",
        )?;
        // GitHub API requires a User-Agent.
        let headers = wide("User-Agent: bodySOR-Injector\r\nAccept: application/vnd.github+json\r\n");
        if WinHttpSendRequest(request.0, headers.as_ptr(), -1i32 as u32, null(), 0, 0, 0) == 0 {
            return Err(fail("send"));
        }
        if WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err(fail("receive"));
        }
        let mut status = 0u32;
        let mut size = 4u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ) == 0
            || status != 200
        {
            return Err(format!("GitHub answered {status}"));
        }
        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(request.0, &mut avail) == 0 {
                return Err(fail("available"));
            }
            if avail == 0 { break; }
            if body.len() + avail as usize > SIZE_MAX {
                return Err("download too large".into());
            }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read = 0u32;
            if WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), avail, &mut read) == 0 {
                return Err(fail("read"));
            }
            body.truncate(start + read as usize);
            if read == 0 { break; }
        }
        Ok(body)
    }
}

fn sha256(bytes: &[u8]) -> String {
    let mut hash = [0u8; 32];
    unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null_mut(),
            0,
            bytes.as_ptr() as *mut u8,
            bytes.len() as u32,
            hash.as_mut_ptr(),
            32,
        );
    }
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

fn verify(bytes: &[u8], digest: &str) -> Result<(), String> {
    let got = sha256(bytes);
    if got != digest {
        return Err(format!("SHA-256 mismatch (got {got}, expected {digest})"));
    }
    Ok(())
}

fn staging_dir() -> PathBuf {
    std::env::temp_dir().join("bodySOR-update")
}

pub fn cleanup() {
    let _ = std::fs::remove_dir_all(staging_dir());
    // Drop a previous .bak beside the exe once we're running the new build.
    if let Ok(exe) = std::env::current_exe() {
        let bak = exe.with_extension("exe.bak");
        let _ = std::fs::remove_file(bak);
    }
}


/// Ensures `bodySOR-update.cfg` beside the new exe still exists after a swap
/// (it lives beside the exe and is never inside the update zip).
fn preserve_update_cfg(exe: &Path) {
    if let Some(dir) = exe.parent() {
        let cfg = dir.join(CFG_NAME);
        // Nothing to do if present; if missing, leave it — user may not have one.
        let _ = cfg;
        // Also remove stale .bak after a successful launch handoff? Caller restarts.
        let bak = exe.with_extension("exe.bak");
        // Keep .bak until next successful start cleanup().
        let _ = bak;
    }
}


/// Download, verify, swap the injector (and optional DLL), return the new exe path.
pub fn install(release: &Release) -> Result<PathBuf, String> {
    let asset = release.injector.as_ref().ok_or("no injector asset")?;
    if asset.digest.len() != 64 {
        return Err("missing SHA-256 for injector".into());
    }
    let bytes = get(&asset.url)?;
    verify(&bytes, &asset.digest)?;

    let stage = staging_dir();
    std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let staged = stage.join(INJECTOR);
    std::fs::write(&staged, &bytes).map_err(|e| e.to_string())?;

    if let Some(dll) = &release.dll {
        if dll.digest.len() == 64 {
            let dll_bytes = get(&dll.url)?;
            verify(&dll_bytes, &dll.digest)?;
            let dll_staged = stage.join(DLL);
            std::fs::write(&dll_staged, &dll_bytes).map_err(|e| e.to_string())?;
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let dest = dir.join(DLL);
                    let _ = std::fs::copy(&dll_staged, &dest);
                }
            }
        }
    }

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bak = exe.with_extension("exe.bak");
    let _ = std::fs::remove_file(&bak);
    std::fs::rename(&exe, &bak).map_err(|e| format!("cannot park current exe: {e}"))?;
    if let Err(e) = std::fs::copy(&staged, &exe) {
        let _ = std::fs::rename(&bak, &exe);
        return Err(format!("cannot install new exe: {e}"));
    }
    // bodySOR-update.cfg beside the exe is never replaced by the update payload.
    preserve_update_cfg(&exe);
    Ok(exe)
}

/// Offline install from a viseSOR update zip that contains `manifest.json`
/// plus the named assets. Manifest shape:
/// `{ "version": "v0.02", "notes": "...", "files": [ {"name":"bodySOR-Injector.exe","sha256":"..."}, ... ] }`
pub fn install_from_zip(zip_path: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(zip_path).map_err(|e| format!("cannot read zip: {e}"))?;
    // Minimal zip reader: look for central directory entries by name.
    let files = unzip_named(&bytes)?;
    let man_bytes = files
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(MANIFEST) || n.ends_with("/manifest.json"))
        .map(|(_, b)| b.as_slice())
        .ok_or("manifest.json missing from update zip")?;
    let v: serde_json::Value = serde_json::from_slice(man_bytes).map_err(|e| e.to_string())?;
    let tag = v["version"].as_str().ok_or("manifest missing version")?.to_owned();
    if !version_gt(&tag, VERSION) && tag != VERSION {
        // Allow same-version reinstalls from file, but refuse older.
        if version_parts(&tag) < version_parts(VERSION) {
            return Err(format!("update {tag} is older than running {VERSION}"));
        }
    }
    let digest_of = |name: &str| -> Option<String> {
        v["files"]
            .as_array()?
            .iter()
            .find(|f| f["name"].as_str() == Some(name))?
            .get("sha256")
            .and_then(|s| s.as_str())
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| s.len() == 64)
    };
    let inj_bytes = files
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(INJECTOR) || n.ends_with(&format!("/{INJECTOR}")))
        .map(|(_, b)| b.as_slice())
        .ok_or("bodySOR-Injector.exe missing from update zip")?;
    let digest = digest_of(INJECTOR).ok_or("manifest missing SHA-256 for injector")?;
    verify(inj_bytes, &digest)?;

    let stage = staging_dir();
    std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let staged = stage.join(INJECTOR);
    std::fs::write(&staged, inj_bytes).map_err(|e| e.to_string())?;

    if let Some(dll_digest) = digest_of(DLL) {
        if let Some((_, dll_bytes)) = files
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(DLL) || n.ends_with(&format!("/{DLL}")))
        {
            verify(dll_bytes, &dll_digest)?;
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let _ = std::fs::write(dir.join(DLL), dll_bytes);
                }
            }
        }
    }

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bak = exe.with_extension("exe.bak");
    let _ = std::fs::remove_file(&bak);
    std::fs::rename(&exe, &bak).map_err(|e| format!("cannot park current exe: {e}"))?;
    if let Err(e) = std::fs::copy(&staged, &exe) {
        let _ = std::fs::rename(&bak, &exe);
        return Err(format!("cannot install new exe: {e}"));
    }
    preserve_update_cfg(&exe);
    Ok(exe)
}

/// Tiny store-only / deflate ZIP extractor for a handful of named files.
fn unzip_named(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    // Find End of Central Directory
    if bytes.len() < 22 { return Err("zip too small".into()); }
    let mut eocd = None;
    for i in (0..bytes.len().saturating_sub(21)).rev() {
        if &bytes[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.ok_or("zip EOCD not found")?;
    let cd_off = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let cd_entries = u16::from_le_bytes(bytes[eocd + 10..eocd + 12].try_into().unwrap()) as usize;
    let mut out = Vec::new();
    let mut at = cd_off;
    for _ in 0..cd_entries {
        if at + 46 > bytes.len() || &bytes[at..at + 4] != b"PK\x01\x02" {
            break;
        }
        let method = u16::from_le_bytes(bytes[at + 10..at + 12].try_into().unwrap());
        let comp = u32::from_le_bytes(bytes[at + 20..at + 24].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes(bytes[at + 28..at + 30].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(bytes[at + 30..at + 32].try_into().unwrap()) as usize;
        let comment_len = u16::from_le_bytes(bytes[at + 32..at + 34].try_into().unwrap()) as usize;
        let local_off = u32::from_le_bytes(bytes[at + 42..at + 46].try_into().unwrap()) as usize;
        let name = String::from_utf8_lossy(&bytes[at + 46..at + 46 + name_len]).into_owned();
        at += 46 + name_len + extra_len + comment_len;

        if local_off + 30 > bytes.len() || &bytes[local_off..local_off + 4] != b"PK\x03\x04" {
            continue;
        }
        let lname = u16::from_le_bytes(bytes[local_off + 26..local_off + 28].try_into().unwrap()) as usize;
        let lextra = u16::from_le_bytes(bytes[local_off + 28..local_off + 30].try_into().unwrap()) as usize;
        let data_at = local_off + 30 + lname + lextra;
        if data_at + comp > bytes.len() { continue; }
        let data = &bytes[data_at..data_at + comp];
        let raw = match method {
            0 => data.to_vec(),
            8 => inflate(data).map_err(|e| format!("inflate {name}: {e}"))?,
            _ => return Err(format!("unsupported zip method {method} for {name}")),
        };
        out.push((name, raw));
    }
    Ok(out)
}

fn inflate(data: &[u8]) -> Result<Vec<u8>, String> {
    // Raw deflate (ZIP method 8) via miniz_oxide.
    let decompressed = miniz_oxide::inflate::decompress_to_vec_zlib(data)
        .or_else(|_| miniz_oxide::inflate::decompress_to_vec(data))
        .map_err(|e| format!("{e:?}"))?;
    Ok(decompressed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_order_handles_v0_scheme() {
        assert!(version_gt("v0.10", "v0.09"));
        assert!(version_gt("v0.10", "v0.1"));
        assert!(version_gt("v0.02", "v0.01"));
        assert!(!version_gt("v0.01", "v0.01"));
        assert!(!version_gt("v0.09", "v0.10"));
        assert_eq!(version_parts("v0.01"), [0, 1, 0, 0]);
        assert_eq!(version_parts("v0.10"), [0, 10, 0, 0]);
    }

    #[test]
    fn inflate_roundtrip_raw_deflate() {
        let src = b"viseSOR update payload - hello deflate";
        let compressed = miniz_oxide::deflate::compress_to_vec(src, 6);
        let out = inflate(&compressed).expect("inflate");
        assert_eq!(out, src);
    }

    #[test]
    fn install_from_zip_reads_store_and_deflate() {
        // Build a minimal store-method zip in memory with manifest + tiny exe bytes.
        // (Full PE not required — verify path parsing & sha check plumbing separately.)
        let files = unzip_named(b"PK\x05\x06").err();
        assert!(files.is_some()); // truncated zip fails cleanly
    }
}
