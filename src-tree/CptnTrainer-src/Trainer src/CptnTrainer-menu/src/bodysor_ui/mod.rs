//! bodySOR Appearance Studio - Modular Antialiased UI & Input Engine.

pub mod actions;
pub mod pages_catalog;
pub mod pages_sliders;
pub mod pages_system;
pub mod theme;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bodysor_core::catalog::Catalog;
use bodysor_core::economy::outfit_effective_price;
use bodysor_core::preview::PreviewController;
use bodysor_core::state::{BodySorState, CharacterId};
use bodysor_core::storage::{load_state, try_auto_migrate_visesor};
use bodysor_core::ui::{CameraPreset, MainTab, SortMode, StoreFilter};

use crate::paint::{Canvas, Layers};

#[cfg(windows)]
use crate::game::bodysor_bridge::{self, BridgeCmd};

pub use theme::{AdminSubTab, DragTarget, FaceSubTab, HitAction, HitBox, ModalKind, OutfitsSubTab, SliderSubTab, StudioFonts};
use theme::*;

#[derive(Clone, Debug)]
pub enum PendingCommit {
    Item { cmd_id: u64, item_id: u32, buy: bool },
    Outfit { cmd_id: u64, outfit_id: String, items: Vec<u32>, buy: bool },
}

pub struct BodySorStudio {
    pub catalog: Catalog,
    pub state: BodySorState,
    pub state_path: PathBuf,
    pub open: bool,
    pub tab: MainTab,
    pub category_idx: usize,
    pub item_cursor: usize,
    pub item_scroll: usize,
    pub search_query: String,
    pub search_focused: bool,
    pub filter: StoreFilter,
    pub sort: SortMode,
    // Sliders
    pub slider_subtab: SliderSubTab,
    pub body_group: usize,
    pub body_sliders_pct: [f32; 36],
    pub height_pct: f32,
    pub fit_sliders_cm: [f32; 8],
    pub face_subtab: FaceSubTab,
    pub face_section: usize,
    pub face_sliders_pct: [f32; 30],
    pub sliders_dirty: bool,
    pub dragging_slider: Option<(DragTarget, i32, i32)>,
    // Outfits & Admin
    pub outfits_subtab: OutfitsSubTab,
    pub outfit_cursor: usize,
    pub outfit_stripped: bool,
    pub admin_subtab: AdminSubTab,
    // Camera
    pub cam_preset: CameraPreset,
    pub cam_yaw: f32,
    pub cam_zoom: f32,
    // Preview & Modals
    pub preview: PreviewController,
    pub modal: ModalKind,
    pub text_buf: String,
    pub rebinding_open_key: bool,
    pub toast: Option<(String, bool, Instant)>,
    pub pending_commits: Vec<PendingCommit>,
    pub hits: Vec<HitBox>,
    pub version: u64,
    pub last_scale: f32,
    // Live game state
    pub game_connected: bool,
    pub metaped_ready: bool,
    pub bodyshape_ready: bool,
    pub pose_morphs_ready: bool,
    pub live_worn_count: usize,
    pub last_game_character: Option<CharacterId>,
    pub auto_loaded_once: bool,
    // Input tracking
    pub last_mouse: (i32, i32),
    pub mouse_was_down: bool,
    pub open_key_was_down: bool,
    pub report_key_was_down: bool,
    pub last_nav_repeat: Instant,
    pub last_sync: Instant,
    pub elapsed_ms: u64,
    pub last_tick: Instant,
    pub keys_prev: [bool; 256],
    pub pad_prev: u16,
}

fn default_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("bodySOR")
    } else {
        std::env::temp_dir().join("bodySOR")
    }
}

