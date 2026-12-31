//! Non-blocking WinHTTP client for 12-character outfit share codes.
//! Mirrors the injector updater's WinHTTP stack with short timeouts on a background thread.

use std::collections::VecDeque;
use std::sync::Mutex;

use bodysor_core::share::{
    SharePayload, format_short_code, normalize_short_code, parse_publish_response,
    payload_from_json, payload_to_json,
};

#[derive(Debug, Clone)]
pub enum ShareHttpResult {
    Published {
        outfit_name: String,
        short_code: Result<String, String>,
        offline_fallback: String,
    },
    Resolved {
        code: String,
        outcome: Result<SharePayload, String>,
    },
}

static RESULTS: Mutex<VecDeque<ShareHttpResult>> = Mutex::new(VecDeque::new());

pub fn drain_results() -> Vec<ShareHttpResult> {
    let mut q = RESULTS.lock().unwrap_or_else(|e| e.into_inner());
    q.drain(..).collect()
}

fn push_result(res: ShareHttpResult) {
    let mut q = RESULTS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= 16 {
        q.pop_front();
    }
    q.push_back(res);
}

/// Spawns a background thread to publish an outfit and return a 12-character share code.
pub fn publish_async(base_url: String, payload: SharePayload, offline_fallback: String) {
    std::thread::spawn(move || {
        let outfit_name = payload.name.clone();
        let short_code = match payload_to_json(&payload) {
            Ok(body) => {
                let url = format!("{}/v1/share", base_url.trim_end_matches('/'));
                match http_request("POST", &url, Some(body.as_bytes())) {
                    Ok((200 | 201, resp)) => parse_publish_response(&resp)
                        .map(|c| format_short_code(&c))
                        .map_err(|e| e.user_message()),
                    Ok((429, _)) => Err("Share limit reached (10 per hour).".into()),
                    Ok((status, _)) => Err(format!("Share service answered HTTP {status}.")),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e.user_message()),
        };
        push_result(ShareHttpResult::Published {
            outfit_name,
            short_code,
            offline_fallback,
        });
    });
}

/// Spawns a background thread to resolve a 12-character share code into an outfit payload.
pub fn resolve_async(base_url: String, raw_code: String) {
    let Some(norm) = normalize_short_code(&raw_code) else {
        return;
    };
    std::thread::spawn(move || {
        let url = format!("{}/v1/share/{norm}", base_url.trim_end_matches('/'));
        let outcome = match http_request("GET", &url, None) {
            Ok((200, resp)) => payload_from_json(&resp).map_err(|e| e.user_message()),
            Ok((404, _)) => Err("No outfit was found for that 12-character code.".into()),
            Ok((status, _)) => Err(format!("Share service answered HTTP {status}.")),
            Err(e) => Err(e),
        };
        push_result(ShareHttpResult::Resolved {
            code: norm,
            outcome,
        });
    });
}

#[cfg(windows)]
fn http_request(method: &str, url: &str, body: Option<&[u8]>) -> Result<(u32, String), String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;

    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    fn wrap(raw: *mut core::ffi::c_void, what: &str) -> Result<Handle, String> {
        if raw.is_null() {
            Err(format!("Network {what} failed"))
        } else {
            Ok(Handle(raw))
        }
    }

    let rest = url.strip_prefix("https://").ok_or_else(|| "Only HTTPS share services are supported.".to_string())?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    const MAX_RESP: usize = 8192;

    unsafe {
        let session = wrap(
            WinHttpOpen(
                wide("bodySOR/0.05").as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
            "open",
        )?;
        // Short timeouts so background calls fail fast if offline.
        WinHttpSetTimeouts(session.0, 3_000, 3_000, 5_000, 5_000);
        let connection = wrap(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0), "connect")?;
        let request = wrap(
            WinHttpOpenRequest(
                connection.0,
                wide(method).as_ptr(),
                wide(&format!("/{path}")).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ),
            "request",
        )?;
        let headers = if body.is_some() {
            wide("Content-Type: application/json\r\nAccept: application/json\r\n")
        } else {
            wide("Accept: application/json\r\n")
        };
        let (ptr, len) = match body {
            Some(b) => (b.as_ptr().cast(), b.len() as u32),
            None => (null(), 0),
        };
        if WinHttpSendRequest(request.0, headers.as_ptr(), -1i32 as u32, ptr, len, len, 0) == 0 {
            return Err("Could not reach the share service.".into());
        }
        if WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err("No response from the share service.".into());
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
        {
            return Err("Could not read response status.".into());
        }
        let mut out = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(request.0, &mut avail) == 0 {
                break;
            }
            if avail == 0 {
                break;
            }
            let take = (avail as usize).min(MAX_RESP.saturating_sub(out.len()));
            if take == 0 {
                break;
            }
            let start = out.len();
            out.resize(start + take, 0);
            let mut read = 0u32;
            if WinHttpReadData(request.0, out[start..].as_mut_ptr().cast(), take as u32, &mut read) == 0 {
                break;
            }
            out.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        Ok((status, String::from_utf8_lossy(&out).to_string()))
    }
}

#[cfg(not(windows))]
fn http_request(_method: &str, _url: &str, _body: Option<&[u8]>) -> Result<(u32, String), String> {
    Err("Online share lookup is only available on Windows.".into())
}
