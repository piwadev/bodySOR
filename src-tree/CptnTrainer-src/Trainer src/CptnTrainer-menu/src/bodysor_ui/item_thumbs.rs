//! Per-item clothing & accessory thumbnails:
//! 1. Checks %LOCALAPPDATA%\bodySOR\item_thumbs\<id>.png off the UI thread (runtime capture cache).
//! 2. Instant always-available fallback: antialiased per-type vector silhouettes tinted with the
//!    item's parsed colour name (and two-tone accent for patterned items), cached in memory.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use bodysor_core::catalog::{CatalogItem, SectionKind};

use crate::bodysor_thumbs::{ThumbImage, item_thumb_path, load_item_thumb};
use crate::paint::Canvas;

const MAX_CACHE: usize = 256;
const MAX_DISK_CACHE: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarmentKind {
    TShirt, Tank, LongSleeve, Hoodie, Jacket, Pants, Shorts, Skirt, Dress,
    Shoes, Hat, Glasses, Mask, Gloves, Watch, Necklace, Bag, Cosmetic,
}

static DISK_READY: Mutex<VecDeque<(u32, Option<ThumbImage>)>> = Mutex::new(VecDeque::new());

pub struct ItemThumbCache {
    disk: HashMap<u32, Option<ThumbImage>>,
    disk_requested: HashSet<u32>,
    disk_order: VecDeque<u32>,
    seeded: HashSet<u32>,
    silhouettes: HashMap<(u32, u32), ThumbImage>,
    order: VecDeque<(u32, u32)>,
}

impl Default for ItemThumbCache {
    fn default() -> Self {
        Self {
            disk: HashMap::new(),
            disk_requested: HashSet::new(),
            disk_order: VecDeque::new(),
            seeded: HashSet::new(),
            silhouettes: HashMap::new(),
            order: VecDeque::new(),
        }
    }
}

impl ItemThumbCache {
    pub fn poll_background(&mut self) -> bool {
        let mut q = DISK_READY.lock().unwrap_or_else(|e| e.into_inner());
        let mut changed = false;
        while let Some((id, img)) = q.pop_front() {
            if self.seeded.contains(&id) {
                continue;
            }
            if img.is_some() { changed = true; }
            if !self.disk.contains_key(&id) {
                self.disk_order.push_back(id);
            }
            self.disk.insert(id, img);
        }
        // Bounded in-memory photo cache (LRU by insertion order).
        while self.disk_order.len() > MAX_DISK_CACHE {
            if let Some(old) = self.disk_order.pop_front() {
                self.disk.remove(&old);
                self.disk_requested.remove(&old);
                changed = true;
            }
        }
        changed
    }

    pub fn get_or_render(&mut self, item: &CatalogItem, cat_label: &str, section: SectionKind, tile_px: u32) -> &ThumbImage {
        let tile_px = tile_px.clamp(24, 96);
        if !self.disk.contains_key(&item.id) && self.disk_requested.insert(item.id) {
            // Existence check and decode both happen off the UI thread.
            let id = item.id;
            std::thread::spawn(move || {
                let loaded = if item_thumb_path(id).exists() { load_item_thumb(id) } else { None };
                let mut q = DISK_READY.lock().unwrap_or_else(|e| e.into_inner());
                q.push_back((id, loaded));
            });
        }
        if let Some(Some(img)) = self.disk.get(&item.id) {
            return img;
        }
        let key = (item.id, tile_px);
        if !self.silhouettes.contains_key(&key) {
            if self.order.len() >= MAX_CACHE && let Some(old) = self.order.pop_front() {
                self.silhouettes.remove(&old);
            }
            let kind = classify_garment(&item.name, cat_label, section);
            let (primary, secondary) = parse_item_colour(&item.variant, &item.name);
            let img = render_silhouette_tile(kind, primary, secondary, tile_px);
            self.silhouettes.insert(key, img);
            self.order.push_back(key);
        }
        self.silhouettes.get(&key).expect("just inserted")
    }

    /// Some(true) photo loaded, Some(false) no photo on disk, None not checked yet.
    pub fn photo_state(&self, item_id: u32) -> Option<bool> {
        self.disk.get(&item_id).map(|o| o.is_some())
    }

