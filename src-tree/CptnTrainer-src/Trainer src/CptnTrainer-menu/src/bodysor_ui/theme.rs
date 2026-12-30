//! Theme palette, typography, crisp vector icons, UI primitives, and hit-test actions.

use bodysor_core::state::CharacterId;
use bodysor_core::ui::{CameraPreset, MainTab};

use crate::font::{Atlas, Face, FontSource};
use crate::paint::{Canvas, Colour};

// Obsidian charcoal + crimson red palette (SOR ecosystem)
pub const BG_PANEL: Colour = [13, 14, 18, 244];
pub const BG_RAIL: Colour = [9, 10, 14, 250];
pub const BG_SURFACE: Colour = [21, 23, 31, 242];
pub const BG_ELEVATED: Colour = [29, 32, 43, 246];
pub const BG_HOVER: Colour = [39, 43, 58, 248];
pub const BG_SELECTED: Colour = [64, 20, 29, 248];
pub const BORDER: Colour = [44, 49, 64, 235];
pub const BORDER_RED: Colour = [217, 30, 54, 255];

pub const RED: Colour = [217, 30, 54, 255];
pub const RED_BRIGHT: Colour = [242, 48, 72, 255];
pub const RED_DIM: Colour = [122, 18, 34, 235];

pub const TEXT_PRI: Colour = [244, 245, 248, 255];
pub const TEXT_SEC: Colour = [176, 182, 198, 255];
pub const TEXT_MUTED: Colour = [122, 130, 152, 255];

pub const GREEN: Colour = [34, 197, 94, 255];
pub const GREEN_BG: Colour = [18, 56, 34, 235];
pub const AMBER: Colour = [245, 158, 11, 255];
pub const AMBER_BG: Colour = [66, 44, 12, 240];
pub const SLATE_BG: Colour = [36, 41, 54, 230];
pub const SLATE_TXT: Colour = [148, 160, 184, 255];
pub const MODAL_SCRIM: Colour = [4, 5, 8, 185];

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragTarget {
    Body(usize),
    Height,
    Fit(usize),
    Face(usize),
}

#[derive(Clone, Debug)]
pub enum HitAction {
    SelectTab(MainTab),
    TogglePreviewWhileBrowsing,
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

#[derive(Clone, Debug)]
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
            title: source.atlas(Face::Bold, px(22.0)),
            heading: source.atlas(Face::Bold, px(15.0)),
            body: source.atlas(Face::Body, px(13.5)),
            small: source.atlas(Face::Body, px(11.5)),
            scale,
        }
    }
}

