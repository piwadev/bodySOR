//! Theme palette, typography, crisp vector icons, UI primitives, and hit-test actions.

use bodysor_core::state::CharacterId;
use bodysor_core::ui::{CameraPreset, MainTab};

use crate::font::{Atlas, Face, FontSource};
use crate::paint::{Canvas, Colour};

// Near-black studio palette: soft charcoal surfaces, off-white type, red only as an accent.
pub const BG_PANEL: Colour = [10, 10, 13, 248];
pub const BG_RAIL: Colour = [14, 14, 16, 246];
pub const BG_SURFACE: Colour = [18, 18, 22, 255];
pub const BG_CARD: Colour = [13, 13, 16, 255];
pub const BG_ELEVATED: Colour = [30, 30, 34, 255];
pub const BG_HOVER: Colour = [38, 38, 43, 255];
pub const BG_SELECTED: Colour = [28, 15, 19, 255];
pub const BORDER: Colour = [255, 255, 255, 24];
pub const BORDER_RED: Colour = [214, 58, 74, 255];
pub const HAIRLINE: Colour = [255, 255, 255, 14];

pub const RED: Colour = [214, 34, 54, 255];
pub const RED_BRIGHT: Colour = [238, 54, 74, 255];
pub const RED_PRESSED: Colour = [172, 22, 38, 255];
pub const RED_DIM: Colour = [120, 40, 50, 220];
pub const RED_SOFT: Colour = [206, 48, 64, 46];

pub const TEXT_PRI: Colour = [242, 240, 236, 255];
pub const TEXT_SEC: Colour = [168, 166, 162, 255];
pub const TEXT_MUTED: Colour = [118, 116, 114, 255];