    /// Starts the off-thread disk check for an item if it has not been requested.
    pub fn request_disk(&mut self, item_id: u32) {
        if !self.disk.contains_key(&item_id) && self.disk_requested.insert(item_id) {
            std::thread::spawn(move || {
                let loaded = if item_thumb_path(item_id).exists() { load_item_thumb(item_id) } else { None };
                let mut q = DISK_READY.lock().unwrap_or_else(|e| e.into_inner());
                q.push_back((item_id, loaded));
            });
        }
    }

    pub fn invalidate_disk(&mut self, item_id: u32) {
        self.disk.remove(&item_id);
        self.disk_requested.remove(&item_id);
        self.disk_order.retain(|&x| x != item_id);
    }

    pub fn invalidate_all_disk(&mut self) {
        self.disk.clear();
        self.disk_requested.clear();
        self.disk_order.clear();
    }

    /// Preview-only: show a photo for an item without touching disk.
    pub fn seed_photo(&mut self, item_id: u32, img: ThumbImage) {
        self.disk_requested.insert(item_id);
        if !self.disk.contains_key(&item_id) {
            self.disk_order.push_back(item_id);
        }
        self.disk.insert(item_id, Some(img));
        self.seeded.insert(item_id);
    }
}

pub fn draw_item_thumb(
    cv: &mut Canvas,
    cache: &mut ItemThumbCache,
    item: &CatalogItem,
    cat_label: &str,
    section: SectionKind,
    x: i32,
    y: i32,
    sz: i32,
    radius: f32,
) {
    let img = cache.get_or_render(item, cat_label, section, sz.max(24) as u32);
    cv.picture_rounded(&img.rgba, img.w as usize, img.h as usize, x, y, x + sz, y + sz, radius);
}

pub fn classify_garment(name: &str, cat_label: &str, section: SectionKind) -> GarmentKind {
    let n = name.to_ascii_lowercase();
    let c = cat_label.to_ascii_lowercase();
    if matches!(section, SectionKind::Hairstyles | SectionKind::Makeup) { return GarmentKind::Cosmetic; }
    if n.contains("tank") || n.contains("singlet") || n.contains("camisole") || n.contains("crop") || n.contains("bikini top") || n.contains("bra") { return GarmentKind::Tank; }
    if n.contains("hoodie") || n.contains("pullover") { return GarmentKind::Hoodie; }
    if n.contains("jacket") || n.contains("coat") || n.contains("blazer") || n.contains("vest") || n.contains("parka") || n.contains("bomber") || c.contains("jacket") || c.contains("coat") || c.contains("outerwear") { return GarmentKind::Jacket; }
    if n.contains("long sleeve") || n.contains("sweater") || n.contains("sweatshirt") || n.contains("flannel") || n.contains("cardigan") || n.contains("polo") || n.contains("jersey") { return GarmentKind::LongSleeve; }
    if n.contains("t-shirt") || n.contains("tee") || n.contains("shirt") || c.contains("t-shirt") || c.contains("top") { return GarmentKind::TShirt; }
    if n.contains("dress") || n.contains("jumpsuit") || n.contains("romper") || n.contains("suit") || c.contains("dress") { return GarmentKind::Dress; }
    if n.contains("skirt") || c.contains("skirt") { return GarmentKind::Skirt; }
    if n.contains("short") || n.contains("trunk") || n.contains("swim") || c.contains("short") || c.contains("swim") { return GarmentKind::Shorts; }
    if n.contains("pant") || n.contains("jean") || n.contains("trouser") || n.contains("cargo") || n.contains("jogger") || n.contains("legging") || c.contains("pant") || c.contains("jean") || c.contains("bottom") { return GarmentKind::Pants; }
    if n.contains("shoe") || n.contains("sneaker") || n.contains("boot") || n.contains("sandal") || n.contains("flip") || n.contains("loafer") || n.contains("heel") || n.contains("slide") || c.contains("shoe") || c.contains("footwear") { return GarmentKind::Shoes; }
    if n.contains("hat") || n.contains("cap") || n.contains("beanie") || n.contains("helmet") || n.contains("visor") || n.contains("fedora") || c.contains("hat") || c.contains("head") { return GarmentKind::Hat; }
    if n.contains("glass") || n.contains("shade") || n.contains("aviator") || n.contains("goggle") || c.contains("glass") || c.contains("eye") { return GarmentKind::Glasses; }
    if n.contains("mask") || n.contains("bandana") || n.contains("balaclava") || c.contains("mask") { return GarmentKind::Mask; }
    if n.contains("glove") || c.contains("glove") { return GarmentKind::Gloves; }
    if n.contains("watch") || n.contains("bracelet") || n.contains("cuff") || c.contains("watch") || c.contains("wrist") { return GarmentKind::Watch; }
    if n.contains("chain") || n.contains("necklace") || n.contains("pendant") || n.contains("earring") || c.contains("neck") || c.contains("jewel") || c.contains("ear") { return GarmentKind::Necklace; }
    if n.contains("bag") || n.contains("backpack") || n.contains("duffel") || n.contains("satchel") || n.contains("purse") || c.contains("bag") { return GarmentKind::Bag; }
    match section {
        SectionKind::Accessories => GarmentKind::Glasses,
        SectionKind::FaceDetails => GarmentKind::Cosmetic,
        _ => GarmentKind::TShirt,
    }
}

