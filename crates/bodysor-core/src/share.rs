//! Outfit share codes: pluggable 12-character online lookup backend + offline self-contained fallback.

use crate::state::CharacterId;

pub const OFFLINE_PREFIX: &str = "BSOR1-";
pub const SHORT_CODE_LEN: usize = 12;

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
    if cleaned.len() == SHORT_CODE_LEN && cleaned.chars().all(|c| c.is_ascii_alphanumeric()) {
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
