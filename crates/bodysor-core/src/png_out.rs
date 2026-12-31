//! Minimal RGBA -> PNG encoder using miniz_oxide (zlib).

use miniz_oxide::deflate::compress_to_vec_zlib;

fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if (c & 1) != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

pub fn encode_rgba_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize / 2 + 128);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    push_chunk(&mut out, b"IHDR", &ihdr);

    let stride = (w as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (h as usize));
    for y in 0..(h as usize) {
        raw.push(0); // filter type None
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    let compressed = compress_to_vec_zlib(&raw, 6);
    push_chunk(&mut out, b"IDAT", &compressed);
    push_chunk(&mut out, b"IEND", &[]);
    out
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Decodes a non-interlaced 8-bit RGB or RGBA PNG into (w, h, rgba).
pub fn decode_rgba_png(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if data.len() < 33 || &data[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut pos = 8usize;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut color_type = 0u8;
    let mut idat = Vec::new();
    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes(data[pos..pos + 4].try_into().ok()?) as usize;
        let tag = &data[pos + 4..pos + 8];
        pos += 8;
        if pos + len + 4 > data.len() {
            return None;
        }
        let payload = &data[pos..pos + len];
        pos += len + 4;
        match tag {
            b"IHDR" if len >= 13 => {
                w = u32::from_be_bytes(payload[0..4].try_into().ok()?);
                h = u32::from_be_bytes(payload[4..8].try_into().ok()?);
                let bit_depth = payload[8];
                color_type = payload[9];
                let interlace = payload[12];
                if bit_depth != 8 || interlace != 0 || (color_type != 6 && color_type != 2) {
                    return None;
                }
            }
            b"IDAT" => idat.extend_from_slice(payload),
            b"IEND" => break,
            _ => {}
        }
    }
    if w == 0 || h == 0 || w > 4096 || h > 4096 || idat.is_empty() {
        return None;
    }
    let bpp = if color_type == 6 { 4usize } else { 3usize };
    let stride = (w as usize).checked_mul(bpp)?;
    let expected = (stride + 1).checked_mul(h as usize)?;
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&idat, expected + 64).ok()?;
    if raw.len() < expected {
        return None;
    }
    let mut prev = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for y in 0..(h as usize) {
        let row_start = y * (stride + 1);
        let filter = raw[row_start];
        let src = &raw[row_start + 1..row_start + 1 + stride];
        for i in 0..stride {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            cur[i] = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(a),
                2 => src[i].wrapping_add(b),
                3 => src[i].wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => src[i].wrapping_add(paeth(a, b, c)),
                _ => return None,
            };
        }
        if bpp == 4 {
            rgba.extend_from_slice(&cur);
        } else {
            for px in cur.chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    Some((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_png() {
        let px = vec![
            10, 20, 30, 255,  40, 50, 60, 200,
            70, 80, 90, 128,  100, 110, 120, 255,
        ];
        let enc = encode_rgba_png(2, 2, &px);
        let (w, h, dec) = decode_rgba_png(&enc).expect("decode");
        assert_eq!((w, h), (2, 2));
        assert_eq!(dec, px);
    }
}
