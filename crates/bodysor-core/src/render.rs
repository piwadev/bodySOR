//! Premium dark charcoal & crimson red CPU renderer for bodySOR.
//! Produces an RGBA framebuffer suitable for both the Win32 layered overlay
//! and offline PNG preview rendering.

use crate::catalog::Catalog;
use crate::font;
use crate::sliders::{BODY_CONTROLS, FACE_CONTROLS, FIT_CONTROLS};
use crate::state::BodySorState;
use crate::ui::{CameraPreset, ConfirmModal, MainTab, UiApp};

#[derive(Clone, Copy)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

const BG_ROOT: Rgba = Rgba(10, 10, 13, 238);
const BG_RAIL: Rgba = Rgba(14, 14, 19, 245);
const BG_CARD: Rgba = Rgba(22, 22, 29, 242);
const BG_CARD_ALT: Rgba = Rgba(28, 28, 36, 245);
const BG_CARD_SEL: Rgba = Rgba(42, 18, 24, 250);
const BORDER_SUBTLE: Rgba = Rgba(46, 46, 58, 255);
const BORDER_RED: Rgba = Rgba(229, 25, 55, 255);
const ACCENT_RED: Rgba = Rgba(229, 25, 55, 255);
const ACCENT_RED_BRIGHT: Rgba = Rgba(255, 56, 86, 255);
const ACCENT_GREEN: Rgba = Rgba(46, 204, 113, 255);
const ACCENT_AMBER: Rgba = Rgba(243, 156, 18, 255);
const TEXT_WHITE: Rgba = Rgba(244, 244, 248, 255);
const TEXT_MUTED: Rgba = Rgba(158, 160, 174, 255);
const TEXT_DIM: Rgba = Rgba(106, 108, 122, 255);

pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            rgba: vec![0; (w as usize) * (h as usize) * 4],
        }
    }

    pub fn clear(&mut self, c: Rgba) {
        for px in self.rgba.chunks_exact_mut(4) {
            px[0] = c.0;
            px[1] = c.1;
            px[2] = c.2;
            px[3] = c.3;
        }
    }

    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, c: Rgba) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let idx = ((y as usize) * (self.w as usize) + (x as usize)) * 4;
        if c.3 == 255 {
            self.rgba[idx] = c.0;
            self.rgba[idx + 1] = c.1;
            self.rgba[idx + 2] = c.2;
            self.rgba[idx + 3] = 255;
        } else if c.3 > 0 {
            let a = c.3 as u32;
            let inv = 255 - a;
            self.rgba[idx] = ((c.0 as u32 * a + self.rgba[idx] as u32 * inv) / 255) as u8;
            self.rgba[idx + 1] = ((c.1 as u32 * a + self.rgba[idx + 1] as u32 * inv) / 255) as u8;
            self.rgba[idx + 2] = ((c.2 as u32 * a + self.rgba[idx + 2] as u32 * inv) / 255) as u8;
            self.rgba[idx + 3] = self.rgba[idx + 3].saturating_add(c.3);
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        let x0 = x.max(0).min(self.w as i32);
        let y0 = y.max(0).min(self.h as i32);
        let x1 = (x + w).max(0).min(self.w as i32);
        let y1 = (y + h).max(0).min(self.h as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_px(px, py, c);
            }
        }
    }

    pub fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        self.fill_rect(x, y, w, 1, c);
        self.fill_rect(x, y + h - 1, w, 1, c);
        self.fill_rect(x, y, 1, h, c);
        self.fill_rect(x + w - 1, y, 1, h, c);
    }

    pub fn draw_text(&mut self, x: i32, y: i32, scale: i32, c: Rgba, text: &str) {
        let mut cx = x;
        for ch in text.chars() {
            let g = font::glyph(ch);
            for (row, &bits) in g.iter().enumerate() {
                for col in 0..5 {
                    if (bits & (1 << (4 - col))) != 0 {
                        self.fill_rect(cx + col * scale, y + (row as i32) * scale, scale, scale, c);
                    }
                }
            }
            cx += 6 * scale;
        }
    }

    pub fn draw_text_trunc(&mut self, x: i32, y: i32, scale: i32, c: Rgba, text: &str, max_chars: usize) {
        if text.chars().count() <= max_chars {
            self.draw_text(x, y, scale, c, text);
        } else {
            let mut s: String = text.chars().take(max_chars.saturating_sub(2)).collect();
            s.push_str("..");
            self.draw_text(x, y, scale, c, &s);
        }
    }

    /// Original bodySOR geometric crest logo (crimson emblem + sleek silhouette bars).
    pub fn draw_logo(&mut self, x: i32, y: i32) {
        self.fill_rect(x, y, 32, 32, Rgba(34, 14, 20, 255));
        self.stroke_rect(x, y, 32, 32, ACCENT_RED);
        self.fill_rect(x + 3, y + 3, 26, 3, ACCENT_RED);
        self.fill_rect(x + 13, y + 9, 6, 5, TEXT_WHITE);
        self.fill_rect(x + 9, y + 16, 14, 6, ACCENT_RED_BRIGHT);
        self.fill_rect(x + 11, y + 22, 10, 7, TEXT_WHITE);
        self.draw_text(x + 42, y + 4, 2, TEXT_WHITE, "BODYSOR");
        self.draw_text(x + 42, y + 22, 1, ACCENT_RED_BRIGHT, "APPEARANCE STUDIO V0.01");
    }
}

