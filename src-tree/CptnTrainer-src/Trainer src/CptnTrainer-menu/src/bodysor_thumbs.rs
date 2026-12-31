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
