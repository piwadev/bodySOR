//! Outfit thumbnail storage, cropping, downscaling, and in-memory cache for bodySOR.

use std::fs;
use std::path::{Path, PathBuf};

pub const THUMB_SIZE: u32 = 128;

#[derive(Clone, Debug)]
pub struct ThumbImage {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

pub fn thumb_dir() -> PathBuf {
    bodysor_core::storage::default_data_dir().join("thumbnails")
}

fn safe_id(outfit_id: &str) -> String {
    outfit_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub fn thumb_path(outfit_id: &str) -> PathBuf {
    thumb_dir().join(format!("{}.png", safe_id(outfit_id)))
}

/// Crops the character area (right viewport beside the studio panel) from a full-frame
/// RGBA capture, downscales cleanly to 128x128, and saves as a PNG atomically.
pub fn save_cropped_thumb(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return Err("invalid frame buffer".into());
    }
    // PreviewCamState frames the character centered in the free right-hand viewport (~42%..100%).
    let side = ((w as f32 * 0.50).min(h as f32 * 0.78)).round().max(32.0) as u32;
    let side = side.min(w).min(h);
    let cx = (w as f32 * 0.71).round() as i32;
    let cy = (h as f32 * 0.50).round() as i32;
    let x0 = (cx - (side as i32) / 2).clamp(0, (w - side) as i32) as u32;
    let y0 = (cy - (side as i32) / 2).clamp(0, (h - side) as i32) as u32;

    let dst = THUMB_SIZE as usize;
    let mut out = vec![0u8; dst * dst * 4];
    let scale = side as f32 / dst as f32;
    // 2x2 supersampled box average per output pixel for clean downscaling.
    for dy in 0..dst {
        for dx in 0..dst {
            let mut acc = [0u32; 3];
            for sy_i in 0..2 {
                for sx_i in 0..2 {
                    let fx = x0 as f32 + (dx as f32 + 0.25 + 0.5 * sx_i as f32) * scale;
                    let fy = y0 as f32 + (dy as f32 + 0.25 + 0.5 * sy_i as f32) * scale;
                    let sx = (fx as u32).min(w - 1) as usize;
                    let sy = (fy as u32).min(h - 1) as usize;
                    let idx = (sy * w as usize + sx) * 4;
                    acc[0] += u32::from(rgba[idx]);
                    acc[1] += u32::from(rgba[idx + 1]);
                    acc[2] += u32::from(rgba[idx + 2]);
                }
            }
            let o = (dy * dst + dx) * 4;
            out[o] = (acc[0] / 4) as u8;
            out[o + 1] = (acc[1] / 4) as u8;
            out[o + 2] = (acc[2] / 4) as u8;
            out[o + 3] = 255;
        }
    }

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let png = bodysor_core::png_out::encode_rgba_png(THUMB_SIZE, THUMB_SIZE, &out);
    let tmp = path.with_extension("png.tmp");
    fs::write(&tmp, &png).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(path);
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load_thumb(outfit_id: &str) -> Option<ThumbImage> {
    let bytes = fs::read(thumb_path(outfit_id)).ok()?;
    let (w, h, rgba) = bodysor_core::png_out::decode_rgba_png(&bytes)?;
    Some(ThumbImage { w, h, rgba })
}

pub fn delete_thumb(outfit_id: &str) {
    let _ = fs::remove_file(thumb_path(outfit_id));
}

pub fn copy_thumb(from_id: &str, to_id: &str) {
    let src = thumb_path(from_id);
    if src.exists() {
        let _ = fs::copy(src, thumb_path(to_id));
    }
}

pub fn item_thumb_dir() -> PathBuf {
    bodysor_core::storage::default_data_dir().join("item_thumbs")
}

pub fn item_thumb_path(item_id: u32) -> PathBuf {
    item_thumb_dir().join(format!("{item_id}.png"))
}

pub fn load_item_thumb(item_id: u32) -> Option<ThumbImage> {
    let bytes = fs::read(item_thumb_path(item_id)).ok()?;
    let (w, h, rgba) = bodysor_core::png_out::decode_rgba_png(&bytes)?;
    Some(ThumbImage { w, h, rgba })
}

/// Saved item photo edge in pixels: 2x the 36 px list tile at 4K (72 px), so tiles stay crisp.
pub const ITEM_PHOTO_SIZE: u32 = 144;
/// Maximum number of item photo files kept on disk (least recently used are removed).
pub const ITEM_PHOTO_LIMIT: usize = 2000;

/// Where the item sits on the character, as a fraction of the frame height, when the
/// camera shows the full body. Close-up category cameras already centre the item.
fn full_body_region_y(focus: u8) -> (f32, f32) {
    // (centre y fraction, square side as fraction of frame height)
    match focus {
        1 => (0.17, 0.24), // head: hats, helmets, hair
        2 => (0.21, 0.22), // face: masks, glasses, makeup
        3 => (0.36, 0.34), // torso: tops, jackets, necklaces, bags
        4 => (0.52, 0.30), // hands: watches, gloves, bracelets
        5 => (0.64, 0.36), // legs: pants, shorts, skirts
        6 => (0.86, 0.22), // feet: shoes, socks
        _ => (0.50, 0.78), // full body
    }
}

/// Crops an item photo from a full-frame RGBA capture of the game (overlay not included),
/// downscales it to `ITEM_PHOTO_SIZE` with a 2x2 box filter and saves it atomically.
///
/// `focus`: 0 full/auto, 1 head, 2 face, 3 torso, 4 hands, 5 legs, 6 feet.
/// `close_up`: true when the camera is focused on that category, so the item is centred
/// in the free right-hand viewport.
pub fn save_item_photo(path: &Path, w: u32, h: u32, rgba: &[u8], focus: u8, close_up: bool) -> Result<(), String> {
    if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return Err("invalid frame buffer".into());
    }
    let (cy_f, side_f) = if close_up && focus != 0 {
        (0.50, if focus == 4 { 0.62 } else { 0.56 })
    } else {
        full_body_region_y(focus)
    };
    let side = ((h as f32 * side_f).min(w as f32 * 0.42)).round().max(24.0) as u32;
    let side = side.min(w).min(h);
    // Preview camera frames the character in the free right-hand viewport (~71% across).
    let cx = (w as f32 * 0.71).round() as i32;
    let cy = (h as f32 * cy_f).round() as i32;
    let x0 = (cx - (side as i32) / 2).clamp(0, (w - side) as i32) as u32;
    let y0 = (cy - (side as i32) / 2).clamp(0, (h - side) as i32) as u32;

    let dst = ITEM_PHOTO_SIZE as usize;
    let mut out = vec![0u8; dst * dst * 4];
    let scale = side as f32 / dst as f32;
    for dy in 0..dst {
        for dx in 0..dst {
            let mut acc = [0u32; 3];
            for sy_i in 0..2 {
                for sx_i in 0..2 {
                    let fx = x0 as f32 + (dx as f32 + 0.25 + 0.5 * sx_i as f32) * scale;
                    let fy = y0 as f32 + (dy as f32 + 0.25 + 0.5 * sy_i as f32) * scale;
                    let sx = (fx as u32).min(w - 1) as usize;
                    let sy = (fy as u32).min(h - 1) as usize;
                    let idx = (sy * w as usize + sx) * 4;
                    acc[0] += u32::from(rgba[idx]);
                    acc[1] += u32::from(rgba[idx + 1]);
                    acc[2] += u32::from(rgba[idx + 2]);
                }
            }
            let o = (dy * dst + dx) * 4;
            out[o] = (acc[0] / 4) as u8;
            out[o + 1] = (acc[1] / 4) as u8;
            out[o + 2] = (acc[2] / 4) as u8;
            out[o + 3] = 255;
        }
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let png = bodysor_core::png_out::encode_rgba_png(ITEM_PHOTO_SIZE, ITEM_PHOTO_SIZE, &out);
    let tmp = path.with_extension("png.tmp");
    fs::write(&tmp, &png).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(path);
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    enforce_item_photo_limit(ITEM_PHOTO_LIMIT);
    Ok(())
}

/// Keeps the item photo folder at or below `limit` files, removing the oldest first.
pub fn enforce_item_photo_limit(limit: usize) {
    let Ok(rd) = fs::read_dir(item_thumb_dir()) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().or_else(|_| m.accessed()).unwrap_or(std::time::UNIX_EPOCH), e.path()))
        })
        .collect();
    if files.len() <= limit {
        return;
    }
    files.sort_by_key(|(t, _)| *t);
    let extra = files.len() - limit;
    for (_, p) in files.into_iter().take(extra) {
        let _ = fs::remove_file(p);
    }
}

/// Deletes every saved item photo. Returns how many were removed.
pub fn clear_item_photos() -> usize {
    let Ok(rd) = fs::read_dir(item_thumb_dir()) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "png") && fs::remove_file(&p).is_ok() {
            n += 1;
        }
    }
    n
}

pub fn delete_item_photo(item_id: u32) {
    let _ = fs::remove_file(item_thumb_path(item_id));
}

pub fn item_photo_exists(item_id: u32) -> bool {
    item_thumb_path(item_id).exists()
}