/// Render the full bodySOR studio interface into canvas.
pub fn render_ui(
    canvas: &mut Canvas,
    ui: &UiApp,
    state: &BodySorState,
    catalog: &Catalog,
    offline_backdrop: bool,
) {
    if offline_backdrop {
        canvas.clear(Rgba(16, 17, 22, 255));
        let vx = 830;
        let vw = canvas.w as i32 - vx - 24;
        let vh = canvas.h as i32 - 120;
        canvas.fill_rect(vx, 72, vw, vh, Rgba(20, 22, 28, 255));
        canvas.stroke_rect(vx, 72, vw, vh, BORDER_SUBTLE);
        let cx = vx + vw / 2;
        canvas.fill_rect(cx - 24, 155, 48, 48, Rgba(45, 46, 56, 255));
        canvas.fill_rect(cx - 56, 212, 112, 140, Rgba(38, 39, 48, 255));
        canvas.fill_rect(cx - 46, 356, 38, 175, Rgba(34, 35, 44, 255));
        canvas.fill_rect(cx + 8, 356, 38, 175, Rgba(34, 35, 44, 255));
        canvas.draw_text(vx + 20, 92, 1, TEXT_DIM, "LIVE 3D CHARACTER VIEWPORT (IN-GAME TRANSPARENT)");
    } else {
        canvas.clear(Rgba(0, 0, 0, 0));
    }

    let shell_x = 20;
    let shell_y = 20;
    let shell_w = 790;
    let shell_h = (canvas.h as i32 - 40).max(520);

    canvas.fill_rect(shell_x, shell_y, shell_w, shell_h, BG_ROOT);
    canvas.stroke_rect(shell_x, shell_y, shell_w, shell_h, BORDER_SUBTLE);
    canvas.fill_rect(shell_x, shell_y, shell_w, 3, ACCENT_RED);

    let hdr_h = 56;
    canvas.fill_rect(shell_x + 1, shell_y + 3, shell_w - 2, hdr_h, BG_RAIL);
    canvas.fill_rect(shell_x + 1, shell_y + 3 + hdr_h, shell_w - 2, 1, BORDER_SUBTLE);
    canvas.draw_logo(shell_x + 16, shell_y + 14);

    let char_badge = format!("CHAR: {}", state.active_character.display_name().to_uppercase());
    canvas.fill_rect(shell_x + 390, shell_y + 18, 118, 24, BG_CARD_ALT);
    canvas.stroke_rect(shell_x + 390, shell_y + 18, 118, 24, BORDER_SUBTLE);
    canvas.draw_text(shell_x + 398, shell_y + 26, 1, TEXT_WHITE, &char_badge);

    let wallet_txt = if state.settings.free_mode {
        "FREE MODE".to_string()
    } else {
        format!("WALLET: ${}", state.wallet_balance)
    };
    canvas.fill_rect(shell_x + 516, shell_y + 18, 134, 24, BG_CARD_ALT);
    canvas.stroke_rect(shell_x + 516, shell_y + 18, 134, 24, ACCENT_RED);
    canvas.draw_text(shell_x + 524, shell_y + 26, 1, ACCENT_RED_BRIGHT, &wallet_txt);

    let pwb_col = if state.settings.preview_while_browsing { ACCENT_GREEN } else { TEXT_DIM };
    let pwb_txt = if state.settings.preview_while_browsing { "PREVIEW: ON" } else { "PREVIEW: OFF" };
    canvas.fill_rect(shell_x + 658, shell_y + 18, 116, 24, BG_CARD_ALT);
    canvas.stroke_rect(shell_x + 658, shell_y + 18, 116, 24, pwb_col);
    canvas.draw_text(shell_x + 668, shell_y + 26, 1, pwb_col, pwb_txt);

    let rail_x = shell_x + 1;
    let rail_y = shell_y + hdr_h + 4;
    let rail_w = 192;
    let rail_h = shell_h - hdr_h - 36;
    canvas.fill_rect(rail_x, rail_y, rail_w, rail_h, BG_RAIL);
    canvas.fill_rect(rail_x + rail_w, rail_y, 1, rail_h, BORDER_SUBTLE);

    for (i, tab) in MainTab::ALL.iter().enumerate() {
        let ty = rail_y + 10 + (i as i32) * 44;
        let active = ui.tab == *tab;
        if active {
            canvas.fill_rect(rail_x + 8, ty, rail_w - 16, 36, BG_CARD_SEL);
            canvas.fill_rect(rail_x + 8, ty, 3, 36, ACCENT_RED);
            canvas.stroke_rect(rail_x + 8, ty, rail_w - 16, 36, BORDER_RED);
        } else {
            canvas.fill_rect(rail_x + 8, ty, rail_w - 16, 36, Rgba(18, 18, 24, 220));
        }
        let icon_bg = if active { ACCENT_RED } else { BG_CARD_ALT };
        canvas.fill_rect(rail_x + 18, ty + 8, 24, 20, icon_bg);
        canvas.draw_text(rail_x + 23, ty + 14, 1, TEXT_WHITE, tab.icon_code());
        let label_col = if active { TEXT_WHITE } else { TEXT_MUTED };
        canvas.draw_text(rail_x + 50, ty + 14, 1, label_col, &tab.label().to_uppercase());
    }

    let cx = rail_x + rail_w + 18;
    let cy = rail_y + 14;
    let cw = shell_w - rail_w - 38;

    canvas.draw_text(cx, cy, 2, TEXT_WHITE, &ui.tab.label().to_uppercase());
    canvas.fill_rect(cx, cy + 20, 48, 2, ACCENT_RED);

    match ui.tab {
        MainTab::Overview => render_overview(canvas, cx, cy + 32, cw, state, catalog),
        MainTab::Wardrobe
        | MainTab::Store
        | MainTab::Hairstyles
        | MainTab::Makeup
        | MainTab::Accessories => render_item_browser(canvas, cx, cy + 32, cw, ui, state, catalog),
        MainTab::Outfits => render_outfits(canvas, cx, cy + 32, cw, ui, state, catalog),
        MainTab::Body => render_body(canvas, cx, cy + 32, cw, ui, state),
        MainTab::FaceDetails => render_face(canvas, cx, cy + 32, cw, ui, state, catalog),
        MainTab::SavedCharacters => render_saved(canvas, cx, cy + 32, cw, ui, state),
        MainTab::Settings => render_settings(canvas, cx, cy + 32, cw, ui, state),
        MainTab::Admin => render_admin(canvas, cx, cy + 32, cw, ui, state),
    }

    let fy = shell_y + shell_h - 30;
    canvas.fill_rect(shell_x + 1, fy, shell_w - 2, 29, BG_RAIL);
    canvas.fill_rect(shell_x + 1, fy, shell_w - 2, 1, BORDER_SUBTLE);
    canvas.draw_text(
        shell_x + 14,
        fy + 10,
        1,
        TEXT_DIM,
        "F3 CLOSE  |  ARROWS/MOUSE BROWSE  |  ENTER EQUIP/BUY  |  ESC CANCEL PREVIEW  |  CTRL+SHIFT+F9 REPORT",
    );

    let hud_x = (canvas.w as i32 - 426).max(830);
    let hud_w = 406;
    let hud_y = (canvas.h as i32 - 102).max(540);
    canvas.fill_rect(hud_x, hud_y, hud_w, 82, BG_ROOT);
    canvas.stroke_rect(hud_x, hud_y, hud_w, 82, BORDER_SUBTLE);
    canvas.fill_rect(hud_x, hud_y, hud_w, 2, ACCENT_RED);
    canvas.draw_text(
        hud_x + 12,
        hud_y + 10,
        1,
        TEXT_MUTED,
        &format!("PREVIEW CAMERA  |  YAW {:.0}  |  ZOOM {:.2}X", ui.camera_yaw_deg, ui.camera_zoom),
    );
    for (i, preset) in CameraPreset::ALL.iter().enumerate() {
        let bx = hud_x + 12 + (i as i32) * 77;
        let by = hud_y + 30;
        let sel = ui.camera_preset == *preset;
        canvas.fill_rect(bx, by, 72, 24, if sel { ACCENT_RED } else { BG_CARD_ALT });
        canvas.stroke_rect(bx, by, 72, 24, if sel { ACCENT_RED_BRIGHT } else { BORDER_SUBTLE });
        canvas.draw_text(bx + 6, by + 8, 1, TEXT_WHITE, &preset.label().to_uppercase());
    }
    canvas.draw_text(hud_x + 12, hud_y + 62, 1, TEXT_DIM, "Q/E ROTATE  |  WHEEL ZOOM  |  LIVE CHARACTER TRY-ON");

    if let Some(active) = ui.preview.active() {
        canvas.fill_rect(hud_x, 20, hud_w, 40, Rgba(42, 14, 20, 242));
        canvas.stroke_rect(hud_x, 20, hud_w, 40, ACCENT_RED_BRIGHT);
        canvas.draw_text(hud_x + 12, 28, 1, ACCENT_RED_BRIGHT, "TEMPORARY PREVIEW (NOT SAVED)");
        canvas.draw_text_trunc(hud_x + 12, 43, 1, TEXT_WHITE, &active.label.to_uppercase(), 48);
    }

    if let Some(ref modal) = ui.modal {
        let mx = shell_x + 180;
        let my = shell_y + 220;
        let mw = 430;
        let mh = 150;
        canvas.fill_rect(mx, my, mw, mh, Rgba(16, 16, 22, 252));
        canvas.stroke_rect(mx, my, mw, mh, ACCENT_RED);
        canvas.fill_rect(mx, my, mw, 3, ACCENT_RED);
        match modal {
            ConfirmModal::BuyItem { name, price, .. } => {
                canvas.draw_text(mx + 18, my + 18, 2, TEXT_WHITE, "CONFIRM PURCHASE");
                canvas.draw_text_trunc(mx + 18, my + 52, 1, TEXT_MUTED, &name.to_uppercase(), 56);
                canvas.draw_text(mx + 18, my + 74, 1, ACCENT_RED_BRIGHT, &format!("PRICE: ${price}   |   PERMANENT WARDROBE UNLOCK"));
            }
            ConfirmModal::BuyOutfit { name, price, pieces, .. } => {
                canvas.draw_text(mx + 18, my + 18, 2, TEXT_WHITE, "CONFIRM OUTFIT");
                canvas.draw_text_trunc(mx + 18, my + 52, 1, TEXT_MUTED, &format!("{} ({} PIECES)", name.to_uppercase(), pieces), 56);
                canvas.draw_text(mx + 18, my + 74, 1, ACCENT_RED_BRIGHT, &format!("PRICE: ${price}   |   UNLOCKS ALL PIECES"));
            }
        }
        canvas.fill_rect(mx + 18, my + 104, 160, 28, ACCENT_RED);
        canvas.draw_text(mx + 34, my + 114, 1, TEXT_WHITE, "ENTER: CONFIRM");
        canvas.fill_rect(mx + 194, my + 104, 140, 28, BG_CARD_ALT);
        canvas.draw_text(mx + 216, my + 114, 1, TEXT_MUTED, "ESC: CANCEL");
    }

    if let Some((ref msg, _)) = ui.toast {
        let tx = shell_x + 210;
        let ty = shell_y + shell_h - 68;
        canvas.fill_rect(tx, ty, 560, 28, Rgba(24, 24, 32, 250));
        canvas.stroke_rect(tx, ty, 560, 28, ACCENT_RED);
        canvas.draw_text_trunc(tx + 12, ty + 10, 1, TEXT_WHITE, &msg.to_uppercase(), 86);
    }
}