pub fn parse_item_colour(variant: &str, name: &str) -> ([u8; 3], Option<[u8; 3]>) {
    let v = format!("{} {}", variant, name).to_ascii_lowercase();
    let base: [u8; 3] = if v.contains("bright teal") || v.contains("turquoise") || v.contains("aqua") || v.contains("cyan") {
        [62, 198, 206]
    } else if v.contains("light teal") || v.contains("mint") || v.contains("seafoam") {
        [118, 206, 192]
    } else if v.contains("teal") {
        [44, 152, 158]
    } else if v.contains("light pink") || v.contains("pastel pink") || v.contains("blush") || v.contains("rose") {
        [232, 174, 190]
    } else if v.contains("hot pink") || v.contains("magenta") || v.contains("fuchsia") {
        [226, 72, 146]
    } else if v.contains("pink") {
        [224, 128, 162]
    } else if v.contains("cream") || v.contains("ivory") || v.contains("off white") || v.contains("off-white") || v.contains("ecru") {
        [232, 224, 204]
    } else if v.contains("white") || v.contains("snow") {
        [236, 236, 240]
    } else if v.contains("charcoal") || v.contains("dark grey") || v.contains("dark gray") || v.contains("slate") {
        [72, 74, 82]
    } else if v.contains("black") || v.contains("onyx") || v.contains("jet") || v.contains("midnight") {
        [44, 45, 50]
    } else if v.contains("silver") || v.contains("light grey") || v.contains("light gray") {
        [182, 186, 194]
    } else if v.contains("grey") || v.contains("gray") || v.contains("ash") || v.contains("heather") {
        [136, 140, 148]
    } else if v.contains("crimson") || v.contains("scarlet") || v.contains("cherry") || v.contains("red") {
        [204, 54, 64]
    } else if v.contains("burgundy") || v.contains("maroon") || v.contains("wine") || v.contains("oxblood") {
        [132, 42, 56]
    } else if v.contains("navy") || v.contains("dark blue") || v.contains("indigo") {
        [46, 72, 122]
    } else if v.contains("sky blue") || v.contains("light blue") || v.contains("baby blue") || v.contains("ice") {
        [124, 184, 232]
    } else if v.contains("blue") || v.contains("cobalt") || v.contains("royal") || v.contains("denim") {
        [66, 122, 198]
    } else if v.contains("olive") || v.contains("army") || v.contains("moss") || v.contains("sage") {
        [106, 122, 76]
    } else if v.contains("forest") || v.contains("dark green") || v.contains("emerald") {
        [46, 118, 78]
    } else if v.contains("lime") || v.contains("neon green") {
        [144, 212, 76]
    } else if v.contains("green") {
        [72, 162, 102]
    } else if v.contains("gold") || v.contains("mustard") || v.contains("amber") {
        [214, 174, 72]
    } else if v.contains("yellow") || v.contains("lemon") {
        [232, 208, 78]
    } else if v.contains("coral") || v.contains("salmon") || v.contains("peach") {
        [232, 126, 106]
    } else if v.contains("orange") || v.contains("rust") || v.contains("terracotta") {
        [224, 124, 56]
    } else if v.contains("lavender") || v.contains("lilac") {
        [176, 152, 214]
    } else if v.contains("purple") || v.contains("violet") || v.contains("plum") {
        [136, 84, 176]
    } else if v.contains("tan") || v.contains("beige") || v.contains("khaki") || v.contains("sand") || v.contains("camel") {
        [196, 174, 138]
    } else if v.contains("brown") || v.contains("chocolate") || v.contains("espresso") || v.contains("leather") || v.contains("copper") {
        [124, 84, 58]
    } else {
        [188, 190, 198]
    };
    let patterned = v.contains("plaid") || v.contains("stripe") || v.contains("camo") || v.contains("check") || v.contains("graphic") || v.contains("logo") || v.contains("emblem") || v.contains("sign") || v.contains("print") || v.contains("tie-dye") || v.contains("leopard") || v.contains("floral");
    let secondary = if patterned {
        let luma = (u16::from(base[0]) * 3 + u16::from(base[1]) * 6 + u16::from(base[2])) / 10;
        if luma > 130 {
            Some([base[0].saturating_sub(54), base[1].saturating_sub(54), base[2].saturating_sub(54)])
        } else {
            Some([base[0].saturating_add(64), base[1].saturating_add(64), base[2].saturating_add(64)])
        }
    } else { None };
    (base, secondary)
}