pub const GREEN: Colour = [126, 196, 150, 255];
pub const GREEN_BG: Colour = [126, 196, 150, 28];
pub const AMBER: Colour = [214, 176, 120, 255];
pub const AMBER_BG: Colour = [214, 176, 120, 30];
pub const SLATE_BG: Colour = [255, 255, 255, 16];
pub const SLATE_TXT: Colour = [176, 174, 170, 255];
pub const MODAL_SCRIM: Colour = [6, 6, 8, 176];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderSubTab {
    Body,
    HeightAndFit,
    Presets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceSubTab {
    Morphs,
    FacialHair,
    Tattoos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutfitsSubTab {
    PreMade,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminSubTab {
    Items,
    Player,
    Limits,
    AuditLog,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModalKind {
    None,
    ConfirmPurchaseItem(u32),
    ConfirmPurchaseOutfit(String),
    NewOutfitName,
    RenameOutfit(String),
    SaveCharName,
    AdminPinEntry,
    AdminSetPin,
    AdminEditPrice(u32),
    ConfirmBuyAll(u8),
    ImportOutfitCode,
    ShareOutfitResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragTarget {
    Body(usize),
    Height,
    Fit(usize),
    Face(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum HitAction {
    SelectTab(MainTab),
    TogglePreviewWhileBrowsing,
    ToggleCategoryMenu,
    BuyAllPrompt(u8),
    ToggleForceOutfit,
    ToggleDressAnimation,
    ToggleSaveItemPhotos,
    ClearItemPhotos,
    OpenItemMenu(u32),
    RetakeItemPhoto(u32),
    CloseItemMenu,
    RetryWardrobeSync,
    OpenImportOutfitModal,
    ShareCustomOutfit(String),
    PasteModalText,
    PreviewImportedOutfit,
    CopyShortShareCode,
    CopyOfflineShareCode,
    CloseCategoryMenu,
    StepCategory(i32),
    SelectCategory(usize),
    SelectItemRow(usize),
    PrimaryItemAction(u32),
    RemoveItemAction(u32),
    CycleFilter,
    CycleSort,
    FocusSearch,
    ClearSearch,
    // Body & Face sliders
    SelectSliderSubTab(SliderSubTab),
    SelectBodyGroup(usize),
    SelectFaceSubTab(FaceSubTab),
    SelectFaceSection(usize),
    DragSlider {
        target: DragTarget,
        x0: i32,
        x1: i32,
    },
    ResetSingleSlider(DragTarget),
    SaveSliders,
    CancelSliders,
    ResetAllBodySliders,
    ResetAllFaceSliders,
    ResetHeightAndFit,
    ApplyBodyPreset(usize),
    // Outfits
    SelectOutfitsSubTab(OutfitsSubTab),
    SelectOutfitRow(usize),
    PrimaryPremadeOutfit(String),
    CreateCustomOutfitPrompt,
    EquipCustomOutfit(String),
    PreviewCustomOutfit(String),
    RefreshCustomOutfitThumb(String),
    UpdateCustomOutfit(String),
    DuplicateCustomOutfit(String),
    RenameCustomOutfitPrompt(String),
    DeleteCustomOutfit(String),
    ToggleOutfitStripped,
    // Camera
    SelectCameraPreset(CameraPreset),
    CameraYaw(f32),
    CameraZoom(f32),
    // Saved Characters
    SaveCharPrompt,
    LoadSavedChar(String),
    DeleteSavedChar(String),
    SwitchCharacter(CharacterId),
    // Settings
    ToggleFreeMode,
    StartRebindOpenKey,
    ManualSave,
    RunViseSorMigration,
    SaveDebugReport,
    // Management / Admin
    SelectAdminSubTab(AdminSubTab),
    ToggleAdminLock,
    OpenAdminPinPrompt,
    OpenAdminSetPinPrompt,
    AdminToggleItemEnabled(u32),
    AdminToggleItemFeatured(u32),
    AdminEditItemPricePrompt(u32),
    AdminGrantItem(u32),
    AdminRevokeItem(u32),
    AdminGrantOutfit(String),
    AdminResetCharacter,
    AdminAdjustLimit {
        field: u8,
        delta: f32,
    },
    FocusOnly,
    // Modals & Window
    ConfirmModal,
    CloseModal,
    CloseMenu,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HitBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub action: HitAction,
}

impl HitBox {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
}

pub struct StudioFonts {
    pub title: Atlas,
    pub heading: Atlas,
    pub body: Atlas,
    pub small: Atlas,
    pub scale: f32,
}

impl StudioFonts {
    pub fn new(source: &dyn FontSource, scale: f32) -> Self {
        let px = |base: f32| (base * scale).round().max(9.0) as u32;
        Self {
            title: source.atlas(Face::Bold, px(24.0)),
            heading: source.atlas(Face::Bold, px(16.0)),
            body: source.atlas(Face::Body, px(15.0)),
            small: source.atlas(Face::Body, px(13.0)),
            scale,
        }
    }
}

#[inline]
pub fn sc(val: f32, s: f32) -> i32 {
    (val * s).round() as i32
}


fn blend_px(cv: &mut Canvas, x: i32, y: i32, colour: Colour, cover: f32) {
    if x < 0 || y < 0 || x >= cv.w || y >= cv.h || cover <= 0.0 || cv.y_clipped(y) {
        return;
    }
    let cover = cover.min(1.0);
    let at = ((y * cv.w + x) * 4) as usize;
    let a = (colour[3] as f32) * cover * (cv.fade as f32 / 255.0);
    let p = &mut cv.px[at..at + 4];
    for c in 0..3 {
        let src = colour[c] as f32 * a / 255.0;
        p[c] = (src + p[c] as f32 * (255.0 - a) / 255.0).min(255.0).round() as u8;
    }
    p[3] = (a + p[3] as f32 * (255.0 - a) / 255.0).min(255.0).round() as u8;
}

fn rounded_distance(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Filled rounded rectangle with antialiased corners.
pub fn fill_round(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, radius: f32, col: Colour) {
    if w <= 0 || h <= 0 {
        return;
    }
    cv.fill_rounded_rect(x, y, x + w, y + h, radius, col);
}

/// Antialiased rounded outline, drawn inside the box.
pub fn stroke_round(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, radius: f32, width: f32, col: Colour) {
    if w <= 1 || h <= 1 {
        return;
    }
    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    let r = radius.max(0.0).min(w as f32 / 2.0).min(h as f32 / 2.0);
    for py in (y - 1)..(y + h + 1) {
        for px in (x - 1)..(x + w + 1) {
            let d = rounded_distance(px as f32 + 0.5, py as f32 + 0.5, x0, y0, x1, y1, r);
            let outer = (0.5 - d).clamp(0.0, 1.0);
            let inner = (0.5 - (d + width)).clamp(0.0, 1.0);
            blend_px(cv, px, py, col, outer - inner);
        }
    }
}

/// Antialiased filled circle.
pub fn fill_circle(cv: &mut Canvas, cx: f32, cy: f32, radius: f32, col: Colour) {
    let pad = radius + 1.0;
    for y in ((cy - pad).floor() as i32)..((cy + pad).ceil() as i32) {
        for x in ((cx - pad).floor() as i32)..((cx + pad).ceil() as i32) {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            blend_px(cv, x, y, col, (radius + 0.5 - d).clamp(0.0, 1.0));
        }
    }
}

pub fn line(cv: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, col: Colour) {
    cv.stroke_line(x0.round() as i32, y0.round() as i32, x1.round() as i32, y1.round() as i32, width, col);
}

/// Right-aligned text.
pub fn draw_text_right(cv: &mut Canvas, atlas: &Atlas, right: i32, baseline: i32, text: &str, col: Colour) {
    let tw = atlas.measure(text) as i32;
    cv.text(atlas, right - tw, baseline, text, col);
}

/// A pill-shaped switch.
pub fn draw_switch(cv: &mut Canvas, on: bool, x: i32, y: i32, w: i32, h: i32) {
    let track = if on { RED } else { [255, 255, 255, 34] };
    fill_round(cv, x, y, w, h, h as f32 / 2.0, track);
    let kr = h as f32 / 2.0 - (h as f32 * 0.16);
    let kx = if on { (x + w) as f32 - h as f32 / 2.0 } else { x as f32 + h as f32 / 2.0 };
    fill_circle(cv, kx, y as f32 + h as f32 / 2.0, kr, if on { TEXT_PRI } else { [196, 194, 190, 255] });
}

pub fn fill_rect(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, col: Colour) {
    if w > 0 && h > 0 {
        cv.fill(x, y, x + w, y + h, col);
    }
}

pub fn stroke_rect(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, col: Colour) {
    if w <= 1 || h <= 1 {
        return;
    }
    cv.fill(x, y, x + w, y + 1, col);
    cv.fill(x, y + h - 1, x + w, y + h, col);
    cv.fill(x, y, x + 1, y + h, col);
    cv.fill(x + w - 1, y, x + w, y + h, col);
}

pub fn draw_text_clipped(
    cv: &mut Canvas,
    atlas: &Atlas,
    x: i32,
    y: i32,
    max_w: i32,
    text: &str,
    col: Colour,
) {
    if max_w <= 4 || text.is_empty() {
        return;
    }
    if atlas.measure(text) as i32 <= max_w {
        cv.text(atlas, x, y, text, col);
        return;
    }
    let mut out = String::new();
    let ell = "...";
    let ell_w = atlas.measure(ell) as i32;
    for ch in text.chars() {
        out.push(ch);
        if atlas.measure(&out) as i32 + ell_w > max_w {
            out.pop();
            break;
        }
    }
    out.push_str(ell);
    cv.text(atlas, x, y, &out, col);
}

#[inline]
pub fn baseline_center(y: i32, h: i32, atlas: &Atlas) -> i32 {
    y + (h + (atlas.height() * 2) / 3) / 2
}

pub fn draw_badge(
    cv: &mut Canvas,
    atlas: &Atlas,
    x: i32,
    y: i32,
    h: i32,
    label: &str,
    bg: Colour,
    fg: Colour,
    s: f32,
) -> i32 {
    let pad = sc(8.0, s);
    let w = (atlas.measure(label) as i32) + pad * 2;
    fill_round(cv, x, y, w, h, h as f32 / 2.0, bg);
    let ty = baseline_center(y, h, atlas);
    cv.text(atlas, x + pad, ty, label, fg);
    w
}

pub fn draw_button(
    cv: &mut Canvas,
    hits: &mut Vec<HitBox>,
    atlas: &Atlas,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    label: &str,
    primary: bool,
    hovered: bool,
    action: HitAction,
) {
    let radius = (h as f32 * 0.28).clamp(6.0, 10.0);
    if primary {
        fill_round(cv, x, y, w, h, radius, if hovered { RED_BRIGHT } else { RED });
    } else {
        fill_round(cv, x, y, w, h, radius, if hovered { BG_HOVER } else { BG_ELEVATED });
    }
    let tw = atlas.measure(label) as i32;
    let tx = x + ((w - tw) / 2).max(4);
    let ty = baseline_center(y, h, atlas);
    draw_text_clipped(cv, atlas, tx, ty, w - 8, label, TEXT_PRI);
    hits.push(HitBox {
        x0: x,
        y0: y,
        x1: x + w,
        y1: y + h,
        action,
    });
}

/// Text-only button: no fill until hovered. For quiet secondary actions.
pub fn draw_quiet_button(
    cv: &mut Canvas,
    hits: &mut Vec<HitBox>,
    atlas: &Atlas,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    label: &str,
    hovered: bool,
    col: Colour,
    action: HitAction,
) {
    if hovered {
        fill_round(cv, x, y, w, h, (h as f32 * 0.28).clamp(6.0, 10.0), BG_HOVER);
    }
    let tw = atlas.measure(label) as i32;
    let tx = x + ((w - tw) / 2).max(2);
    let ty = baseline_center(y, h, atlas);
    draw_text_clipped(cv, atlas, tx, ty, w - 4, label, if hovered { TEXT_PRI } else { col });
    hits.push(HitBox { x0: x, y0: y, x1: x + w, y1: y + h, action });
}

/// Underline tab used for sub-sections. Returns its width.
pub fn draw_underline_tab(
    cv: &mut Canvas,
    hits: &mut Vec<HitBox>,
    atlas: &Atlas,
    x: i32,
    y: i32,
    h: i32,
    label: &str,
    active: bool,
    hovered: bool,
    s: f32,
    action: HitAction,
) -> i32 {
    let w = atlas.measure(label) as i32 + sc(4.0, s);
    let col = if active || hovered { TEXT_PRI } else { TEXT_MUTED };
    cv.text(atlas, x + sc(2.0, s), baseline_center(y, h, atlas), label, col);
    if active {
        let uy = y + h - sc(2.0, s);
        fill_round(cv, x + sc(2.0, s), uy, w - sc(4.0, s), sc(2.0, s).max(2), 1.0, RED);
    }
    hits.push(HitBox { x0: x - sc(6.0, s), y0: y, x1: x + w + sc(6.0, s), y1: y + h, action });
    w
}

/// Consistent 1.4px line icons on a square grid, one per navigation tab.
pub fn draw_tab_icon(cv: &mut Canvas, tab: MainTab, x: i32, y: i32, sz: i32, col: Colour) {
    let s = sz as f32;
    let (x, y) = (x as f32, y as f32);
    let w = (s / 12.0).max(1.25);
    let l = |cv: &mut Canvas, a: f32, b: f32, c: f32, d: f32| {
        cv.stroke_line((x + a * s).round() as i32, (y + b * s).round() as i32, (x + c * s).round() as i32, (y + d * s).round() as i32, w, col);
    };
    let ring = |cv: &mut Canvas, cx: f32, cy: f32, r: f32| {
        let rr = (r * s).round().max(2.0) as i32;
        // stroke_circle centres on the integer point; offset by half a pixel for crispness.
        cv.stroke_circle((x + cx * s).round() as i32, (y + cy * s).round() as i32, rr, w, col);
    };
    let rrect = |cv: &mut Canvas, a: f32, b: f32, c: f32, d: f32, r: f32| {
        stroke_round(cv, (x + a * s).round() as i32, (y + b * s).round() as i32, ((c - a) * s).round() as i32, ((d - b) * s).round() as i32, r * s, w, col);
    };
    match tab {
        MainTab::Overview => {
            rrect(cv, 0.08, 0.08, 0.44, 0.44, 0.08);
            rrect(cv, 0.56, 0.08, 0.92, 0.44, 0.08);
            rrect(cv, 0.08, 0.56, 0.44, 0.92, 0.08);
            rrect(cv, 0.56, 0.56, 0.92, 0.92, 0.08);
        }
        MainTab::Wardrobe => {
            // Hanger
            ring(cv, 0.5, 0.16, 0.09);
            l(cv, 0.5, 0.25, 0.5, 0.36);
            l(cv, 0.5, 0.36, 0.08, 0.66);
            l(cv, 0.5, 0.36, 0.92, 0.66);
            l(cv, 0.08, 0.66, 0.92, 0.66);
        }
        MainTab::Store => {
            // Shopping bag
            rrect(cv, 0.14, 0.32, 0.86, 0.92, 0.1);
            cv.stroke_line((x + 0.34 * s).round() as i32, (y + 0.34 * s).round() as i32, (x + 0.34 * s).round() as i32, (y + 0.22 * s).round() as i32, w, col);
            cv.stroke_line((x + 0.66 * s).round() as i32, (y + 0.34 * s).round() as i32, (x + 0.66 * s).round() as i32, (y + 0.22 * s).round() as i32, w, col);
            ring(cv, 0.5, 0.22, 0.16);
            // cover lower half of the handle ring
            fill_rect(cv, (x + 0.3 * s) as i32, (y + 0.24 * s) as i32, (0.4 * s) as i32, (0.12 * s) as i32 + 1, BG_PANEL);
        }
        MainTab::Outfits => {
            // T-shirt outline
            l(cv, 0.36, 0.1, 0.12, 0.26);
            l(cv, 0.12, 0.26, 0.24, 0.44);
            l(cv, 0.24, 0.44, 0.28, 0.38);
            l(cv, 0.28, 0.38, 0.28, 0.9);
            l(cv, 0.28, 0.9, 0.72, 0.9);
            l(cv, 0.72, 0.9, 0.72, 0.38);
            l(cv, 0.72, 0.38, 0.76, 0.44);
            l(cv, 0.76, 0.44, 0.88, 0.26);
            l(cv, 0.88, 0.26, 0.64, 0.1);
            l(cv, 0.64, 0.1, 0.58, 0.2);
            l(cv, 0.58, 0.2, 0.42, 0.2);
            l(cv, 0.42, 0.2, 0.36, 0.1);
        }
        MainTab::Body => {
            // Figure
            ring(cv, 0.5, 0.16, 0.11);
            l(cv, 0.5, 0.3, 0.5, 0.62);
            l(cv, 0.26, 0.42, 0.74, 0.42);
            l(cv, 0.5, 0.62, 0.34, 0.92);
            l(cv, 0.5, 0.62, 0.66, 0.92);
        }
        MainTab::Hairstyles => {
            // Comb
            rrect(cv, 0.1, 0.14, 0.9, 0.4, 0.08);
            for k in 0..5 {
                let tx = 0.2 + k as f32 * 0.15;
                l(cv, tx, 0.4, tx, 0.86);
            }
        }
        MainTab::Makeup => {
            // Lipstick
            rrect(cv, 0.32, 0.46, 0.68, 0.92, 0.06);
            l(cv, 0.38, 0.46, 0.38, 0.22);
            l(cv, 0.38, 0.22, 0.62, 0.1);
            l(cv, 0.62, 0.1, 0.62, 0.46);
            l(cv, 0.32, 0.6, 0.68, 0.6);
        }
        MainTab::FaceDetails => {
            ring(cv, 0.5, 0.5, 0.4);
            fill_circle(cv, x + 0.38 * s, y + 0.44 * s, w * 0.8, col);
            fill_circle(cv, x + 0.62 * s, y + 0.44 * s, w * 0.8, col);
            l(cv, 0.38, 0.66, 0.62, 0.66);
        }
        MainTab::Accessories => {
            // Glasses
            ring(cv, 0.27, 0.56, 0.18);
            ring(cv, 0.73, 0.56, 0.18);
            l(cv, 0.45, 0.52, 0.55, 0.52);
            l(cv, 0.09, 0.5, 0.04, 0.36);
            l(cv, 0.91, 0.5, 0.96, 0.36);
        }
        MainTab::SavedCharacters => {
            // Bookmark
            l(cv, 0.24, 0.08, 0.76, 0.08);
            l(cv, 0.76, 0.08, 0.76, 0.92);
            l(cv, 0.76, 0.92, 0.5, 0.72);
            l(cv, 0.5, 0.72, 0.24, 0.92);
            l(cv, 0.24, 0.92, 0.24, 0.08);
        }
        MainTab::Settings => {
            ring(cv, 0.5, 0.5, 0.16);
            ring(cv, 0.5, 0.5, 0.36);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (c, sn) = (a.cos(), a.sin());
                l(cv, 0.5 + c * 0.36, 0.5 + sn * 0.36, 0.5 + c * 0.48, 0.5 + sn * 0.48);
            }
        }
        MainTab::Admin => {
            // Sliders
            for (k, kx) in [(0, 0.32f32), (1, 0.66), (2, 0.44)] {
                let yy = 0.2 + k as f32 * 0.3;
                l(cv, 0.08, yy, 0.92, yy);
                fill_circle(cv, x + kx * s, y + yy * s, w * 1.7, col);
                fill_circle(cv, x + kx * s, y + yy * s, w * 0.8, BG_PANEL);
            }
        }
    }
}

/// Small line glyphs used by the camera bar and controls.
#[derive(Clone, Copy)]
pub enum Glyph {
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    RotateLeft,
    RotateRight,
    Plus,
    Minus,
    Close,
    Search,
    Reset,
    Check,
}

pub fn draw_glyph(cv: &mut Canvas, g: Glyph, cx: f32, cy: f32, sz: f32, col: Colour) {
    let w = (sz / 11.0).max(1.3);
    let h = sz / 2.0;
    let l = |cv: &mut Canvas, a: f32, b: f32, c: f32, d: f32| {
        cv.stroke_line((cx + a).round() as i32, (cy + b).round() as i32, (cx + c).round() as i32, (cy + d).round() as i32, w, col);
    };
    match g {
        Glyph::ChevronLeft => {
            l(cv, h * 0.3, -h * 0.6, -h * 0.3, 0.0);
            l(cv, -h * 0.3, 0.0, h * 0.3, h * 0.6);
        }
        Glyph::ChevronRight => {
            l(cv, -h * 0.3, -h * 0.6, h * 0.3, 0.0);
            l(cv, h * 0.3, 0.0, -h * 0.3, h * 0.6);
        }
        Glyph::ChevronDown => {
            l(cv, -h * 0.6, -h * 0.3, 0.0, h * 0.3);
            l(cv, 0.0, h * 0.3, h * 0.6, -h * 0.3);
        }
        Glyph::RotateLeft | Glyph::RotateRight => {
            let r = h * 0.72;
            let flip = if matches!(g, Glyph::RotateRight) { -1.0 } else { 1.0 };
            let steps = 22;
            let mut prev: Option<(f32, f32)> = None;
            for k in 0..=steps {
                let a = -std::f32::consts::FRAC_PI_2 * 0.6 + (k as f32 / steps as f32) * std::f32::consts::PI * 1.55;
                let px = cx + flip * r * a.cos();
                let py = cy + r * a.sin() + h * 0.08;
                if let Some((qx, qy)) = prev {
                    cv.stroke_line(qx.round() as i32, qy.round() as i32, px.round() as i32, py.round() as i32, w, col);
                }
                prev = Some((px, py));
            }
            // Arrow head at the top end of the arc.
            let a0 = -std::f32::consts::FRAC_PI_2 * 0.6;
            let ex = flip * r * a0.cos();
            let ey = r * a0.sin() + h * 0.08;
            l(cv, ex, ey, ex - flip * h * 0.42, ey - h * 0.1);
            l(cv, ex, ey, ex + flip * h * 0.05, ey + h * 0.45);
        }
        Glyph::Plus => {
            l(cv, -h * 0.6, 0.0, h * 0.6, 0.0);
            l(cv, 0.0, -h * 0.6, 0.0, h * 0.6);
        }
        Glyph::Minus => {
            l(cv, -h * 0.6, 0.0, h * 0.6, 0.0);
        }
        Glyph::Close => {
            l(cv, -h * 0.5, -h * 0.5, h * 0.5, h * 0.5);
            l(cv, h * 0.5, -h * 0.5, -h * 0.5, h * 0.5);
        }
        Glyph::Search => {
            cv.stroke_circle((cx - h * 0.15).round() as i32, (cy - h * 0.15).round() as i32, (h * 0.5).round() as i32, w, col);
            l(cv, h * 0.22, h * 0.22, h * 0.62, h * 0.62);
        }
        Glyph::Reset => {
            let r = h * 0.62;
            let steps = 20;
            let mut prev: Option<(f32, f32)> = None;
            for k in 0..=steps {
                let a = -std::f32::consts::FRAC_PI_2 + 0.5 + (k as f32 / steps as f32) * std::f32::consts::PI * 1.7;
                let px = cx + r * a.cos();
                let py = cy + r * a.sin();
                if let Some((qx, qy)) = prev {
                    cv.stroke_line(qx.round() as i32, qy.round() as i32, px.round() as i32, py.round() as i32, w, col);
                }
                prev = Some((px, py));
            }
            let a0 = -std::f32::consts::FRAC_PI_2 + 0.5;
            let ex = r * a0.cos();
            let ey = r * a0.sin();
            l(cv, ex, ey, ex - h * 0.1, ey - h * 0.4);
            l(cv, ex, ey, ex + h * 0.4, ey - h * 0.05);
        }
        Glyph::Check => {
            l(cv, -h * 0.55, 0.0, -h * 0.15, h * 0.4);
            l(cv, -h * 0.15, h * 0.4, h * 0.6, -h * 0.4);
        }
    }
}

pub fn vk_label(vk: u32) -> String {
    match vk {
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x2D => "Insert".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        _ => format!("Key {}", vk),
    }
}

pub fn tab_display_label(tab: MainTab) -> &'static str {
    match tab {
        MainTab::Body => "Body",
        MainTab::Store => "Clothing Store",
        MainTab::SavedCharacters => "Saved Looks",
        MainTab::Admin => "Management",
        other => other.label(),
    }
}

/// Lightweight red neon glow border using 4 concentric alpha-stepped rounded strokes (no blur cost).
pub fn draw_neon_border(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, radius: f32, s: f32, strong: bool) {
    let rings: &[(f32, u8)] = if strong {
        &[(6.0, 16), (4.0, 30), (2.5, 60), (1.2, 125)]
    } else {
        &[(3.0, 18), (1.5, 44)]
    };
    for &(off, alpha) in rings {
        let e = sc(off, s).max(1);
        stroke_round(cv, x - e, y - e, w + e * 2, h + e * 2, radius + e as f32, (1.4 * s).max(1.0), [214, 34, 54, alpha]);
    }
    stroke_round(cv, x, y, w, h, radius, (1.35 * s).max(1.1), [232, 50, 70, if strong { 240 } else { 195 }]);
}

/// Crisp 1.4px vector shopping cart icon for Buy buttons.
pub fn draw_cart_icon(cv: &mut Canvas, x: i32, y: i32, sz: i32, col: Colour) {
    let s = sz as f32;
    let (x, y) = (x as f32, y as f32);
    let w = (s / 11.0).max(1.2);
    let l = |cv: &mut Canvas, a: f32, b: f32, c: f32, d: f32| {
        cv.stroke_line((x + a * s).round() as i32, (y + b * s).round() as i32, (x + c * s).round() as i32, (y + d * s).round() as i32, w, col);
    };
    l(cv, 0.08, 0.18, 0.24, 0.18);
    l(cv, 0.24, 0.18, 0.34, 0.66);
    l(cv, 0.34, 0.66, 0.84, 0.66);
    l(cv, 0.27, 0.32, 0.90, 0.32);
    l(cv, 0.90, 0.32, 0.82, 0.66);
    cv.stroke_circle((x + 0.42 * s).round() as i32, (y + 0.84 * s).round() as i32, ((0.08 * s).round().max(1.0) as i32), w, col);
    cv.stroke_circle((x + 0.76 * s).round() as i32, (y + 0.84 * s).round() as i32, ((0.08 * s).round().max(1.0) as i32), w, col);
}