impl BodySorStudio {
    pub fn new() -> Self {
        let mut catalog = Catalog::load();
        let data_dir = default_data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let state_path = data_dir.join("state.toml");
        let mut state = load_state(&state_path, &mut catalog);
        if !state.migrated_from_visesor {
            let _ = try_auto_migrate_visesor(&mut state);
        }
        let now = Instant::now();
        let mut s = Self {
            catalog,
            state,
            state_path,
            open: false,
            tab: MainTab::Overview,
            category_idx: 0,
            item_cursor: 0,
            item_scroll: 0,
            search_query: String::new(),
            search_focused: false,
            filter: StoreFilter::All,
            sort: SortMode::Alphabetical,
            slider_subtab: SliderSubTab::Body,
            body_group: 0,
            body_sliders_pct: [0.0; 36],
            height_pct: 100.0,
            fit_sliders_cm: [0.0; 8],
            face_subtab: FaceSubTab::Morphs,
            face_section: 0,
            face_sliders_pct: [0.0; 30],
            sliders_dirty: false,
            dragging_slider: None,
            outfits_subtab: OutfitsSubTab::PreMade,
            outfit_cursor: 0,
            outfit_stripped: false,
            admin_subtab: AdminSubTab::Items,
            cam_preset: CameraPreset::FullBody,
            cam_yaw: 0.0,
            cam_zoom: 1.0,
            preview: PreviewController::default(),
            modal: ModalKind::None,
            text_buf: String::new(),
            rebinding_open_key: false,
            toast: None,
            pending_commits: Vec::new(),
            hits: Vec::new(),
            version: 1,
            last_scale: 1.0,
            game_connected: false,
            metaped_ready: false,
            bodyshape_ready: false,
            pose_morphs_ready: false,
            live_worn_count: 0,
            last_game_character: None,
            auto_loaded_once: false,
            last_mouse: (0, 0),
            mouse_was_down: false,
            open_key_was_down: false,
            report_key_was_down: false,
            last_nav_repeat: now,
            last_sync: now,
            elapsed_ms: 0,
            last_tick: now,
            keys_prev: [false; 256],
            pad_prev: 0,
        };
        s.load_sliders_from_profile();
        s
    }

    pub fn tick_runtime(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_millis() as u64;
        self.last_tick = now;
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt);

        let act = self.preview.tick(self.state.settings.preview_while_browsing, self.elapsed_ms);
        self.apply_preview_action(act);

        if let Some((_, _, at)) = self.toast {
            if now.duration_since(at) > Duration::from_secs(4) {
                self.toast = None;
                self.version = self.version.wrapping_add(1);
            }
        }

        if crate::debug_report::take_save_request() {
            self.save_debug_report();
        }