#[inline]
fn in_rect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
    x >= x0 && x <= x1 && y >= y0 && y <= y1
}

#[inline]
fn in_ellipse(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
    let dx = (x - cx) / rx;
    let dy = (y - cy) / ry;
    dx * dx + dy * dy <= 1.0
}

fn sample_garment(kind: GarmentKind, x: f32, y: f32) -> u8 {
    let ax = (x - 0.5).abs();
    match kind {
        GarmentKind::TShirt => {
            let torso = in_rect(x, y, 0.28, 0.20, 0.72, 0.85);
            let sleeve = y >= 0.20 && y <= 0.44 && ax <= 0.40 && (y - 0.20) >= (ax - 0.22) * 0.55;
            let neck = in_ellipse(x, y, 0.5, 0.19, 0.10, 0.08);
            if (torso || sleeve) && !neck { if in_rect(x, y, 0.36, 0.36, 0.64, 0.50) { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Tank => {
            let torso = in_rect(x, y, 0.30, 0.34, 0.70, 0.85);
            let straps = in_rect(ax, y, 0.10, 0.16, 0.19, 0.38);
            let neck = in_ellipse(x, y, 0.5, 0.24, 0.11, 0.15);
            let armhole = in_ellipse(ax, y, 0.24, 0.28, 0.08, 0.13);
            if (torso || straps) && !neck && !armhole { if in_rect(x, y, 0.37, 0.44, 0.63, 0.56) { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::LongSleeve => {
            let torso = in_rect(x, y, 0.29, 0.20, 0.71, 0.85);
            let sleeve = y >= 0.20 && y <= 0.76 && ax <= 0.42 && ax >= 0.25 && (y - 0.20) >= (ax - 0.25) * 0.65;
            let neck = in_ellipse(x, y, 0.5, 0.19, 0.09, 0.07);
            if (torso || sleeve) && !neck { if in_rect(x, y, 0.36, 0.36, 0.64, 0.48) { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Hoodie => {
            let torso = in_rect(x, y, 0.28, 0.24, 0.72, 0.86);
            let sleeve = y >= 0.24 && y <= 0.77 && ax <= 0.42 && ax >= 0.24 && (y - 0.24) >= (ax - 0.24) * 0.60;
            let hood = in_ellipse(x, y, 0.5, 0.21, 0.15, 0.11) && !in_ellipse(x, y, 0.5, 0.22, 0.08, 0.06);
            if torso || sleeve || hood { if in_rect(x, y, 0.35, 0.64, 0.65, 0.76) { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Jacket => {
            let torso = in_rect(x, y, 0.27, 0.20, 0.73, 0.86);
            let sleeve = y >= 0.20 && y <= 0.78 && ax <= 0.43 && ax >= 0.24 && (y - 0.20) >= (ax - 0.24) * 0.55;
            let collar = in_ellipse(x, y, 0.5, 0.18, 0.10, 0.07);
            let zipper = ax < 0.022 && y > 0.24;
            if (torso || sleeve) && !collar { if zipper { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Pants => {
            let waist = in_rect(x, y, 0.29, 0.15, 0.71, 0.34);
            let legs = y >= 0.30 && y <= 0.88 && ax >= 0.045 && ax <= 0.21;
            if waist || legs { if y <= 0.21 { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Shorts => {
            let waist = in_rect(x, y, 0.27, 0.24, 0.73, 0.46);
            let legs = y >= 0.42 && y <= 0.74 && ax >= 0.045 && ax <= 0.23;
            if waist || legs { if y <= 0.31 { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Skirt => {
            let half_w = 0.18 + ((y - 0.24).max(0.0) * 0.34);
            if y >= 0.24 && y <= 0.80 && ax <= half_w { if y <= 0.31 { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Dress => {
            let top = in_rect(x, y, 0.34, 0.18, 0.66, 0.44);
            let skirt_w = 0.16 + ((y - 0.42).max(0.0) * 0.36);
            let skirt = y >= 0.42 && y <= 0.88 && ax <= skirt_w;
            let neck = in_ellipse(x, y, 0.5, 0.18, 0.08, 0.07);
            if (top || skirt) && !neck { if y >= 0.41 && y <= 0.46 { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Shoes => {
            let sole = in_rect(x, y, 0.18, 0.64, 0.84, 0.76);
            let body = in_rect(x, y, 0.20, 0.44, 0.56, 0.66) || (x >= 0.50 && x <= 0.82 && y >= 0.50 && y <= 0.66 && (x - 0.50) * 0.55 <= (y - 0.46));
            if sole { 2 } else if body { 1 } else { 0 }
        }
        GarmentKind::Hat => {
            let crown = in_ellipse(x, y, 0.5, 0.52, 0.28, 0.22) && y <= 0.56;
            let brim = in_rect(x, y, 0.15, 0.54, 0.85, 0.63);
            if brim { 2 } else if crown { 1 } else { 0 }
        }
        GarmentKind::Glasses => {
            let lens = in_ellipse(ax, y, 0.19, 0.52, 0.14, 0.11);
            let bridge = in_rect(x, y, 0.43, 0.47, 0.57, 0.52);
            let rim = in_ellipse(ax, y, 0.19, 0.52, 0.17, 0.14) && !lens;
            if rim || bridge { 1 } else if lens { 2 } else { 0 }
        }
        GarmentKind::Mask => {
            let body = in_ellipse(x, y, 0.5, 0.52, 0.27, 0.22);
            let strap = y >= 0.46 && y <= 0.54 && ax >= 0.24 && ax <= 0.42;
            if body { 1 } else if strap { 2 } else { 0 }
        }
        GarmentKind::Gloves => {
            let palm = in_rect(x, y, 0.30, 0.42, 0.68, 0.82);
            let fingers = y >= 0.20 && y <= 0.46 && (in_rect(x, y, 0.32, 0.22, 0.39, 0.46) || in_rect(x, y, 0.42, 0.18, 0.49, 0.46) || in_rect(x, y, 0.52, 0.20, 0.59, 0.46) || in_rect(x, y, 0.61, 0.26, 0.67, 0.46));
            let thumb = in_rect(x, y, 0.20, 0.48, 0.32, 0.60);
            if palm || fingers || thumb { if y >= 0.72 { 2 } else { 1 } } else { 0 }
        }
        GarmentKind::Watch => {
            let strap = in_rect(x, y, 0.41, 0.14, 0.59, 0.86);
            let dial = in_ellipse(x, y, 0.5, 0.5, 0.18, 0.18);
            let inner = in_ellipse(x, y, 0.5, 0.5, 0.12, 0.12);
            if inner { 2 } else if dial || strap { 1 } else { 0 }
        }
        GarmentKind::Necklace => {
            let outer = in_ellipse(x, y, 0.5, 0.46, 0.25, 0.28);
            let inner = in_ellipse(x, y, 0.5, 0.44, 0.19, 0.22);
            let pendant = in_ellipse(x, y, 0.5, 0.74, 0.07, 0.09);
            if pendant { 2 } else if outer && !inner { 1 } else { 0 }
        }
        GarmentKind::Bag => {
            let pack = in_rect(x, y, 0.26, 0.26, 0.74, 0.84);
            let handle = in_ellipse(x, y, 0.5, 0.26, 0.12, 0.10) && !in_ellipse(x, y, 0.5, 0.26, 0.07, 0.06);
            let pocket = in_rect(x, y, 0.34, 0.54, 0.66, 0.74);
            if pocket { 2 } else if pack || handle { 1 } else { 0 }
        }
        GarmentKind::Cosmetic => {
            let head = in_ellipse(x, y, 0.5, 0.44, 0.22, 0.25);
            let shoulders = in_ellipse(x, y, 0.5, 0.88, 0.34, 0.22);
            let hair = in_ellipse(x, y, 0.5, 0.34, 0.24, 0.18) && y <= 0.46;
            if hair { 1 } else if head || shoulders { 2 } else { 0 }
        }
    }
}

pub fn render_silhouette_tile(kind: GarmentKind, primary: [u8; 3], secondary: Option<[u8; 3]>, sz: u32) -> ThumbImage {
    let w = sz as usize;
    let h = sz as usize;
    let mut rgba = vec![0u8; w * h * 4];
    let bg_top = [22.0f32, 22.0, 27.0];
    let bg_bot = [14.0f32, 14.0, 18.0];
    let accent = secondary.unwrap_or([primary[0].saturating_sub(24), primary[1].saturating_sub(24), primary[2].saturating_sub(24)]);
    let luma = (u16::from(primary[0]) * 3 + u16::from(primary[1]) * 6 + u16::from(primary[2])) / 10;
    let rim = if luma < 75 { 26.0f32 } else { 0.0f32 };
    for py in 0..h {
        let ty = py as f32 / (h.max(1) as f32);
        let br = bg_top[0] * (1.0 - ty) + bg_bot[0] * ty;
        let bg = bg_top[1] * (1.0 - ty) + bg_bot[1] * ty;
        let bb = bg_top[2] * (1.0 - ty) + bg_bot[2] * ty;
        for px in 0..w {
            let mut acc = [0.0f32; 3];
            for sy in 0..2 {
                for sx in 0..2 {
                    let u = (px as f32 + 0.25 + 0.5 * sx as f32) / (w as f32);
                    let v = (py as f32 + 0.25 + 0.5 * sy as f32) / (h as f32);
                    let hit = sample_garment(kind, u, v);
                    if hit == 0 {
                        acc[0] += br; acc[1] += bg; acc[2] += bb;
                    } else {
                        let col = if hit == 2 && secondary.is_some() {
                            accent
                        } else if hit == 2 && matches!(kind, GarmentKind::Glasses | GarmentKind::Watch | GarmentKind::Cosmetic) {
                            [primary[0].saturating_sub(36), primary[1].saturating_sub(36), primary[2].saturating_sub(36)]
                        } else {
                            primary
                        };
                        let shade = (1.08 - v * 0.24 - (u - 0.5).abs() * 0.14).clamp(0.72, 1.12);
                        acc[0] += (col[0] as f32 * shade + rim).min(255.0);
                        acc[1] += (col[1] as f32 * shade + rim).min(255.0);
                        acc[2] += (col[2] as f32 * shade + rim).min(255.0);
                    }
                }
            }
            let idx = (py * w + px) * 4;
            rgba[idx] = (acc[0] * 0.25).clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = (acc[1] * 0.25).clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = (acc[2] * 0.25).clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }
    ThumbImage { w: sz, h: sz, rgba }
}