fn render_overview(canvas: &mut Canvas, x: i32, y: i32, w: i32, state: &BodySorState, catalog: &Catalog) {
    let prof = state.active_profile();
    let card_w = (w - 30) / 4;
    let stats = [
        ("OWNED ITEMS", format!("{}", state.owned_items.len()), ACCENT_RED_BRIGHT),
        ("EQUIPPED", format!("{}", prof.all_worn_items().len()), TEXT_WHITE),
        ("CATALOG SIZE", format!("{}", catalog.items.len()), TEXT_MUTED),
        ("SAVED LOOKS", format!("{}", prof.saved_appearances.len()), ACCENT_GREEN),
    ];
    for (i, (label, val, col)) in stats.iter().enumerate() {
        let bx = x + (i as i32) * (card_w + 10);
        canvas.fill_rect(bx, y, card_w, 72, BG_CARD);
        canvas.stroke_rect(bx, y, card_w, 72, BORDER_SUBTLE);
        canvas.fill_rect(bx, y, card_w, 2, ACCENT_RED);
        canvas.draw_text(bx + 12, y + 14, 1, TEXT_DIM, label);
        canvas.draw_text(bx + 12, y + 36, 2, *col, val);
    }

    let py = y + 90;
    canvas.fill_rect(x, py, w, 170, BG_CARD);
    canvas.stroke_rect(x, py, w, 170, BORDER_SUBTLE);
    canvas.draw_text(x + 14, py + 14, 1, ACCENT_RED_BRIGHT, "ACTIVE CHARACTER PROFILE");
    canvas.draw_text(
        x + 14,
        py + 36,
        1,
        TEXT_WHITE,
        &format!(
            "PROFILE: {}   |   HEIGHT: {:.0}%   |   BODY SLIDERS: {}   |   FACE SLIDERS: {}",
            state.active_character.display_name().to_uppercase(),
            prof.height_pct,
            prof.body_sliders.len(),
            prof.face_sliders.len()
        ),
    );
    canvas.draw_text(
        x + 14,
        py + 58,
        1,
        TEXT_MUTED,
        &format!(
            "CUSTOM OUTFITS: {}   |   PRE-MADE OWNED: {}   |   VISESOR MIGRATION: {}",
            prof.custom_outfits.len(),
            state.owned_outfits.len(),
            if state.migrated_from_visesor { "IMPORTED" } else { "READY" }
        ),
    );
    canvas.draw_text(
        x + 14,
        py + 88,
        1,
        TEXT_DIM,
        "OWNERSHIP & EQUIPPING ARE SEPARATE: BUY ITEMS IN STORE -> EQUIP ANYTIME IN WARDROBE.",
    );
    canvas.draw_text(
        x + 14,
        py + 108,
        1,
        TEXT_DIM,
        "PREVIEW WHILE BROWSING SHOWS LIVE TRY-ON ON HOVER/SCROLL; CLICK AGAIN TO WEAR OR BUY.",
    );
    canvas.draw_text(
        x + 14,
        py + 134,
        1,
        ACCENT_GREEN,
        "COEXISTENCE: RUNNING ALONGSIDE VISESOR (F3 BODYSOR / F4 VISESOR) - SAFE HOOK CHAINING",
    );

    let qy = py + 188;
    canvas.fill_rect(x, qy, w, 210, BG_CARD);
    canvas.stroke_rect(x, qy, w, 210, BORDER_SUBTLE);
    canvas.draw_text(x + 14, qy + 14, 1, ACCENT_RED_BRIGHT, "CURRENTLY EQUIPPED PIECES");
    let worn = prof.all_worn_items();
    if worn.is_empty() {
        canvas.draw_text(x + 14, qy + 44, 1, TEXT_MUTED, "NO OVERRIDE PIECES EQUIPPED YET - BROWSE WARDROBE OR STORE.");
    } else {
        for (idx, &id) in worn.iter().take(7).enumerate() {
            let ry = qy + 38 + (idx as i32) * 23;
            let name = catalog.get(id).map(|i| i.display_name()).unwrap_or_else(|| format!("0x{id:08X}"));
            let cat = catalog
                .get(id)
                .and_then(|i| catalog.category_of(i.cat))
                .map(|c| c.key.as_str())
                .unwrap_or("ITEM");
            canvas.draw_text_trunc(x + 14, ry, 1, TEXT_WHITE, &format!("[{}] {}", cat.to_uppercase(), name.to_uppercase()), 82);
        }
    }
}

