//! Outfit share codes: pluggable 12-character online lookup backend + offline self-contained fallback.

use crate::state::CharacterId;

pub const OFFLINE_PREFIX: &str = "BSOR1-";
pub const SHORT_CODE_LEN: usize = 12;
pub const SHORT_CODE_ALPHABET: &str = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
pub const DEFAULT_SHARE_BACKEND_URL: &str = "https://bodysor-share.bodysor-piwadev.workers.dev";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharePayload {
    pub character: CharacterId,
    pub name: String,
    pub items: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareError {
    EmptyOutfit,
    InvalidFormat(String),
    BackendNotConfigured,
    NotFound,
    Network(String),
}

impl ShareError {
    pub fn user_message(&self) -> String {
        match self {
            Self::EmptyOutfit => "This outfit has no pieces to share.".into(),
            Self::InvalidFormat(why) => format!("Invalid outfit code: {why}."),
            Self::BackendNotConfigured => "12-character codes need a share backend URL in Settings. Use a full BSOR1- code offline.".into(),
            Self::NotFound => "No outfit was found for that 12-character code.".into(),
            Self::Network(e) => format!("Share lookup failed: {e}"),
        }
    }
}

/// Pluggable backend for 12-character alphanumeric share codes.
/// No accounts, secrets, or services are bundled; configure a backend URL to enable short codes.
pub trait ShareBackend {
    fn is_configured(&self) -> bool;
    fn publish(&self, payload: &SharePayload) -> Result<String, ShareError>;
    fn resolve(&self, short_code: &str) -> Result<SharePayload, ShareError>;
}

/// Default backend when no online endpoint is configured.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnconfiguredBackend;

impl ShareBackend for UnconfiguredBackend {
    fn is_configured(&self) -> bool {
        false
    }
    fn publish(&self, _payload: &SharePayload) -> Result<String, ShareError> {
        Err(ShareError::BackendNotConfigured)
    }
    fn resolve(&self, _short_code: &str) -> Result<SharePayload, ShareError> {
        Err(ShareError::BackendNotConfigured)
    }
}

/// Normalizes a 12-character alphanumeric share code (strips dashes/spaces, uppercases).
pub fn normalize_short_code(input: &str) -> Option<String> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if cleaned.len() == SHORT_CODE_LEN && cleaned.chars().all(|c| SHORT_CODE_ALPHABET.contains(c)) {
        Some(cleaned)
    } else {
        None
    }
}

pub fn format_short_code(code: &str) -> String {
    if let Some(n) = normalize_short_code(code) {
        format!("{}-{}-{}", &n[0..4], &n[4..8], &n[8..12])
    } else {
        code.trim().to_string()
    }
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() * 4 + 2) / 3);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        out.push(B64_ALPHABET[(b0 >> 2) as usize] as char);
        out.push(B64_ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < input.len() {
            out.push(B64_ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        }
        if i + 2 < input.len() {
            out.push(B64_ALPHABET[(b2 & 0x3f) as usize] as char);
        }
        i += 3;
    }
    out
}

fn b64url_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'-' | b'+' => Some(62),
        b'_' | b'/' => Some(63),
        _ => None,
    }
}

fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut i = 0;
    while i < bytes.len() {
        let rem = bytes.len() - i;
        if rem == 1 {
            return None;
        }
        let v0 = b64url_val(bytes[i])?;
        let v1 = b64url_val(bytes[i + 1])?;
        out.push((v0 << 2) | (v1 >> 4));
        if rem >= 3 {
            let v2 = b64url_val(bytes[i + 2])?;
            out.push((v1 << 4) | (v2 >> 2));
            if rem >= 4 {
                let v3 = b64url_val(bytes[i + 3])?;
                out.push((v2 << 6) | v3);
            }
        }
        i += 4;
    }
    Some(out)
}

/// Encodes an outfit into a self-contained offline share code (`BSOR1-...`).
pub fn encode_offline_code(payload: &SharePayload) -> Result<String, ShareError> {
    if payload.items.is_empty() {
        return Err(ShareError::EmptyOutfit);
    }
    let char_byte: u8 = match payload.character {
        CharacterId::Jason => 1,
        CharacterId::Lucia => 2,
        CharacterId::Custom(_) => 0,
    };
    let name_bytes = payload.name.trim().as_bytes();
    let name_len = name_bytes.len().min(48);
    let count = payload.items.len().min(64);
    let mut raw = Vec::with_capacity(4 + name_len + count * 4);
    raw.push(1u8); // payload format v1
    raw.push(char_byte);
    raw.push(name_len as u8);
    raw.extend_from_slice(&name_bytes[..name_len]);
    raw.push(count as u8);
    for &id in payload.items.iter().take(count) {
        raw.extend_from_slice(&id.to_le_bytes());
    }
    let comp = miniz_oxide::deflate::compress_to_vec(&raw, 6);
    let mut packet = Vec::with_capacity(1 + raw.len().min(comp.len()));
    if comp.len() < raw.len() {
        packet.push(1u8); // raw deflate compressed
        packet.extend_from_slice(&comp);
    } else {
        packet.push(0u8); // uncompressed
        packet.extend_from_slice(&raw);
    }
    Ok(format!("{OFFLINE_PREFIX}{}", b64url_encode(&packet)))
}