        #[cfg(windows)]
        {
            self.drain_bridge_results();
            if now.duration_since(self.last_sync) >= Duration::from_millis(250) {
                self.last_sync = now;
                let snap = bodysor_bridge::snapshot();
                let just_connected = !self.auto_loaded_once && snap.game_connected && snap.metaped_ready;
                let char_switched = self.last_game_character.as_ref().is_some_and(|c| *c != snap.active_character);
                self.game_connected = snap.game_connected;
                self.metaped_ready = snap.metaped_ready;
                self.bodyshape_ready = snap.bodyshape_ready;
                self.pose_morphs_ready = snap.pose_morphs_ready;
                self.live_worn_count = snap.worn_hashes.len();
                self.outfit_stripped = snap.outfit_stripped;
                if snap.game_connected {
                    if just_connected || char_switched {
                        self.auto_loaded_once = true;
                        self.last_game_character = Some(snap.active_character.clone());
                        self.state.active_character = snap.active_character;
                        self.auto_load_active_character();
                        self.version = self.version.wrapping_add(1);
                    }
                }
                bodysor_bridge::enqueue(BridgeCmd::SyncFromGame);
            }
        }
    }

    #[cfg(windows)]
    pub fn poll_input(&mut self, pads: &mut crate::poll::Pads) {
        use crate::knobs;
        // Global open/close key (default F3)
        let open_vk = self.state.settings.open_key.clamp(1, 254) as u8;
        let open_down = crate::poll::down(open_vk);
        if open_down && !self.open_key_was_down && !self.rebinding_open_key {
            if self.open {
                self.execute_hit(HitAction::CloseMenu);
            } else {
                self.open = true;
                knobs::set_bodysor_open(true);
                self.push_camera();
                self.version = self.version.wrapping_add(1);
            }
        }
        self.open_key_was_down = open_down;

        // Global Ctrl+Shift+F9 debug report
        let ctrl = crate::poll::down(0x11);
        let shift = crate::poll::down(0x10);
        let f9 = crate::poll::down(0x78);
        let rep_down = ctrl && shift && f9;
        if rep_down && !self.report_key_was_down {
            self.save_debug_report();
        }
        self.report_key_was_down = rep_down;

        if !self.open {
            return;
        }

        // Key rebinding mode
        if self.rebinding_open_key {
            for vk in 0x08u8..=0xFEu8 {
                let d = crate::poll::down(vk);
                if d && !self.keys_prev[vk as usize] {
                    if vk != 0x1B {
                        self.state.settings.open_key = u32::from(vk);
                        self.persist();
                        self.toast(format!("Menu key bound to {}", vk_label(u32::from(vk))), false);
                    }
                    self.rebinding_open_key = false;
                    self.version = self.version.wrapping_add(1);
                    break;
                }
            }
            for vk in 0..256usize { self.keys_prev[vk] = crate::poll::down(vk as u8); }
            return;
        }

        // Mouse position, click, drag, and wheel
        if let Some((mx, my)) = crate::poll::cursor_pos() {
            if (mx, my) != self.last_mouse {
                self.last_mouse = (mx, my);
                if self.dragging_slider.is_some() {
                    self.update_slider_drag(mx);
                } else {
                    self.version = self.version.wrapping_add(1);
                }
            }
        }
        let lmb = crate::poll::down(0x01);
        if lmb && !self.mouse_was_down {
            let (mx, my) = self.last_mouse;
            if let Some(hit) = self.hits.iter().rev().find(|h| h.contains(mx, my)).cloned() {
                self.execute_hit(hit.action);
            }
        } else if !lmb && self.mouse_was_down {
            self.dragging_slider = None;
        }
        self.mouse_was_down = lmb;

        let wheel = knobs::take_wheel();
        if wheel != 0 {
            if wheel > 0 {
                self.item_scroll = self.item_scroll.saturating_sub(2);
            } else {
                self.item_scroll = self.item_scroll.saturating_add(2);
            }
            self.version = self.version.wrapping_add(1);
        }

        // Text entry for Search or text-input Modals
        let typing_modal = matches!(
            self.modal,
            ModalKind::NewOutfitName | ModalKind::RenameOutfit(_) | ModalKind::SaveCharName | ModalKind::AdminPinEntry | ModalKind::AdminSetPin | ModalKind::AdminEditPrice(_)
        );
        if typing_modal || self.search_focused {
            let shift_held = crate::poll::down(0x10);
            for vk in 0x08u8..=0xDFu8 {
                let d = crate::poll::down(vk);
                let edge = d && !self.keys_prev[vk as usize];
                if !edge { continue; }
                let target = if typing_modal { &mut self.text_buf } else { &mut self.search_query };
                match vk {
                    0x08 => { target.pop(); self.version = self.version.wrapping_add(1); }
                    0x0D => {
                        if typing_modal { self.execute_hit(HitAction::ConfirmModal); }
                        else { self.search_focused = false; self.version = self.version.wrapping_add(1); }
                    }
                    0x1B => {
                        if typing_modal { self.execute_hit(HitAction::CloseModal); }
                        else { self.search_focused = false; self.version = self.version.wrapping_add(1); }
                    }
                    0x20 => { if target.len() < 48 { target.push(' '); self.version = self.version.wrapping_add(1); } }
                    0x30..=0x39 => { if target.len() < 48 { target.push((vk) as char); self.version = self.version.wrapping_add(1); } }
                    0x41..=0x5A => {
                        if target.len() < 48 {
                            let ch = if shift_held { vk as char } else { (vk + 32) as char };
                            target.push(ch);
                            self.version = self.version.wrapping_add(1);
                        }
                    }
                    0xBD => { if target.len() < 48 { target.push(if shift_held { '_' } else { '-' }); self.version = self.version.wrapping_add(1); } }
                    _ => {}
                }
            }
            for vk in 0..256usize { self.keys_prev[vk] = crate::poll::down(vk as u8); }
            return;
        }

        // Keyboard & Controller navigation
        let pad_bits = pads.buttons();
        let pad_edge = pad_bits & !self.pad_prev;
        self.pad_prev = pad_bits;

        let key_edge = |vk: u8, prev: &[bool; 256]| crate::poll::down(vk) && !prev[vk as usize];
        if key_edge(0x1B, &self.keys_prev) || (pad_edge & 0x2000) != 0 {
            if self.modal != ModalKind::None {
                self.execute_hit(HitAction::CloseModal);
            } else {
                self.execute_hit(HitAction::CloseMenu);
            }
        } else if key_edge(0x0D, &self.keys_prev) || (pad_edge & 0x1000) != 0 {
            if self.modal != ModalKind::None {
                self.execute_hit(HitAction::ConfirmModal);
            } else {
                let items = self.filtered_items();
                if let Some(&id) = items.get(self.item_cursor) {
                    self.execute_hit(HitAction::PrimaryItemAction(id));
                }
            }
        } else if key_edge(0x26, &self.keys_prev) || (pad_edge & 0x0001) != 0 {
            if self.item_cursor > 0 {
                self.item_cursor -= 1;
                let items = self.filtered_items();
                if let Some(&id) = items.get(self.item_cursor) { self.trigger_focus_preview(id); }
                self.version = self.version.wrapping_add(1);
            }
        } else if key_edge(0x28, &self.keys_prev) || (pad_edge & 0x0002) != 0 {
            let items = self.filtered_items();
            if self.item_cursor + 1 < items.len() {
                self.item_cursor += 1;
                if let Some(&id) = items.get(self.item_cursor) { self.trigger_focus_preview(id); }
                self.version = self.version.wrapping_add(1);
            }
        } else if (pad_edge & 0x0100) != 0 {
            // LB: previous tab
            let pos = MainTab::ALL.iter().position(|&t| t == self.tab).unwrap_or(0);
            let prev_t = MainTab::ALL[(pos + MainTab::ALL.len() - 1) % MainTab::ALL.len()];
            self.execute_hit(HitAction::SelectTab(prev_t));
        } else if (pad_edge & 0x0200) != 0 {
            // RB: next tab
            let pos = MainTab::ALL.iter().position(|&t| t == self.tab).unwrap_or(0);
            let next_t = MainTab::ALL[(pos + 1) % MainTab::ALL.len()];
            self.execute_hit(HitAction::SelectTab(next_t));
        }

        for vk in 0..256usize { self.keys_prev[vk] = crate::poll::down(vk as u8); }
    }

    pub fn paint(&mut self, width: u32, height: u32, fonts: &StudioFonts) -> Layers {
        self.hits.clear();
        self.last_scale = fonts.scale;
        let s = fonts.scale;
        let mut cv = Canvas::new(width, height);
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;

        // Left-anchored studio panel (~43% of viewport width) so the character stands unobstructed on the right.
        let margin = sc(22.0, s);
        let panel_w = ((width as f32 * 0.43).round() as i32).clamp(sc(660.0, s), (width as i32 - margin * 2).max(sc(660.0, s)));
        let panel_h = (height as i32 - margin * 2).max(sc(520.0, s));
        let px = margin;
        let py = margin;

        fill_rect(&mut cv, px, py, panel_w, panel_h, BG_PANEL);
        stroke_rect(&mut cv, px, py, panel_w, panel_h, BORDER);
        fill_rect(&mut cv, px, py, panel_w, sc(3.0, s).max(2), RED);

        // Header bar
        let hdr_h = sc(56.0, s);
        let hdr_y = py + sc(3.0, s);
        fill_rect(&mut cv, px + 1, hdr_y, panel_w - 2, hdr_h, BG_RAIL);
        fill_rect(&mut cv, px + 1, hdr_y + hdr_h, panel_w - 2, 1, BORDER);

        let pad = sc(14.0, s);
        let title_y = baseline_center(hdr_y, hdr_h, &fonts.title);
        cv.text(&fonts.title, px + pad, title_y, "body", TEXT_PRI);
        let bw = fonts.title.measure("body") as i32;
        cv.text(&fonts.title, px + pad + bw, title_y, "SOR", RED_BRIGHT);

        let sub_x = px + pad + bw + fonts.title.measure("SOR") as i32 + sc(12.0, s);
        let who = self.state.active_character.display_name();
        let bal = self.state.wallet_balance;
        let bal_txt = if self.state.settings.free_mode {
            format!("{who}  |  Free Mode")
        } else {
            format!("{who}  |  ${bal}")
        };
        cv.text(&fonts.small, sub_x, baseline_center(hdr_y, hdr_h, &fonts.small), &bal_txt, TEXT_SEC);

        // Header right: Preview while browsing toggle + Close button
        let close_w = sc(30.0, s);
        let close_h = sc(28.0, s);
        let close_x = px + panel_w - pad - close_w;
        let close_y = hdr_y + (hdr_h - close_h) / 2;
        draw_button(&mut cv, &mut self.hits, &fonts.small, close_x, close_y, close_w, close_h, "X", false, mx >= close_x && mx < close_x + close_w && my >= close_y && my < close_y + close_h, HitAction::CloseMenu);

        let pwb_on = self.state.settings.preview_while_browsing;
        let pwb_lbl = if pwb_on { "Preview: ON" } else { "Preview: OFF" };
        let pwb_w = sc(112.0, s);
        let pwb_x = close_x - pwb_w - sc(8.0, s);
        draw_button(&mut cv, &mut self.hits, &fonts.small, pwb_x, close_y, pwb_w, close_h, pwb_lbl, pwb_on, mx >= pwb_x && mx < pwb_x + pwb_w && my >= close_y && my < close_y + close_h, HitAction::TogglePreviewWhileBrowsing);

        // Body area split: Left Navigation Rail (12 tabs) + Main Content
        let foot_h = sc(46.0, s);
        let body_y = hdr_y + hdr_h + 1;
        let body_h = (py + panel_h - foot_h - body_y).max(sc(200.0, s));
        let rail_w = sc(162.0, s);

        fill_rect(&mut cv, px + 1, body_y, rail_w, body_h, BG_RAIL);
        fill_rect(&mut cv, px + 1 + rail_w, body_y, 1, body_h, BORDER);

        let tab_h = ((body_h - sc(12.0, s)) / MainTab::ALL.len() as i32).clamp(sc(28.0, s), sc(42.0, s));
        for (i, &tab) in MainTab::ALL.iter().enumerate() {
            let ty = body_y + sc(6.0, s) + (i as i32) * tab_h;
            let active = self.tab == tab;
            let hov = mx >= px + 1 && mx < px + 1 + rail_w && my >= ty && my < ty + tab_h;
            if active {
                fill_rect(&mut cv, px + 1, ty + 1, rail_w - 2, tab_h - 2, BG_SELECTED);
                fill_rect(&mut cv, px + 1, ty + 1, sc(3.0, s), tab_h - 2, RED_BRIGHT);
            } else if hov {
                fill_rect(&mut cv, px + 1, ty + 1, rail_w - 2, tab_h - 2, BG_HOVER);
            }
            let ico_sz = sc(13.0, s).max(10);
            let ico_col = if active { RED_BRIGHT } else if hov { TEXT_PRI } else { TEXT_MUTED };
            draw_tab_icon(&mut cv, tab, px + sc(12.0, s), ty + (tab_h - ico_sz) / 2, ico_sz, ico_col);
            let lbl_col = if active { TEXT_PRI } else if hov { TEXT_PRI } else { TEXT_SEC };
            draw_text_clipped(&mut cv, &fonts.small, px + sc(32.0, s), baseline_center(ty, tab_h, &fonts.small), rail_w - sc(38.0, s), tab_display_label(tab), lbl_col);
            self.hits.push(HitBox { x0: px + 1, y0: ty, x1: px + 1 + rail_w, y1: ty + tab_h, action: HitAction::SelectTab(tab) });
        }

        // Main page content area
        let cx = px + 1 + rail_w + sc(12.0, s);
        let cy = body_y + sc(10.0, s);
        let cw = (px + panel_w - cx - sc(12.0, s)).max(sc(200.0, s));
        let ch = (body_h - sc(18.0, s)).max(sc(160.0, s));

        match self.tab {
            MainTab::Overview => self.paint_overview(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Wardrobe | MainTab::Store | MainTab::Hairstyles | MainTab::Makeup | MainTab::Accessories => {
                self.paint_catalog_page(&mut cv, cx, cy, cw, ch, fonts);
            }
            MainTab::Outfits => self.paint_outfits(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Body => self.paint_body_page(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::FaceDetails => self.paint_face_page(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::SavedCharacters => self.paint_saved_characters(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Settings => self.paint_settings(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Admin => self.paint_admin(&mut cv, cx, cy, cw, ch, fonts),
        }

        // Footer camera bar
        let fy = py + panel_h - foot_h;
        fill_rect(&mut cv, px + 1, fy, panel_w - 2, foot_h - 1, BG_RAIL);
        fill_rect(&mut cv, px + 1, fy, panel_w - 2, 1, BORDER);
        let cbh = sc(26.0, s);
        let cby = fy + (foot_h - cbh) / 2;
        let mut cbx = px + pad;
        cv.text(&fonts.small, cbx, baseline_center(cby, cbh, &fonts.small), "CAMERA", TEXT_MUTED);
        cbx += sc(56.0, s);
        for (preset, lbl, w_p) in [
            (CameraPreset::FullBody, "Full", sc(46.0, s)),
            (CameraPreset::Front, "Front", sc(52.0, s)),
            (CameraPreset::Side, "Side", sc(46.0, s)),
            (CameraPreset::Back, "Back", sc(48.0, s)),
            (CameraPreset::FaceCloseUp, "Face", sc(48.0, s)),
        ] {
            draw_button(&mut cv, &mut self.hits, &fonts.small, cbx, cby, w_p, cbh, lbl, self.cam_preset == preset, mx >= cbx && mx < cbx + w_p && my >= cby && my < cby + cbh, HitAction::SelectCameraPreset(preset));
            cbx += w_p + sc(4.0, s);
        }

        // Right side of footer: Rotate & Zoom
        let mut rbx = px + panel_w - pad;
        for (lbl, act) in [
            ("Z+", HitAction::CameraZoom(0.15)),
            ("Z-", HitAction::CameraZoom(-0.15)),
            ("R>", HitAction::CameraYaw(25.0)),
            ("<R", HitAction::CameraYaw(-25.0)),
        ] {
            let bw = sc(34.0, s);
            rbx -= bw;
            draw_button(&mut cv, &mut self.hits, &fonts.small, rbx, cby, bw, cbh, lbl, false, mx >= rbx && mx < rbx + bw && my >= cby && my < cby + cbh, act);
            rbx -= sc(4.0, s);
        }

        // Toast banner
        if let Some((ref msg, is_err, _)) = self.toast {
            let tw = (fonts.body.measure(msg) as i32 + sc(28.0, s)).min(panel_w - sc(40.0, s));
            let th = sc(34.0, s);
            let tx = px + (panel_w - tw) / 2;
            let ty = fy - th - sc(10.0, s);
            fill_rect(&mut cv, tx, ty, tw, th, if is_err { RED_DIM } else { BG_ELEVATED });
            stroke_rect(&mut cv, tx, ty, tw, th, if is_err { RED_BRIGHT } else { GREEN });
            draw_text_clipped(&mut cv, &fonts.body, tx + sc(14.0, s), ty + (th - fonts.body.height() as i32) / 2, tw - sc(24.0, s), msg, TEXT_PRI);
        }

        // Modal dialog overlay
        if self.modal != ModalKind::None {
            self.paint_modal(&mut cv, px, py, panel_w, panel_h, fonts);
        }

        let px = std::sync::Arc::new(cv.px);
        Layers {
            width,
            height,
            normal: px.clone(),
            selected: px,
            rows_top: 0,
            row_height: 0,
            rows: 0,
            highlight: 0,
            page: 0,
            scroll: 0,
            depth: 0,
            scale: s,
        }
    }

    fn paint_modal(&mut self, cv: &mut Canvas, px: i32, py: i32, pw: i32, ph: i32, fonts: &StudioFonts) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        fill_rect(cv, px, py, pw, ph, MODAL_SCRIM);
        let mw = sc(390.0, s).min(pw - sc(32.0, s));
        let mh = sc(168.0, s);
        let x = px + (pw - mw) / 2;
        let y = py + (ph - mh) / 2;
        fill_rect(cv, x, y, mw, mh, BG_PANEL);
        stroke_rect(cv, x, y, mw, mh, BORDER_RED);

        let (title, desc, has_input, confirm_lbl) = match &self.modal {
            ModalKind::ConfirmPurchaseItem(id) => {
                let name = self.catalog.get(*id).map_or("Item".to_string(), |i| i.display_name());
                let price = self.catalog.get(*id).map_or(0, |i| i.base_price);
                ("Confirm Purchase".to_string(), format!("Buy '{name}' for ${price}? (Balance: ${})", self.state.wallet_balance), false, "Confirm Buy")
            }
            ModalKind::ConfirmPurchaseOutfit(oid) => {
                let name = self.catalog.outfit_by_id(oid).map_or("Outfit".to_string(), |o| o.name.clone());
                let price = outfit_effective_price(&self.state, &self.catalog, oid);
                ("Confirm Outfit Purchase".to_string(), format!("Buy '{name}' for ${price}? (Balance: ${})", self.state.wallet_balance), false, "Confirm Buy")
            }
            ModalKind::NewOutfitName => ("Save Custom Outfit".to_string(), "Enter a name for your custom outfit:".to_string(), true, "Save"),
            ModalKind::RenameOutfit(_) => ("Rename Custom Outfit".to_string(), "Enter a new name:".to_string(), true, "Rename"),
            ModalKind::SaveCharName => ("Save Appearance Snapshot".to_string(), "Enter a name for this saved look:".to_string(), true, "Save"),
            ModalKind::AdminPinEntry => ("Unlock Management".to_string(), "Enter your local Management PIN:".to_string(), true, "Unlock"),
            ModalKind::AdminSetPin => ("Set Management PIN".to_string(), "Enter 4-16 chars (or leave blank for local toggle):".to_string(), true, "Save PIN"),
            ModalKind::AdminEditPrice(_) => ("Edit Item Price".to_string(), "Enter new store price in dollars:".to_string(), true, "Update"),
            ModalKind::None => return,
        };

        let pad = sc(16.0, s);
        cv.text(&fonts.heading, x + pad, y + sc(14.0, s), &title, TEXT_PRI);
        draw_text_clipped(cv, &fonts.small, x + pad, y + sc(42.0, s), mw - pad * 2, &desc, TEXT_SEC);

        if has_input {
            let iy = y + sc(70.0, s);
            let ih = sc(32.0, s);
            fill_rect(cv, x + pad, iy, mw - pad * 2, ih, BG_SURFACE);
            stroke_rect(cv, x + pad, iy, mw - pad * 2, ih, BORDER_RED);
            let disp = if matches!(self.modal, ModalKind::AdminPinEntry | ModalKind::AdminSetPin) {
                "*".repeat(self.text_buf.len())
            } else {
                self.text_buf.clone()
            };
            cv.text(&fonts.body, x + pad + sc(8.0, s), iy + sc(7.0, s), &format!("{disp}_"), TEXT_PRI);
        }

        let bw = sc(110.0, s);
        let bh = sc(30.0, s);
        let by = y + mh - pad - bh;
        let cx = x + mw - pad - bw;
        let cancel_x = cx - bw - sc(8.0, s);
        draw_button(cv, &mut self.hits, &fonts.small, cancel_x, by, bw, bh, "Cancel", false, mx >= cancel_x && mx < cancel_x + bw && my >= by && my < by + bh, HitAction::CloseModal);
        draw_button(cv, &mut self.hits, &fonts.small, cx, by, bw, bh, confirm_lbl, true, mx >= cx && mx < cx + bw && my >= by && my < by + bh, HitAction::ConfirmModal);
    }
}