fn render_item_browser(
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    ui: &UiApp,
    state: &BodySorState,
    catalog: &Catalog,
) {
    canvas.fill_rect(x, y, w, 34, BG_CARD);
    canvas.stroke_rect(x, y, w, 34, BORDER_SUBTLE);
    let filter_str = if ui.tab == MainTab::Store {
        format!("FILTER: {}   |   SORT: {}   |   SEARCH: {}", ui.store_filter.label().to_uppercase(), ui.sort_mode.label().to_uppercase(), if ui.search_query.is_empty() { "(ALL)" } else { &ui.search_query })
    } else {
        format!("SORT: {}   |   SEARCH: {}   |   PREVIEW: {}", ui.sort_mode.label().to_uppercase(), if ui.search_query.is_empty() { "(ALL)" } else { &ui.search_query }, if state.settings.preview_while_browsing { "ON" } else { "OFF" })
    };
    canvas.draw_text_trunc(x + 12, y + 13, 1, TEXT_MUTED, &filter_str, 84);

    let mut list_y = y + 44;
    if ui.tab == MainTab::Makeup {
        canvas.fill_rect(x, list_y, w, 30, Rgba(36, 22, 16, 240));
        canvas.stroke_rect(x, list_y, w, 30, ACCENT_AMBER);
        canvas.draw_text(
            x + 10,
            list_y + 11,
            1,
            ACCENT_AMBER,
            "NOTE: GTA VI MAKEUP ITEMS ARE LUCIA-ONLY FIXED CATALOG PRESETS (NO INTENSITY SLIDER).",
        );
        list_y += 38;
    }

    let items = ui.visible_items(state, catalog);
    canvas.draw_text(x, list_y, 1, TEXT_DIM, &format!("SHOWING {} ITEMS", items.len()));
    list_y += 16;

    let max_rows = 10;
    for row in 0..max_rows {
        let idx = ui.scroll_offset + row;
        let Some(&id) = items.get(idx) else { break };
        let Some(it) = catalog.get(id) else { continue };
        let ry = list_y + (row as i32) * 39;
        let sel = idx == ui.selected_index;
        let owned = state.owned_items.contains(&id);
        let equipped = state.active_profile().is_equipped(id);
        let previewing = ui.preview.is_previewing_item(id);

        canvas.fill_rect(x, ry, w, 35, if sel { BG_CARD_SEL } else { BG_CARD });
        canvas.stroke_rect(x, ry, w, 35, if sel { BORDER_RED } else { BORDER_SUBTLE });
        if sel {
            canvas.fill_rect(x, ry, 3, 35, ACCENT_RED);
        }

        let cat_lbl = catalog
            .category_of(it.cat)
            .map(|c| c.key.as_str())
            .unwrap_or("ITEM");
        canvas.draw_text_trunc(x + 12, ry + 7, 1, TEXT_WHITE, &it.display_name().to_uppercase(), 48);
        canvas.draw_text_trunc(x + 12, ry + 20, 1, TEXT_DIM, &cat_lbl.to_uppercase(), 34);

        let (badge_txt, badge_col) = if equipped {
            ("EQUIPPED".to_string(), ACCENT_GREEN)
        } else if previewing {
            ("PREVIEWING".to_string(), ACCENT_RED_BRIGHT)
        } else if owned {
            ("OWNED".to_string(), TEXT_MUTED)
        } else if state.settings.free_mode {
            ("FREE".to_string(), ACCENT_GREEN)
        } else {
            (format!("${}", it.base_price), ACCENT_RED_BRIGHT)
        };
        canvas.fill_rect(x + w - 98, ry + 7, 88, 20, BG_CARD_ALT);
        canvas.stroke_rect(x + w - 98, ry + 7, 88, 20, badge_col);
        canvas.draw_text(x + w - 90, ry + 13, 1, badge_col, &badge_txt);
    }
}