#[inline]
pub fn sc(val: f32, s: f32) -> i32 {
    (val * s).round() as i32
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
    fill_rect(cv, x, y, w, h, bg);
    stroke_rect(cv, x, y, w, h, [fg[0], fg[1], fg[2], 90]);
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
    let bg = if primary {
        if hovered { RED_BRIGHT } else { RED }
    } else if hovered {
        BG_HOVER
    } else {
        BG_ELEVATED
    };
    let brd = if primary { RED_BRIGHT } else { BORDER };
    fill_rect(cv, x, y, w, h, bg);
    stroke_rect(cv, x, y, w, h, brd);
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

/// Draws a crisp geometric 14x14 icon for each of the 12 navigation tabs.
pub fn draw_tab_icon(cv: &mut Canvas, tab: MainTab, x: i32, y: i32, sz: i32, col: Colour) {
    let u = (sz / 7).max(2);
    match tab {
        MainTab::Overview => {
            // 2x2 dashboard grid
            let b = sz / 2 - 1;
            fill_rect(cv, x, y, b, b, col);
            fill_rect(cv, x + b + 2, y, b, b, col);
            fill_rect(cv, x, y + b + 2, b, b, col);
            fill_rect(cv, x + b + 2, y + b + 2, b, b, col);
        }
        MainTab::Wardrobe => {
            // Hanger / wardrobe silhouette
            fill_rect(cv, x + sz / 2 - 1, y, 2, u + 1, col);
            fill_rect(cv, x + 2, y + u + 1, sz - 4, 2, col);
            stroke_rect(cv, x + 1, y + u + 3, sz - 2, sz - u - 3, col);
        }
        MainTab::Store => {
            // Shopping bag
            stroke_rect(cv, x + 3, y, sz - 6, u + 2, col);
            fill_rect(cv, x + 1, y + u + 1, sz - 2, sz - u - 1, col);
            fill_rect(cv, x + 4, y + u + 3, sz - 8, 2, BG_RAIL);
        }
        MainTab::Outfits => {
            // Layered outfit cards
            stroke_rect(cv, x, y + 3, sz - 4, sz - 4, col);
            fill_rect(cv, x + 3, y, sz - 4, sz - 4, col);
            fill_rect(cv, x + 5, y + 3, sz - 8, 2, BG_RAIL);
        }
        MainTab::Body => {
            // Sliders icon (3 horizontal tracks with knobs)
            for row in 0..3 {
                let ry = y + 2 + row * ((sz - 4) / 2);
                fill_rect(cv, x, ry, sz, 2, col);
                let kx = match row {
                    0 => x + sz / 4,
                    1 => x + (sz * 3) / 5,
                    _ => x + sz / 3,
                };
                fill_rect(cv, kx, ry - 2, 3, 6, col);
            }
        }
        MainTab::Hairstyles => {
            // Stylized wave / comb
            fill_rect(cv, x + 1, y + 1, sz - 2, 3, col);
            for i in 0..4 {
                fill_rect(cv, x + 2 + i * ((sz - 4) / 3), y + 4, 2, sz - 5, col);
            }
        }
        MainTab::Makeup => {
            // Sparkle / diamond
            let cx = x + sz / 2;
            let cy = y + sz / 2;
            fill_rect(cv, cx - 1, y, 2, sz, col);
            fill_rect(cv, x, cy - 1, sz, 2, col);
            fill_rect(cv, cx - 3, cy - 3, 6, 6, col);
        }
        MainTab::FaceDetails => {
            // Face profile frame
            stroke_rect(cv, x + 2, y + 1, sz - 4, sz - 2, col);
            fill_rect(cv, x + 4, y + sz / 3, 2, 2, col);
            fill_rect(cv, x + sz - 6, y + sz / 3, 2, 2, col);
            fill_rect(cv, x + 5, y + (sz * 2) / 3, sz - 10, 2, col);
        }
        MainTab::Accessories => {
            // Shades / glasses icon
            let lw = (sz - 4) / 2;
            stroke_rect(cv, x, y + sz / 3, lw, sz / 2 - 1, col);
            stroke_rect(cv, x + lw + 3, y + sz / 3, lw, sz / 2 - 1, col);
            fill_rect(cv, x + lw, y + sz / 2, 3, 2, col);
        }
        MainTab::SavedCharacters => {
            // Person silhouette
            let hw = sz / 2 - 1;
            fill_rect(cv, x + (sz - hw) / 2, y + 1, hw, hw, col);
            fill_rect(cv, x + 1, y + hw + 3, sz - 2, sz - hw - 4, col);
        }
        MainTab::Settings => {
            // Gear / cog
            let m = sz / 3;
            stroke_rect(cv, x + 2, y + 2, sz - 4, sz - 4, col);
            fill_rect(cv, x + m, y + m, sz - 2 * m, sz - 2 * m, col);
            fill_rect(cv, x + sz / 2 - 1, y, 2, 2, col);
            fill_rect(cv, x + sz / 2 - 1, y + sz - 2, 2, 2, col);
            fill_rect(cv, x, y + sz / 2 - 1, 2, 2, col);
            fill_rect(cv, x + sz - 2, y + sz / 2 - 1, 2, 2, col);
        }
        MainTab::Admin => {
            // Shield / lock
            stroke_rect(cv, x + 2, y + 1, sz - 4, sz - 3, col);
            fill_rect(cv, x + 4, y + 4, sz - 8, sz - 8, col);
            fill_rect(cv, x + sz / 2 - 1, y + 6, 2, sz - 10, BG_RAIL);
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
        MainTab::SavedCharacters => "Saved",
        MainTab::Admin => "Management",
        other => other.label(),
    }
}