/// Decodes a self-contained offline share code (`BSOR1-...`).
pub fn decode_offline_code(input: &str) -> Result<SharePayload, ShareError> {
    let trimmed = input.trim();
    let body = trimmed
        .strip_prefix(OFFLINE_PREFIX)
        .or_else(|| trimmed.strip_prefix("bsor1-"))
        .ok_or_else(|| ShareError::InvalidFormat("missing BSOR1- prefix".into()))?;
    let packet = b64url_decode(body)
        .ok_or_else(|| ShareError::InvalidFormat("corrupt base64 data".into()))?;
    if packet.len() < 4 {
        return Err(ShareError::InvalidFormat("code is too short".into()));
    }
    let raw = match packet[0] {
        0 => packet[1..].to_vec(),
        1 => miniz_oxide::inflate::decompress_to_vec_with_limit(&packet[1..], 2048)
            .map_err(|_| ShareError::InvalidFormat("corrupt compressed payload".into()))?,
        _ => return Err(ShareError::InvalidFormat("unknown compression tag".into())),
    };
    if raw.len() < 4 || raw[0] != 1 {
        return Err(ShareError::InvalidFormat("unsupported code version".into()));
    }
    let character = match raw[1] {
        1 => CharacterId::Jason,
        2 => CharacterId::Lucia,
        _ => CharacterId::Custom("Custom".into()),
    };
    let name_len = raw[2] as usize;
    if 3 + name_len + 1 > raw.len() {
        return Err(ShareError::InvalidFormat("truncated outfit name".into()));
    }
    let name = String::from_utf8_lossy(&raw[3..3 + name_len]).trim().to_string();
    let count = raw[3 + name_len] as usize;
    let items_off = 4 + name_len;
    if count == 0 || count > 64 || items_off + count * 4 > raw.len() {
        return Err(ShareError::InvalidFormat("invalid item list".into()));
    }
    let mut items = Vec::with_capacity(count);
    for i in 0..count {
        let o = items_off + i * 4;
        items.push(u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]));
    }
    Ok(SharePayload {
        character,
        name: if name.is_empty() { "Shared Outfit".into() } else { name },
        items,
    })
}

/// Parses either an offline `BSOR1-...` code or a 12-character online share code.
pub fn parse_any_code(input: &str, backend: &dyn ShareBackend) -> Result<SharePayload, ShareError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ShareError::InvalidFormat("paste a code first".into()));
    }
    if trimmed.starts_with(OFFLINE_PREFIX) || trimmed.starts_with("bsor1-") {
        return decode_offline_code(trimmed);
    }
    if let Some(short) = normalize_short_code(trimmed) {
        return backend.resolve(&short);
    }
    Err(ShareError::InvalidFormat("expected a 12-character code or a BSOR1- code".into()))
}

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Serializes an outfit payload to compact JSON for `POST /v1/share` (always <= 1 KB).
pub fn payload_to_json(payload: &SharePayload) -> Result<String, ShareError> {
    if payload.items.is_empty() {
        return Err(ShareError::EmptyOutfit);
    }
    let char_key = payload.character.key();
    let name_trimmed: String = payload.name.trim().chars().take(48).collect();
    let name_final = if name_trimmed.is_empty() { "Shared Outfit".to_string() } else { name_trimmed };
    let items_csv: String = payload
        .items
        .iter()
        .take(64)
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let body = format!(
        "{{\"character\":{},\"name\":{},\"items\":[{}]}}",
        escape_json_str(&char_key),
        escape_json_str(&name_final),
        items_csv
    );
    if body.len() > 1024 {
        return Err(ShareError::InvalidFormat("outfit payload exceeds 1 KB limit".into()));
    }
    Ok(body)
}

fn extract_json_string(raw: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = raw.find(&needle)?;
    let after_key = &raw[pos + needle.len()..];
    let colon = after_key.find(':')?;
    let rest = after_key[colon + 1..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = rest[1..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => {
                let esc = chars.next()?;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
    None
}

/// Extracts the 12-character share code from a `POST /v1/share` JSON response.
pub fn parse_publish_response(raw: &str) -> Result<String, ShareError> {
    let code = extract_json_string(raw, "code")
        .and_then(|c| normalize_short_code(&c))
        .ok_or_else(|| ShareError::Network("unexpected share service response".into()))?;
    Ok(code)
}

/// Parses an outfit payload from a `GET /v1/share/:code` JSON response.
pub fn payload_from_json(raw: &str) -> Result<SharePayload, ShareError> {
    let character_str = extract_json_string(raw, "character")
        .ok_or_else(|| ShareError::InvalidFormat("missing character".into()))?;
    let name = extract_json_string(raw, "name")
        .unwrap_or_else(|| "Shared Outfit".into());
    let needle = "\"items\"";
    let pos = raw.find(needle)
        .ok_or_else(|| ShareError::InvalidFormat("missing items".into()))?;
    let after = &raw[pos + needle.len()..];
    let lb = after.find('[').ok_or_else(|| ShareError::InvalidFormat("invalid items".into()))?;
    let rb = after[lb + 1..].find(']').ok_or_else(|| ShareError::InvalidFormat("invalid items".into()))?;
    let inner = &after[lb + 1..lb + 1 + rb];
    let mut items = Vec::new();
    for tok in inner.split(',') {
        let t = tok.trim();
        if t.is_empty() { continue; }
        let v: u32 = t.parse().map_err(|_| ShareError::InvalidFormat("invalid item id".into()))?;
        if v > 0 && items.len() < 64 {
            items.push(v);
        }
    }
    if items.is_empty() {
        return Err(ShareError::EmptyOutfit);
    }
    Ok(SharePayload {
        character: CharacterId::from_key(&character_str),
        name,
        items,
    })
}