fn render_outfits(
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    ui: &UiApp,
    state: &BodySorState,
    catalog: &Catalog,
) {
    canvas.fill_rect(x, y, 160, 28, if !ui.outfits_subtab_custom { ACCENT_RED } else { BG_CARD });
    canvas.draw_text(x + 14, y + 10, 1, TEXT_WHITE, "PRE-MADE OUTFITS");
    canvas.fill_rect(x + 170, y, 160, 28, if ui.outfits_subtab_custom { ACCENT_RED } else { BG_CARD });
    canvas.draw_text(x + 184, y + 10, 1, TEXT_WHITE, "CUSTOM OUTFITS");

    let mut ry = y + 40;
    if !ui.outfits_subtab_custom {
        let g = state.active_character.gender();
        let list: Vec<_> = catalog
            .premade_outfits
            .iter()
            .filter(|o| o.enabled && o.gender.matches(g))
            .collect();
        for (i, o) in list.iter().take(8).enumerate() {
            let sel = i == ui.selected_index;
            let owned = state.owned_outfits.contains(&o.id);
            canvas.fill_rect(x, ry, w, 52, if sel { BG_CARD_SEL } else { BG_CARD });
            canvas.stroke_rect(x, ry, w, 52, if sel { BORDER_RED } else { BORDER_SUBTLE });
            canvas.draw_text(x + 12, ry + 10, 1, TEXT_WHITE, &format!("{} ({} PIECES)", o.name.to_uppercase(), o.items.len()));
            canvas.draw_text_trunc(x + 12, ry + 28, 1, TEXT_MUTED, &o.description.to_uppercase(), 64);
            let badge = if owned { "OWNED - APPLY".to_string() } else { format!("BUY ${}", o.price) };
            let col = if owned { ACCENT_GREEN } else { ACCENT_RED_BRIGHT };
            canvas.fill_rect(x + w - 118, ry + 14, 106, 24, BG_CARD_ALT);
            canvas.stroke_rect(x + w - 118, ry + 14, 106, 24, col);
            canvas.draw_text(x + w - 110, ry + 22, 1, col, &badge);
            ry += 58;
        }
    } else {
        canvas.fill_rect(x, ry, w, 38, if ui.selected_index == 0 { BG_CARD_SEL } else { BG_CARD });
        canvas.stroke_rect(x, ry, w, 38, ACCENT_RED);
        canvas.draw_text(x + 14, ry + 15, 1, ACCENT_RED_BRIGHT, "+ SAVE CURRENTLY EQUIPPED ITEMS AS NEW CUSTOM OUTFIT");
        ry += 46;
        for (i, o) in state.active_profile().custom_outfits.iter().take(8).enumerate() {
            let sel = i + 1 == ui.selected_index;
            canvas.fill_rect(x, ry, w, 40, if sel { BG_CARD_SEL } else { BG_CARD });
            canvas.stroke_rect(x, ry, w, 40, if sel { BORDER_RED } else { BORDER_SUBTLE });
            canvas.draw_text(x + 14, ry + 16, 1, TEXT_WHITE, &format!("{} ({} PIECES)", o.name.to_uppercase(), o.items.len()));
            ry += 46;
        }
    }
}

fn render_slider_row(canvas: &mut Canvas, x: i32, y: i32, w: i32, label: &str, val_text: &str, norm: f32, sel: bool) {
    canvas.fill_rect(x, y, w, 34, if sel { BG_CARD_SEL } else { BG_CARD });
    canvas.stroke_rect(x, y, w, 34, if sel { BORDER_RED } else { BORDER_SUBTLE });
    canvas.draw_text(x + 12, y + 13, 1, if sel { TEXT_WHITE } else { TEXT_MUTED }, &label.to_uppercase());
    let bar_x = x + 220;
    let bar_w = w - 310;
    canvas.fill_rect(bar_x, y + 14, bar_w, 6, Rgba(38, 38, 48, 255));
    let fill_w = ((bar_w as f32) * norm.clamp(0.0, 1.0)) as i32;
    canvas.fill_rect(bar_x, y + 14, fill_w, 6, if sel { ACCENT_RED_BRIGHT } else { ACCENT_RED });
    canvas.draw_text(x + w - 76, y + 13, 1, TEXT_WHITE, val_text);
}

fn render_body(canvas: &mut Canvas, x: i32, y: i32, w: i32, ui: &UiApp, state: &BodySorState) {
    let prof = state.active_profile();
    let mut ry = y;
    let h_norm = (prof.height_pct - 100.0) / 25.0;
    render_slider_row(canvas, x, ry, w, "CHARACTER HEIGHT", &format!("{:.0}%", prof.height_pct), h_norm, ui.selected_index == 0);
    ry += 42;

    canvas.draw_text(x, ry, 1, ACCENT_RED_BRIGHT, &format!("BODY GROUP: {} (36 TOTAL SLIDERS + 6 FIT)", ui.body_group.label().to_uppercase()));
    ry += 16;

    let ctls: Vec<_> = BODY_CONTROLS.iter().filter(|c| c.group == ui.body_group).collect();
    for (i, c) in ctls.iter().take(8).enumerate() {
        let val = prof.body_sliders.get(c.key).copied().unwrap_or(0.0);
        let norm = (val + 100.0) / 250.0;
        render_slider_row(canvas, x, ry, w, c.label, &format!("{:+.0}%", val), norm, ui.selected_index == i + 1);
        ry += 38;
    }

    canvas.draw_text(x, ry + 4, 1, TEXT_DIM, "CLOTHES FIT (CM): CHEST / BELLY / HIPS / LEGS / SHOULDERS / BUST");
    ry += 18;
    for (i, f) in FIT_CONTROLS.iter().take(2).enumerate() {
        let val = prof.fit_sliders.get(f.key).copied().unwrap_or(0.0);
        let norm = (val + 6.0) / 18.0;
        render_slider_row(canvas, x, ry, w, f.label, &format!("{:+.1}CM", val), norm, ui.selected_index == 1 + ctls.len() + i);
        ry += 38;
    }
}

fn render_face(
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    ui: &UiApp,
    state: &BodySorState,
    catalog: &Catalog,
) {
    canvas.fill_rect(x, y, 185, 28, if !ui.face_subtab_items { ACCENT_RED } else { BG_CARD });
    canvas.draw_text(x + 12, y + 10, 1, TEXT_WHITE, "FACE SLIDERS (30)");
    canvas.fill_rect(x + 195, y, 220, 28, if ui.face_subtab_items { ACCENT_RED } else { BG_CARD });
    canvas.draw_text(x + 207, y + 10, 1, TEXT_WHITE, "TATTOOS / PIERCINGS / GRILLZ");

    if ui.face_subtab_items {
        render_item_browser(canvas, x, y + 36, w, ui, state, catalog);
        return;
    }

    let prof = state.active_profile();
    let mut ry = y + 40;
    canvas.draw_text(x, ry, 1, ACCENT_RED_BRIGHT, &format!("SECTION: {}  (LEFT/RIGHT TO ADJUST)", ui.face_section.label().to_uppercase()));
    ry += 18;
    let ctls: Vec<_> = FACE_CONTROLS.iter().filter(|c| c.section == ui.face_section).collect();
    for (i, c) in ctls.iter().enumerate() {
        let val = prof.face_sliders.get(c.key).copied().unwrap_or(0.0);
        let norm = (val + 100.0) / 200.0;
        render_slider_row(canvas, x, ry, w, c.label, &format!("{:+.0}%", val), norm, ui.selected_index == i);
        ry += 38;
    }
}

fn render_saved(canvas: &mut Canvas, x: i32, y: i32, w: i32, ui: &UiApp, state: &BodySorState) {
    let mut ry = y;
    canvas.fill_rect(x, ry, w, 40, if ui.selected_index == 0 { BG_CARD_SEL } else { BG_CARD });
    canvas.stroke_rect(x, ry, w, 40, ACCENT_RED);
    canvas.draw_text(x + 14, ry + 16, 1, ACCENT_RED_BRIGHT, "+ SAVE FULL CHARACTER APPEARANCE (OUTFIT + BODY + FACE + HAIR)");
    ry += 48;

    let snaps = &state.active_profile().saved_appearances;
    if snaps.is_empty() {
        canvas.draw_text(x + 10, ry + 12, 1, TEXT_MUTED, "NO SAVED CHARACTER APPEARANCES YET.");
    } else {
        for (i, s) in snaps.iter().take(9).enumerate() {
            let sel = ui.selected_index == i + 1;
            canvas.fill_rect(x, ry, w, 44, if sel { BG_CARD_SEL } else { BG_CARD });
            canvas.stroke_rect(x, ry, w, 44, if sel { BORDER_RED } else { BORDER_SUBTLE });
            canvas.draw_text(x + 14, ry + 10, 1, TEXT_WHITE, &s.name.to_uppercase());
            canvas.draw_text(
                x + 14,
                ry + 26,
                1,
                TEXT_DIM,
                &format!("{} ITEMS  |  HEIGHT {:.0}%  |  {} BODY  |  {} FACE", s.equipped.len() + s.layered_items.len(), s.height_pct, s.body_sliders.len(), s.face_sliders.len()),
            );
            ry += 50;
        }
    }
}

fn render_settings(canvas: &mut Canvas, x: i32, y: i32, w: i32, ui: &UiApp, state: &BodySorState) {
    let bal_str = format!("BALANCE: ${}", state.wallet_balance);
    let rows = [
        ("PREVIEW WHILE BROWSING", if state.settings.preview_while_browsing { "ON (130MS DEBOUNCE)" } else { "OFF" }),
        ("AUTO-APPLY SAVED APPEARANCE", if state.settings.auto_apply_on_enter { "ON" } else { "OFF" }),
        ("FREE MODE (SKIP WALLET COST)", if state.settings.free_mode { "ON" } else { "OFF" }),
        ("PREVIEW CAMERA STUDIO", if state.settings.preview_camera { "ON" } else { "OFF" }),
        ("ADD +$10,000 TO BODYSOR WALLET", bal_str.as_str()),
        ("SWITCH ACTIVE PROFILE", state.active_character.display_name()),
        ("OPEN KEYBIND / DEBUG REPORT", "F3 (REBINDABLE)  |  CTRL+SHIFT+F9"),
    ];
    let mut ry = y;
    for (i, (label, val)) in rows.iter().enumerate() {
        let sel = ui.selected_index == i;
        canvas.fill_rect(x, ry, w, 42, if sel { BG_CARD_SEL } else { BG_CARD });
        canvas.stroke_rect(x, ry, w, 42, if sel { BORDER_RED } else { BORDER_SUBTLE });
        canvas.draw_text(x + 14, ry + 17, 1, TEXT_WHITE, label);
        canvas.draw_text(x + w - 210, ry + 17, 1, ACCENT_RED_BRIGHT, &val.to_uppercase());
        ry += 48;
    }
}

fn render_admin(canvas: &mut Canvas, x: i32, y: i32, w: i32, ui: &UiApp, state: &BodySorState) {
    let mut ry = y;
    let status_col = if state.admin.unlocked { ACCENT_RED_BRIGHT } else { ACCENT_AMBER };
    canvas.fill_rect(x, ry, w, 46, if ui.selected_index == 0 { BG_CARD_SEL } else { BG_CARD });
    canvas.stroke_rect(x, ry, w, 46, status_col);
    canvas.draw_text(
        x + 14,
        ry + 11,
        1,
        status_col,
        if state.admin.unlocked { "ADMIN PANEL UNLOCKED (ENTER TO LOCK)" } else { "ADMIN PANEL LOCKED (ENTER TO UNLOCK FOR SESSION)" },
    );
    canvas.draw_text(x + 14, ry + 27, 1, TEXT_DIM, "SINGLE-PLAYER MANAGEMENT: ITEMS, OUTFITS, SLIDER LIMITS, GRANTS & AUDIT LOG.");
    ry += 56;

    let ov_s = format!("{}", state.admin.item_overrides.len());
    let co_s = format!("{}", state.admin.custom_outfits.len());
    let lim_s = format!(
        "BODY {:.0}..{:.0}% / HEIGHT <= {:.0}%",
        state.admin.slider_limits.body_min_pct,
        state.admin.slider_limits.body_max_pct,
        state.admin.slider_limits.height_max_pct
    );
    let actions = [
        ("RESET ACTIVE CHARACTER CUSTOMIZATION", "LOGGED"),
        ("ITEM OVERRIDES ACTIVE", ov_s.as_str()),
        ("CUSTOM ADMIN OUTFITS", co_s.as_str()),
        ("SLIDER LIMITS", lim_s.as_str()),
    ];
    for (i, (label, val)) in actions.iter().enumerate() {
        let sel = ui.selected_index == i + 1;
        canvas.fill_rect(x, ry, w, 36, if sel { BG_CARD_SEL } else { BG_CARD });
        canvas.stroke_rect(x, ry, w, 36, if sel { BORDER_RED } else { BORDER_SUBTLE });
        canvas.draw_text(x + 14, ry + 14, 1, if state.admin.unlocked { TEXT_WHITE } else { TEXT_DIM }, label);
        canvas.draw_text(x + w - 220, ry + 14, 1, TEXT_MUTED, val);
        ry += 42;
    }

    ry += 10;
    canvas.draw_text(x, ry, 1, ACCENT_RED_BRIGHT, &format!("RECENT ADMIN AUDIT LOG ({} ENTRIES)", state.admin.action_log.len()));
    ry += 16;
    for entry in state.admin.action_log.iter().rev().take(6) {
        canvas.draw_text_trunc(
            x + 8,
            ry,
            1,
            TEXT_MUTED,
            &format!("#{} {} [{}] {}", entry.seq, entry.action, entry.target, entry.detail).to_uppercase(),
            84,
        );
        ry += 18;
    }
}
