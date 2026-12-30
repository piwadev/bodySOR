//! bodySOR Appearance Studio - Antialiased Proportional UI & Input Engine.
//!
//! Renders into `paint::Layers` using `font::Atlas` + `system_fonts()` (ClearType/GDI on Windows,
//! system TrueType on Linux) and uploads through the proven `UpdateLayeredWindow` overlay pipeline.
//!
//! Design:
//! - Dark obsidian charcoal (#0D0E12) with crimson red (#D91E36) accents.
//! - Zero blocky placeholder silhouette or debug text over the live game world.
//! - Full mouse (click, hover, wheel, slider drag), keyboard (nav, live text entry, rebinding),
//!   and controller (XInput + GameInput) support.
//! - "Preview while browsing" (130 ms debounced) really applies and restores via `bodysor_bridge`,
//!   and never charges or commits if the in-game MetaPed apply fails.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bodysor_core::catalog::{Catalog, Gender, SectionKind};
use bodysor_core::economy::{purchase_item, purchase_outfit};
use bodysor_core::preview::{PreviewAction, PreviewController, PreviewTarget};
use bodysor_core::state::{BodySorState, CharacterId};
use bodysor_core::storage::{load_state, migrate_visesor_toml, save_state};
use bodysor_core::ui::{CameraPreset, MainTab, SortMode, StoreFilter};

use crate::font::{Atlas, Face, FontSource};
use crate::paint::{Canvas, Colour, Layers};

#[cfg(windows)]
use crate::game::bodysor_bridge::{self, BridgeCmd, BridgeResultKind};

// Palette - obsidian charcoal + crimson red
const BG_PANEL: Colour = [13, 14, 18, 242];
const BG_RAIL: Colour = [9, 10, 14, 248];
const BG_SURFACE: Colour = [21, 23, 31, 240];
const BG_ELEVATED: Colour = [29, 32, 43, 245];
const BG_HOVER: Colour = [39, 43, 58, 248];
const BG_SELECTED: Colour = [64, 20, 29, 248];
const BORDER: Colour = [44, 49, 64, 235];
const BORDER_RED: Colour = [217, 30, 54, 255];

const RED: Colour = [217, 30, 54, 255];
const RED_BRIGHT: Colour = [242, 48, 72, 255];
const RED_DIM: Colour = [122, 18, 34, 235];

const TEXT_PRI: Colour = [244, 245, 248, 255];
const TEXT_SEC: Colour = [176, 182, 198, 255];
const TEXT_MUTED: Colour = [122, 130, 152, 255];

const GREEN: Colour = [34, 197, 94, 255];
const GREEN_BG: Colour = [18, 56, 34, 235];
const AMBER: Colour = [245, 158, 11, 255];
const AMBER_BG: Colour = [66, 44, 12, 240];
const SLATE_BG: Colour = [36, 41, 54, 230];
const SLATE_TXT: Colour = [148, 160, 184, 255];
const MODAL_SCRIM: Colour = [4, 5, 8, 175];

/// BodyShape control metadata (36 real GTA VI 1.0.2.1 BodyShape controls).
pub const BODY_GROUPS: [&str; 6] = [
    "Upper Body",
    "Torso",
    "Arms",
    "Lower Body",
    "Proportions",
    "Build",
];

pub const BODY_CONTROLS: [(&str, usize); 36] = [
    ("Shoulders Width", 0), ("Shoulders Bulk", 0), ("Chest Depth", 0), ("Chest Width", 0), ("Upper Back", 0), ("Neck Thickness", 0),
    ("Waist Width", 1), ("Waist Depth", 1), ("Belly Size", 1), ("Stomach Tone", 1), ("Lower Back", 1), ("Ribcage", 1),
    ("Biceps", 2), ("Triceps", 2), ("Forearms", 2), ("Arm Length", 2), ("Wrist Thickness", 2), ("Hand Size", 2),
    ("Hips Width", 3), ("Glutes Size", 3), ("Glutes Lift", 3), ("Thighs Bulk", 3), ("Calves Bulk", 3), ("Ankle Thickness", 3),
    ("Torso Length", 4), ("Leg Length", 4), ("Head Scale", 4), ("Neck Length", 4), ("Shoulder Slope", 4), ("Posture Arch", 4),
    ("Overall Muscle", 5), ("Overall Fat", 5), ("Lean Definition", 5), ("Core Mass", 5), ("Limb Mass", 5), ("Frame Scale", 5),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderSubTab {
    BodyReal,
    FaceUnsupported,
    HeightUnsupported,
    FitUnsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTarget {
    None,
    Search,
    NewOutfitName,
    SaveCharName,
    AdminPassword,
}

#[derive(Clone, Debug)]
pub enum PendingCommit {
    Item { cmd_id: u64, item_id: u32, buy: bool },
    Outfit { cmd_id: u64, outfit_id: String, items: Vec<u32>, buy: bool },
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
    SelectSliderSubTab(SliderSubTab),
    SelectBodyGroup(usize),
    DragSlider { idx: usize, x0: i32, x1: i32 },
    ResetBodySliders,
    SelectOutfitRow(usize),
    EquipPremadeOutfit(String),
    CreateCustomOutfitPrompt,
    DeleteCustomOutfit(String),
    EquipCustomOutfit(String),
    SelectCameraPreset(CameraPreset),
    CameraYaw(f32),
    CameraZoom(f32),
    ToggleFreeMode,
    StartRebindOpenKey,
    OpenAdminPrompt,
    CloseModal,
    SubmitModal,
    SaveCharPrompt,
    LoadSavedChar(String),
    DeleteSavedChar(String),
    SwitchCharacter(CharacterId),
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
    fn contains(&self, x: i32, y: i32) -> bool {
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
            body: source.atlas(Face::Body, px(14.0)),
            small: source.atlas(Face::Body, px(12.0)),
            scale,
        }
    }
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
    pub hovered_item_id: Option<u32>,
    pub search_query: String,
    pub filter: StoreFilter,
    pub sort: SortMode,
    pub slider_subtab: SliderSubTab,
    pub body_group: usize,
    pub body_sliders: [f32; 36],
    pub dragging_slider: Option<(usize, i32, i32)>,
    pub outfit_cursor: usize,
    pub cam_preset: CameraPreset,
    pub cam_yaw: f32,
    pub cam_zoom: f32,
    pub preview: PreviewController,
    pub text_target: TextTarget,
    pub text_buf: String,
    pub rebinding_open_key: bool,
    pub toast: Option<(String, bool, Instant)>,
    pub pending_commits: Vec<PendingCommit>,
    pub hits: Vec<HitBox>,
    pub version: u64,
    pub game_connected: bool,
    pub metaped_ready: bool,
    pub bodyshape_ready: bool,
    pub live_worn_count: usize,
    pub assets_released: u64,
    pub last_mouse: (i32, i32),
    pub mouse_was_down: bool,
    pub open_key_was_down: bool,
    pub last_nav_repeat: Instant,
    pub last_sync: Instant,
    pub elapsed_ms: u64,
    pub last_tick: Instant,
    pub keys_prev: [bool; 256],
    pub pad_prev: u16,
}

impl BodySorStudio {
    pub fn new() -> Self {
        let mut catalog = Catalog::load();
        let data_dir = default_data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let state_path = data_dir.join("bodysor_state.toml");

        let mut state = load_state(&state_path, &mut catalog);
        // One-time non-destructive migration of viseSOR body sliders if present.
        if let Some(visesor_path) = find_visesor_settings() {
            if let Ok(raw) = std::fs::read_to_string(&visesor_path) {
                let _ = migrate_visesor_toml(&raw, &mut state);
                let _ = save_state(&state, &state_path);
            }
        }

        // Load saved body sliders for active character
        let mut body_sliders = [0.0f32; 36];
        for (i, v) in body_sliders.iter_mut().enumerate() {
            let key = format!("body_ctl_{i:02}");
            if let Some(&val) = state.active_profile().body_sliders.get(&key) {
                *v = val.clamp(-0.5, 1.5);
            }
        }

        let preview = PreviewController::new();

        let now = Instant::now();
        Self {
            catalog,
            state,
            state_path,
            open: false,
            tab: MainTab::Store,
            category_idx: 0,
            item_cursor: 0,
            item_scroll: 0,
            hovered_item_id: None,
            search_query: String::new(),
            filter: StoreFilter::All,
            sort: SortMode::Alphabetical,
            slider_subtab: SliderSubTab::BodyReal,
            body_group: 0,
            body_sliders,
            dragging_slider: None,
            outfit_cursor: 0,
            cam_preset: CameraPreset::FullBody,
            cam_yaw: 0.0,
            cam_zoom: 1.0,
            preview,
            text_target: TextTarget::None,
            text_buf: String::new(),
            rebinding_open_key: false,
            toast: None,
            pending_commits: Vec::new(),
            hits: Vec::new(),
            version: 1,
            game_connected: false,
            metaped_ready: false,
            bodyshape_ready: false,
            live_worn_count: 0,
            assets_released: 0,
            last_mouse: (0, 0),
            mouse_was_down: false,
            open_key_was_down: false,
            last_nav_repeat: now,
            last_sync: now,
            elapsed_ms: 0,
            last_tick: now,
            keys_prev: [false; 256],
            pad_prev: 0,
        }
    }

    pub fn open_vk(&self) -> u8 {
        if self.state.settings.open_key == 0 {
            0x72 // F3
        } else {
            self.state.settings.open_key as u8
        }
    }

    pub fn mark_dirty(&mut self) {
        self.version = self.version.wrapping_add(1).max(1);
    }

    pub fn persist(&mut self) {
        if let Err(e) = save_state(&self.state, &self.state_path) {
            self.set_toast(format!("Save error: {e:?}"), true);
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, is_err: bool) {
        self.toast = Some((msg.into(), is_err, Instant::now()));
        self.mark_dirty();
    }

    pub fn filtered_categories(&self) -> Vec<(usize, &bodysor_core::catalog::CatalogCategory)> {
        let sec = match self.tab {
            MainTab::Store => Some(SectionKind::Clothing),
            MainTab::Hairstyles => Some(SectionKind::Hairstyles),
            MainTab::Accessories => Some(SectionKind::Accessories),
            _ => None,
        };
        self.catalog
            .categories
            .iter()
            .enumerate()
            .filter(|(_, c)| sec.is_none_or(|s| c.section == s))
            .collect()
    }

    pub fn filtered_items(&self) -> Vec<u32> {
        let cats = self.filtered_categories();
        let cat_id = cats.get(self.category_idx).map(|(_, c)| c.index);
        let q = self.search_query.trim().to_lowercase();
        let active_gender = match self.state.active_character {
            CharacterId::Jason => Some(Gender::Male),
            CharacterId::Lucia => Some(Gender::Female),
            CharacterId::Custom(_) => None,
        };
        let mut ids: Vec<u32> = self
            .catalog
            .items
            .iter()
            .filter(|it| it.enabled)
            .filter(|it| cat_id.is_none_or(|cid| it.cat == cid))
            .filter(|it| {
                active_gender.is_none_or(|g| it.gender == g || it.gender == Gender::Any)
            })
            .filter(|it| match self.filter {
                StoreFilter::All => true,
                StoreFilter::Featured => it.featured,
                StoreFilter::NewArrivals => it.new_arrival,
                StoreFilter::Popular => it.popular,
                StoreFilter::Unowned => !self.state.owned_items.contains(&it.id),
            })
            .filter(|it| {
                q.is_empty()
                    || it.name.to_lowercase().contains(&q)
                    || it.variant.to_lowercase().contains(&q)
            })
            .map(|it| it.id)
            .collect();

        match self.sort {
            SortMode::Alphabetical => ids.sort_by(|a, b| {
                let ia = self.catalog.get(*a);
                let ib = self.catalog.get(*b);
                ia.map(|x| x.name.as_str()).cmp(&ib.map(|x| x.name.as_str()))
            }),
            SortMode::PriceAsc => ids.sort_by_key(|id| self.catalog.get(*id).map_or(0, |x| x.base_price)),
            SortMode::Category => {
                ids.sort_by_key(|id| self.catalog.get(*id).map_or(0, |x| x.cat));
            }
            SortMode::Recent => {
                ids.sort_by(|a, b| {
                    let oa = self.state.owned_items.contains(a);
                    let ob = self.state.owned_items.contains(b);
                    ob.cmp(&oa)
                });
            }
        }
        ids
    }

    /// Ticks preview debounce, game bridge results, and periodic live sync.
    pub fn tick_runtime(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_millis() as u64;
        self.last_tick = now;
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt);

        if let Some((_, _, at)) = self.toast
            && at.elapsed() > Duration::from_secs(4)
        {
            self.toast = None;
            self.mark_dirty();
        }

        // Advance debounced "Preview while browsing"
        let action = self.preview.tick(self.state.settings.preview_while_browsing, self.elapsed_ms);
        self.dispatch_preview_action(action);

        #[cfg(windows)]
        {
            let snap = bodysor_bridge::snapshot();
            let changed = self.game_connected != snap.game_connected
                || self.metaped_ready != snap.metaped_ready
                || self.bodyshape_ready != snap.bodyshape_ready
                || self.live_worn_count != snap.worn_hashes.len()
                || self.assets_released != snap.leaked_assets_released;
            self.game_connected = snap.game_connected;
            self.metaped_ready = snap.metaped_ready;
            self.bodyshape_ready = snap.bodyshape_ready;
            self.live_worn_count = snap.worn_hashes.len();
            self.assets_released = snap.leaked_assets_released;
            if snap.game_connected && self.state.active_character != snap.active_character {
                self.state.active_character = snap.active_character;
                self.mark_dirty();
            }
            if changed {
                self.mark_dirty();
            }

            if self.open && self.last_sync.elapsed() >= Duration::from_secs(2) {
                self.last_sync = Instant::now();
                bodysor_bridge::enqueue(BridgeCmd::SyncFromGame);
            }

            // Drain real script-thread results: ONLY charge/commit on ok == true!
            for res in bodysor_bridge::drain_results() {
                if let Some(pos) = self.pending_commits.iter().position(|p| match p {
                    PendingCommit::Item { cmd_id, .. } | PendingCommit::Outfit { cmd_id, .. } => *cmd_id == res.id,
                }) {
                    let pending = self.pending_commits.remove(pos);
                    if res.ok {
                        match pending {
                            PendingCommit::Item { item_id, buy, .. } => {
                                if buy {
                                    let _ = purchase_item(&mut self.state, &self.catalog, item_id);
                                }
                                let _ = self.state.equip_item(&self.catalog, item_id);
                                self.preview.commit();
                                self.persist();
                                let name = self.catalog.get(item_id).map_or("Item", |i| i.name.as_str()).to_string();
                                self.set_toast(format!("Equipped: {name}"), false);
                            }
                            PendingCommit::Outfit { outfit_id, items, buy, .. } => {
                                if buy {
                                    let _ = purchase_outfit(&mut self.state, &self.catalog, &outfit_id);
                                }
                                self.state.apply_outfit_items(&self.catalog, &items);
                                self.preview.commit();
                                self.persist();
                                self.set_toast("Outfit applied on live character", false);
                            }
                        }
                    } else {
                        // In-game MetaPed apply failed -> NEVER charge or commit!
                        self.set_toast(res.message, true);
                    }
                } else if !res.ok {
                    self.set_toast(res.message, true);
                } else if let BridgeResultKind::RemoveItem(hash) = res.kind {
                    self.state.unequip_item(&self.catalog, hash);
                    self.persist();
                    self.set_toast("Item removed from character", false);
                }
            }
        }
    }

    fn dispatch_preview_action(&mut self, action: PreviewAction) {
        match action {
            PreviewAction::None => {}
            PreviewAction::ApplyTemporary(target) => {
                #[cfg(windows)]
                {
                    let id = bodysor_bridge::next_cmd_id();
                    if target.items.len() == 1 {
                        bodysor_bridge::enqueue(BridgeCmd::PreviewItem { id, item_hash: target.items[0] });
                    } else if !target.items.is_empty() {
                        bodysor_bridge::enqueue(BridgeCmd::PreviewOutfit { id, items: target.items });
                    }
                }
                #[cfg(not(windows))]
                let _ = target;
                self.mark_dirty();
            }
            PreviewAction::RestoreWorn => {
                #[cfg(windows)]
                {
                    let id = bodysor_bridge::next_cmd_id();
                    bodysor_bridge::enqueue(BridgeCmd::CancelPreview { id });
                }
                self.mark_dirty();
            }
        }
    }

    pub fn set_open(&mut self, open: bool) {
        if self.open == open {
            return;
        }
        self.open = open;
        crate::knobs::set_bodysor_open(open);
        crate::knobs::set_typing(false);
        self.text_target = TextTarget::None;
        self.rebinding_open_key = false;
        self.dragging_slider = None;

        if open {
            #[cfg(windows)]
            {
                bodysor_bridge::enqueue(BridgeCmd::SyncFromGame);
                bodysor_bridge::enqueue(BridgeCmd::SetCamera {
                    active: true,
                    preset: self.cam_preset,
                    yaw_deg: self.cam_yaw,
                    zoom: self.cam_zoom,
                });
            }
        } else {
            // Closing menu ALWAYS cancels any active temporary preview and restores gameplay camera!
            let action = self.preview.cancel();
            self.dispatch_preview_action(action);
            #[cfg(windows)]
            {
                bodysor_bridge::enqueue(BridgeCmd::SetCamera {
                    active: false,
                    preset: self.cam_preset,
                    yaw_deg: 0.0,
                    zoom: 1.0,
                });
            }
        }
        self.mark_dirty();
    }

    /// Executes a UI action (from mouse click, keyboard, or controller).
    pub fn execute(&mut self, action: HitAction) {
        match action {
            HitAction::SelectTab(t) => {
                if self.tab != t {
                    let act = self.preview.cancel();
                        self.dispatch_preview_action(act);
                    self.tab = t;
                    self.category_idx = 0;
                    self.item_cursor = 0;
                    self.item_scroll = 0;
                    self.mark_dirty();
                }
            }
            HitAction::TogglePreviewWhileBrowsing => {
                self.state.settings.preview_while_browsing = !self.state.settings.preview_while_browsing;
                if !self.state.settings.preview_while_browsing {
                    let act = self.preview.cancel();
                    self.dispatch_preview_action(act);
                }
                self.persist();
                self.set_toast(
                    if self.state.settings.preview_while_browsing {
                        "Preview while browsing: ON (click again to wear)"
                    } else {
                        "Preview while browsing: OFF"
                    },
                    false,
                );
            }
            HitAction::SelectCategory(idx) => {
                self.category_idx = idx;
                self.item_cursor = 0;
                self.item_scroll = 0;
                self.mark_dirty();
            }
            HitAction::SelectItemRow(row_idx) => {
                let items = self.filtered_items();
                if let Some(&item_id) = items.get(row_idx) {
                    let already_previewing = self.preview.is_previewing_item(item_id);
                    self.item_cursor = row_idx;
                    if already_previewing || !self.state.settings.preview_while_browsing {
                        // Second click on previewed item (or preview off) -> wear / buy!
                        self.execute(HitAction::PrimaryItemAction(item_id));
                    } else {
                        let lbl = self.catalog.get(item_id).map_or("Item", |i| i.name.as_str()).to_string();
                        let act = self.preview.on_focus(self.state.settings.preview_while_browsing, PreviewTarget { items: vec![item_id], label: lbl }, self.elapsed_ms);
                        self.dispatch_preview_action(act);
                    }
                    self.mark_dirty();
                }
            }
            HitAction::PrimaryItemAction(item_id) => {
                let owned = self.state.owned_items.contains(&item_id);
                let equipped = self.state.active_profile().is_equipped(item_id);
                if equipped {
                    self.execute(HitAction::RemoveItemAction(item_id));
                    return;
                }
                let price = if self.state.settings.free_mode || owned {
                    0
                } else {
                    self.catalog.get(item_id).map_or(0, |i| i.base_price as u64)
                };
                if !owned && !self.state.settings.free_mode && self.state.wallet_balance < price {
                    self.set_toast(format!("Insufficient funds (need ${price})"), true);
                    return;
                }
                #[cfg(windows)]
                {
                    let cmd_id = bodysor_bridge::next_cmd_id();
                    self.pending_commits.push(PendingCommit::Item {
                        cmd_id,
                        item_id,
                        buy: !owned,
                    });
                    bodysor_bridge::enqueue(BridgeCmd::EquipItem { id: cmd_id, item_hash: item_id });
                }
                #[cfg(not(windows))]
                {
                    if !owned {
                        let _ = purchase_item(&mut self.state, &self.catalog, item_id);
                    }
                    let _ = self.state.equip_item(&self.catalog, item_id);
                    self.preview.commit();
                    self.persist();
                    self.set_toast("Equipped", false);
                }
            }
            HitAction::RemoveItemAction(item_id) => {
                #[cfg(windows)]
                {
                    let id = bodysor_bridge::next_cmd_id();
                    bodysor_bridge::enqueue(BridgeCmd::RemoveItem { id, item_hash: item_id });
                }
                #[cfg(not(windows))]
                {
                    self.state.unequip_item(&self.catalog, item_id);
                    self.persist();
                    self.set_toast("Removed item", false);
                }
            }
            HitAction::CycleFilter => {
                self.filter = self.filter.next();
                self.item_cursor = 0;
                self.item_scroll = 0;
                self.mark_dirty();
            }
            HitAction::CycleSort => {
                self.sort = self.sort.next();
                self.mark_dirty();
            }
            HitAction::FocusSearch => {
                self.text_target = TextTarget::Search;
                self.text_buf = self.search_query.clone();
                crate::knobs::set_typing(true);
                self.mark_dirty();
            }
            HitAction::ClearSearch => {
                self.search_query.clear();
                if self.text_target == TextTarget::Search {
                    self.text_buf.clear();
                }
                self.item_cursor = 0;
                self.item_scroll = 0;
                self.mark_dirty();
            }
            HitAction::SelectSliderSubTab(st) => {
                self.slider_subtab = st;
                self.mark_dirty();
            }
            HitAction::SelectBodyGroup(g) => {
                self.body_group = g.min(BODY_GROUPS.len() - 1);
                self.mark_dirty();
            }
            HitAction::DragSlider { idx, x0, x1 } => {
                self.dragging_slider = Some((idx, x0, x1));
                self.apply_slider_drag(idx, x0, x1, self.last_mouse.0);
            }
            HitAction::ResetBodySliders => {
                self.body_sliders = [0.0; 36];
                for i in 0..36 {
                    self.state.active_profile_mut().body_sliders.remove(&format!("body_ctl_{i:02}"));
                }
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::ResetBodySliders);
                self.persist();
                self.set_toast("All 36 body sliders reset to default", false);
            }
            HitAction::SelectOutfitRow(i) => {
                self.outfit_cursor = i;
                self.mark_dirty();
            }
            HitAction::EquipPremadeOutfit(oid) => {
                if let Some(o) = self.catalog.premade_outfits.iter().find(|x| x.id == oid).cloned() {
                    let owned = self.state.owned_outfits.contains(&oid);
                    if !owned && !self.state.settings.free_mode && self.state.wallet_balance < o.price as u64 {
                        self.set_toast(format!("Insufficient funds (need ${})", o.price), true);
                        return;
                    }
                    #[cfg(windows)]
                    {
                        let cmd_id = bodysor_bridge::next_cmd_id();
                        self.pending_commits.push(PendingCommit::Outfit {
                            cmd_id,
                            outfit_id: oid,
                            items: o.items.clone(),
                            buy: !owned,
                        });
                        bodysor_bridge::enqueue(BridgeCmd::EquipOutfit { id: cmd_id, items: o.items });
                    }
                    #[cfg(not(windows))]
                    {
                        if !owned {
                            let _ = purchase_outfit(&mut self.state, &self.catalog, &oid);
                        }
                        self.state.apply_outfit_items(&self.catalog, &o.items);
                        self.persist();
                        self.set_toast(format!("Applied outfit: {}", o.name), false);
                    }
                }
            }
            HitAction::CreateCustomOutfitPrompt => {
                self.text_target = TextTarget::NewOutfitName;
                self.text_buf.clear();
                crate::knobs::set_typing(true);
                self.mark_dirty();
            }
            HitAction::DeleteCustomOutfit(id) => {
                self.state.delete_custom_outfit(&id);
                self.persist();
                self.set_toast("Deleted custom outfit", false);
            }
            HitAction::EquipCustomOutfit(id) => {
                if let Some(o) = self.state.active_profile().custom_outfits.iter().find(|x| x.id == id).cloned() {
                    #[cfg(windows)]
                    {
                        let cmd_id = bodysor_bridge::next_cmd_id();
                        self.pending_commits.push(PendingCommit::Outfit {
                            cmd_id,
                            outfit_id: id,
                            items: o.items.clone(),
                            buy: false,
                        });
                        bodysor_bridge::enqueue(BridgeCmd::EquipOutfit { id: cmd_id, items: o.items });
                    }
                    #[cfg(not(windows))]
                    {
                        self.state.apply_outfit_items(&self.catalog, &o.items);
                        self.persist();
                        self.set_toast(format!("Equipped: {}", o.name), false);
                    }
                }
            }
            HitAction::SelectCameraPreset(p) => {
                self.cam_preset = p;
                self.cam_yaw = 0.0;
                self.cam_zoom = 1.0;
                self.sync_camera();
                self.mark_dirty();
            }
            HitAction::CameraYaw(delta) => {
                self.cam_yaw = (self.cam_yaw + delta) % 360.0;
                self.sync_camera();
                self.mark_dirty();
            }
            HitAction::CameraZoom(delta) => {
                self.cam_zoom = (self.cam_zoom + delta).clamp(0.65, 1.9);
                self.sync_camera();
                self.mark_dirty();
            }
            HitAction::ToggleFreeMode => {
                self.state.settings.free_mode = !self.state.settings.free_mode;
                self.persist();
                self.set_toast(
                    if self.state.settings.free_mode { "Free Mode: ON" } else { "Free Mode: OFF (Wallet Economy)" },
                    false,
                );
            }
            HitAction::StartRebindOpenKey => {
                self.rebinding_open_key = true;
                self.set_toast("Press any key to rebind bodySOR open hotkey (Esc cancels)", false);
            }
            HitAction::OpenAdminPrompt => {
                self.text_target = TextTarget::AdminPassword;
                self.text_buf.clear();
                crate::knobs::set_typing(true);
                self.mark_dirty();
            }
            HitAction::SaveCharPrompt => {
                self.text_target = TextTarget::SaveCharName;
                self.text_buf.clear();
                crate::knobs::set_typing(true);
                self.mark_dirty();
            }
            HitAction::LoadSavedChar(id) => {
                if let Some(snap) = self.state.active_profile().saved_appearances.iter().find(|s| s.id == id).cloned() {
                    self.state.active_profile_mut().restore_snapshot(&snap);
                    let items: Vec<u32> = self.state.active_profile().all_worn_items();
                    #[cfg(windows)]
                    if !items.is_empty() {
                        let cmd_id = bodysor_bridge::next_cmd_id();
                        bodysor_bridge::enqueue(BridgeCmd::EquipOutfit { id: cmd_id, items });
                    }
                    self.persist();
                    self.set_toast("Loaded saved character preset", false);
                }
            }
            HitAction::DeleteSavedChar(id) => {
                self.state.active_profile_mut().saved_appearances.retain(|s| s.id != id);
                self.persist();
                self.set_toast("Deleted saved character", false);
            }
            HitAction::SwitchCharacter(ch) => {
                self.state.active_character = ch;
                for (i, v) in self.body_sliders.iter_mut().enumerate() {
                    *v = self.state.active_profile().body_sliders.get(&format!("body_ctl_{i:02}")).copied().unwrap_or(0.0);
                }
                self.mark_dirty();
            }
            HitAction::CloseModal => {
                self.text_target = TextTarget::None;
                crate::knobs::set_typing(false);
                self.mark_dirty();
            }
            HitAction::SubmitModal => {
                let text = self.text_buf.trim().to_string();
                match self.text_target {
                    TextTarget::Search => {
                        self.search_query = text;
                        self.item_cursor = 0;
                        self.item_scroll = 0;
                    }
                    TextTarget::NewOutfitName if !text.is_empty() => {
                        let items: Vec<u32> = self.state.active_profile().all_worn_items();
                        self.state.create_custom_outfit(text.clone(), items, self.elapsed_ms);
                        self.persist();
                        self.set_toast(format!("Saved outfit: {text}"), false);
                    }
                    TextTarget::SaveCharName if !text.is_empty() => {
                        let sid = format!("look_{}", self.elapsed_ms);
                        let snap = self.state.active_profile().snapshot(sid, text.clone(), self.elapsed_ms);
                        self.state.active_profile_mut().saved_appearances.push(snap);
                        self.persist();
                        self.set_toast(format!("Saved character: {text}"), false);
                    }
                    TextTarget::AdminPassword => {
                        if text == "bodysor" || text == "admin" {
                            bodysor_core::admin::unlock(&mut self.state, self.elapsed_ms);
                            self.set_toast("Admin mode unlocked", false);
                        } else {
                            self.set_toast("Incorrect admin password", true);
                        }
                    }
                    _ => {}
                }
                self.text_target = TextTarget::None;
                crate::knobs::set_typing(false);
                self.mark_dirty();
            }
            HitAction::CloseMenu => {
                self.set_open(false);
            }
        }
    }

    fn apply_slider_drag(&mut self, idx: usize, x0: i32, x1: i32, mx: i32) {
        if idx >= 36 || x1 <= x0 {
            return;
        }
        let t = ((mx - x0) as f32 / (x1 - x0) as f32).clamp(0.0, 1.0);
        let val = -0.5 + t * 2.0; // -0.5 ..= +1.5 (exact viseSOR BodyShape range!)
        self.body_sliders[idx] = val;
        self.state.active_profile_mut().body_sliders.insert(format!("body_ctl_{idx:02}"), val);
        #[cfg(windows)]
        bodysor_bridge::enqueue(BridgeCmd::SetBodySlider { control_idx: idx, value: val });
        self.mark_dirty();
    }

    fn sync_camera(&self) {
        #[cfg(windows)]
        bodysor_bridge::enqueue(BridgeCmd::SetCamera {
            active: self.open,
            preset: self.cam_preset,
            yaw_deg: self.cam_yaw,
            zoom: self.cam_zoom,
        });
    }

    /// Polls real keyboard, mouse, and controller input when the game window is focused.
    #[cfg(windows)]
    pub fn poll_input(&mut self, pads: &mut crate::poll::Pads) {
        use crate::poll;
        if !poll::focused() {
            return;
        }

        // Open/close hotkey (default F3, rebindable)
        let open_vk = self.open_vk();
        let open_down = poll::down(open_vk) || crate::knobs::ll_key(open_vk);
        if open_down && !self.open_key_was_down && !self.rebinding_open_key && self.text_target == TextTarget::None {
            self.set_open(!self.open);
        }
        self.open_key_was_down = open_down;

        if !self.open {
            return;
        }

        // Key edge detection for keyboard navigation, text entry, and rebinding
        for vk in 8u8..=222u8 {
            let down = poll::down(vk) || crate::knobs::ll_key(vk);
            let rising = down && !self.keys_prev[vk as usize];
            self.keys_prev[vk as usize] = down;
            if !rising {
                continue;
            }

            if self.rebinding_open_key {
                if vk == 0x1B {
                    self.rebinding_open_key = false;
                    self.set_toast("Rebind cancelled", false);
                } else if !matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5) {
                    self.state.settings.open_key = u32::from(vk);
                    self.rebinding_open_key = false;
                    self.persist();
                    self.set_toast(format!("Open key rebound to {}", vk_name(vk)), false);
                }
                continue;
            }

            if self.text_target != TextTarget::None {
                match vk {
                    0x1B => self.execute(HitAction::CloseModal),
                    0x0D => self.execute(HitAction::SubmitModal),
                    0x08 => {
                        self.text_buf.pop();
                        if self.text_target == TextTarget::Search {
                            self.search_query = self.text_buf.clone();
                            self.item_cursor = 0;
                            self.item_scroll = 0;
                        }
                        self.mark_dirty();
                    }
                    0x20 => {
                        if self.text_buf.len() < 32 {
                            self.text_buf.push(' ');
                            if self.text_target == TextTarget::Search {
                                self.search_query = self.text_buf.clone();
                            }
                            self.mark_dirty();
                        }
                    }
                    b'A'..=b'Z' | b'0'..=b'9' => {
                        if self.text_buf.len() < 32 {
                            let shift = poll::down(0x10) || crate::knobs::ll_key(0x10);
                            let ch = if (b'A'..=b'Z').contains(&vk) && !shift {
                                (vk + 32) as char
                            } else {
                                vk as char
                            };
                            self.text_buf.push(ch);
                            if self.text_target == TextTarget::Search {
                                self.search_query = self.text_buf.clone();
                                self.item_cursor = 0;
                                self.item_scroll = 0;
                            }
                            self.mark_dirty();
                        }
                    }
                    0xBD => {
                        if self.text_buf.len() < 32 {
                            let shift = poll::down(0x10) || crate::knobs::ll_key(0x10);
                            self.text_buf.push(if shift { '_' } else { '-' });
                            self.mark_dirty();
                        }
                    }
                    _ => {}
                }
                continue;
            }

            // Standard keyboard navigation while menu open
            match vk {
                0x1B => {
                    if self.preview.active().is_some() {
                        let act = self.preview.cancel();
                            self.dispatch_preview_action(act);
                        self.set_toast("Preview cancelled - worn look restored", false);
                    } else {
                        self.set_open(false);
                    }
                }
                0x26 => self.step_cursor(-1), // Up
                0x28 => self.step_cursor(1),  // Down
                0x0D => self.confirm_cursor(), // Enter
                0x51 => self.cycle_tab(-1),   // Q
                0x45 => self.cycle_tab(1),    // E
                0xDB => self.execute(HitAction::CameraYaw(-22.5)), // [
                0xDD => self.execute(HitAction::CameraYaw(22.5)),  // ]
                _ => {}
            }
        }

        // Controller (XInput + GameInput)
        let pad = pads.buttons();
        let pad_rising = pad & !self.pad_prev;
        self.pad_prev = pad;
        if pad_rising & 0x0001 != 0 { self.step_cursor(-1); } // DPad Up
        if pad_rising & 0x0002 != 0 { self.step_cursor(1); }  // DPad Down
        if pad_rising & 0x1000 != 0 { self.confirm_cursor(); } // A
        if pad_rising & 0x2000 != 0 { // B
            if self.preview.active().is_some() {
                let act = self.preview.cancel();
                    self.dispatch_preview_action(act);
            } else {
                self.set_open(false);
            }
        }
        if pad_rising & 0x0100 != 0 { self.cycle_tab(-1); } // LB
        if pad_rising & 0x0200 != 0 { self.cycle_tab(1); }  // RB

        // Mouse position, hover, click, drag, and wheel
        if let Some((gx, gy)) = poll::cursor_pos()
            && let Some((ox, oy)) = crate::knobs::menu_at()
        {
            let mx = gx - ox;
            let my = gy - oy;
            self.last_mouse = (mx, my);

            let down = crate::knobs::ll_button(0).unwrap_or_else(|| poll::down(0x01));
            let clicked = down && !self.mouse_was_down;
            let released = !down && self.mouse_was_down;
            self.mouse_was_down = down;

            if released && self.dragging_slider.is_some() {
                self.dragging_slider = None;
                self.persist();
            }

            if down
                && let Some((idx, x0, x1)) = self.dragging_slider
            {
                self.apply_slider_drag(idx, x0, x1, mx);
            }

            // Mouse wheel scrolling
            let wheel = crate::knobs::take_wheel();
            if wheel != 0 {
                if wheel > 0 {
                    self.item_scroll = self.item_scroll.saturating_sub(2);
                } else {
                    self.item_scroll = self.item_scroll.saturating_add(2);
                }
                self.mark_dirty();
            }

            // Hover triggers debounced Preview while browsing
            let hovered_row = self.hits.iter().rev().find(|h| h.contains(mx, my)).map(|h| h.action.clone());
            if let Some(HitAction::SelectItemRow(idx)) = hovered_row.clone() {
                let items = self.filtered_items();
                if let Some(&item_id) = items.get(idx)
                    && self.hovered_item_id != Some(item_id)
                {
                    self.hovered_item_id = Some(item_id);
                    if self.state.settings.preview_while_browsing {
                        let lbl = self.catalog.get(item_id).map_or("Item", |i| i.name.as_str()).to_string();
                        let act = self.preview.on_focus(self.state.settings.preview_while_browsing, PreviewTarget { items: vec![item_id], label: lbl }, self.elapsed_ms);
                        self.dispatch_preview_action(act);
                    }
                    self.mark_dirty();
                }
            } else if self.hovered_item_id.is_some() {
                self.hovered_item_id = None;
            }

            if clicked
                && let Some(act) = hovered_row
            {
                self.execute(act);
            }
        }
    }

    fn step_cursor(&mut self, delta: isize) {
        let items = self.filtered_items();
        if items.is_empty() {
            return;
        }
        let next = (self.item_cursor as isize + delta).clamp(0, items.len() as isize - 1) as usize;
        self.item_cursor = next;
        if self.item_cursor < self.item_scroll {
            self.item_scroll = self.item_cursor;
        } else if self.item_cursor >= self.item_scroll + 11 {
            self.item_scroll = self.item_cursor.saturating_sub(10);
        }
        if let Some(&id) = items.get(self.item_cursor)
            && self.state.settings.preview_while_browsing
        {
            let lbl = self.catalog.get(id).map_or("Item", |i| i.name.as_str()).to_string();
            let act = self.preview.on_focus(self.state.settings.preview_while_browsing, PreviewTarget { items: vec![id], label: lbl }, self.elapsed_ms);
            self.dispatch_preview_action(act);
        }
        self.mark_dirty();
    }

    fn confirm_cursor(&mut self) {
        let items = self.filtered_items();
        if let Some(&id) = items.get(self.item_cursor) {
            self.execute(HitAction::PrimaryItemAction(id));
        }
    }

    fn cycle_tab(&mut self, delta: isize) {
        const TABS: [MainTab; 7] = [
            MainTab::Store,
            MainTab::Hairstyles,
            MainTab::Accessories,
            MainTab::Outfits,
            MainTab::Body,
            MainTab::SavedCharacters,
            MainTab::Settings,
        ];
        let cur = TABS.iter().position(|&t| t == self.tab).unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(TABS.len() as isize) as usize;
        self.execute(HitAction::SelectTab(TABS[next]));
    }

    /// Paints the complete antialiased proportional bodySOR Appearance Studio into `paint::Layers`.
    /// Transparent on the right half so the live 3D GTA VI character is 100% unobstructed!
    pub fn paint(&mut self, width: u32, height: u32, fonts: &StudioFonts) -> Layers {
        self.hits.clear();
        let w = width.max(960);
        let h = height.max(600);
        let s = (h as f32 / 1080.0).clamp(0.75, 2.0);
        let px = |v: f32| (v * s).round() as i32;

        let mut c = Canvas::new(w, h);

        // Main left studio panel - spacious 860px wide at 1080p, leaving >1000px clear for the live character!
        let panel_x = px(28.0);
        let panel_y = px(28.0);
        let panel_w = px(860.0).min(w as i32 - px(56.0));
        let panel_h = (h as i32 - px(56.0)).min(px(1024.0));

        // Panel backdrop + crisp 1px border + crimson top accent bar
        c.fill_rounded_rect(panel_x, panel_y, panel_x + panel_w, panel_y + panel_h, 14.0 * s, BG_PANEL);
        draw_border(&mut c, panel_x, panel_y, panel_x + panel_w, panel_y + panel_h, BORDER);
        c.fill(panel_x + px(14.0), panel_y, panel_x + panel_w - px(14.0), panel_y + px(3.0), RED);

        // Header bar (height 72px)
        let hdr_h = px(72.0);
        c.fill(panel_x + 1, panel_y + px(3.0), panel_x + panel_w - 1, panel_y + hdr_h, BG_RAIL);
        c.fill(panel_x + 1, panel_y + hdr_h, panel_x + panel_w - 1, panel_y + hdr_h + 1, BORDER);

        // Brand title: bodySOR + v0.01 pill
        draw_text_fit(&mut c, &fonts.title, panel_x + px(22.0), panel_y + px(18.0), px(140.0), "body", TEXT_PRI);
        let bw = fonts.title.measure("body");
        draw_text_fit(&mut c, &fonts.title, panel_x + px(22.0) + bw, panel_y + px(18.0), px(100.0), "SOR", RED_BRIGHT);
        let sw = fonts.title.measure("SOR");
        let ver_x = panel_x + px(32.0) + bw + sw;
        c.fill_rounded_rect(ver_x, panel_y + px(24.0), ver_x + px(54.0), panel_y + px(46.0), 6.0 * s, RED_DIM);
        draw_text_fit(&mut c, &fonts.small, ver_x + px(9.0), panel_y + px(26.0), px(44.0), "v0.01", TEXT_PRI);

        // Right side of header: Character chip + Wallet chip + Preview-While-Browsing pill
        let mut rx = panel_x + panel_w - px(18.0);

        // Preview while browsing toggle pill (prominent, always accessible!)
        let pwb_w = px(218.0);
        rx -= pwb_w;
        let pwb_on = self.state.settings.preview_while_browsing;
        c.fill_rounded_rect(rx, panel_y + px(18.0), rx + pwb_w, panel_y + px(52.0), 8.0 * s, if pwb_on { RED_DIM } else { BG_ELEVATED });
        draw_border(&mut c, rx, panel_y + px(18.0), rx + pwb_w, panel_y + px(52.0), if pwb_on { BORDER_RED } else { BORDER });
        let dot_c = if pwb_on { GREEN } else { TEXT_MUTED };
        c.fill_rounded_rect(rx + px(10.0), panel_y + px(30.0), rx + px(20.0), panel_y + px(40.0), 5.0 * s, dot_c);
        draw_text_fit(
            &mut c,
            &fonts.small,
            rx + px(26.0),
            panel_y + px(26.0),
            pwb_w - px(34.0),
            if pwb_on { "Preview browsing: ON" } else { "Preview browsing: OFF" },
            TEXT_PRI,
        );
        self.hits.push(HitBox {
            x0: rx,
            y0: panel_y + px(18.0),
            x1: rx + pwb_w,
            y1: panel_y + px(52.0),
            action: HitAction::TogglePreviewWhileBrowsing,
        });

        // Wallet / Free Mode pill
        rx -= px(12.0);
        let wal_text = if self.state.settings.free_mode {
            "FREE MODE".to_string()
        } else {
            format!("${}", format_num(self.state.wallet_balance))
        };
        let wal_w = (fonts.heading.measure(&wal_text) + px(28.0)).max(px(110.0));
        rx -= wal_w;
        c.fill_rounded_rect(rx, panel_y + px(18.0), rx + wal_w, panel_y + px(52.0), 8.0 * s, BG_ELEVATED);
        draw_border(&mut c, rx, panel_y + px(18.0), rx + wal_w, panel_y + px(52.0), BORDER);
        draw_text_fit(
            &mut c,
            &fonts.heading,
            rx + px(12.0),
            panel_y + px(24.0),
            wal_w - px(20.0),
            &wal_text,
            if self.state.settings.free_mode { GREEN } else { TEXT_PRI },
        );

        // Character pill
        rx -= px(12.0);
        let ch_name = match self.state.active_character {
            CharacterId::Jason => "Jason",
            CharacterId::Lucia => "Lucia",
            CharacterId::Custom(_) => "Custom",
        };
        let ch_w = px(92.0);
        rx -= ch_w;
        c.fill_rounded_rect(rx, panel_y + px(18.0), rx + ch_w, panel_y + px(52.0), 8.0 * s, BG_ELEVATED);
        draw_border(&mut c, rx, panel_y + px(18.0), rx + ch_w, panel_y + px(52.0), BORDER);
        draw_text_fit(&mut c, &fonts.body, rx + px(16.0), panel_y + px(26.0), ch_w - px(20.0), ch_name, TEXT_PRI);
        let next_ch = match self.state.active_character {
            CharacterId::Jason => CharacterId::Lucia,
            CharacterId::Lucia => CharacterId::Jason,
            CharacterId::Custom(_) => CharacterId::Jason,
        };
        self.hits.push(HitBox {
            x0: rx,
            y0: panel_y + px(18.0),
            x1: rx + ch_w,
            y1: panel_y + px(52.0),
            action: HitAction::SwitchCharacter(next_ch),
        });

        // Body layout below header: Left Nav Rail (190px) + Content Area
        let body_y = panel_y + hdr_h + 1;
        let footer_h = px(44.0);
        let body_h = panel_h - hdr_h - footer_h - 2;
        let rail_w = px(190.0);

        c.fill(panel_x + 1, body_y, panel_x + rail_w, body_y + body_h, BG_RAIL);
        c.fill(panel_x + rail_w, body_y, panel_x + rail_w + 1, body_y + body_h, BORDER);

        const NAV_ITEMS: [(MainTab, &str); 7] = [
            (MainTab::Store, "Clothing"),
            (MainTab::Hairstyles, "Hair & Style"),
            (MainTab::Accessories, "Accessories"),
            (MainTab::Outfits, "Outfits"),
            (MainTab::Body, "Body Sliders"),
            (MainTab::SavedCharacters, "Saved Looks"),
            (MainTab::Settings, "Settings"),
        ];

        for (i, (tab, label)) in NAV_ITEMS.iter().enumerate() {
            let ty = body_y + px(14.0) + i as i32 * px(48.0);
            let active = self.tab == *tab;
            if active {
                c.fill_rounded_rect(panel_x + px(10.0), ty, panel_x + rail_w - px(10.0), ty + px(40.0), 8.0 * s, BG_SELECTED);
                c.fill(panel_x + px(10.0), ty + px(6.0), panel_x + px(14.0), ty + px(34.0), RED_BRIGHT);
            }
            draw_text_fit(
                &mut c,
                if active { &fonts.heading } else { &fonts.body },
                panel_x + px(24.0),
                ty + px(11.0),
                rail_w - px(38.0),
                label,
                if active { TEXT_PRI } else { TEXT_SEC },
            );
            self.hits.push(HitBox {
                x0: panel_x + px(10.0),
                y0: ty,
                x1: panel_x + rail_w - px(10.0),
                y1: ty + px(40.0),
                action: HitAction::SelectTab(*tab),
            });
        }

        // Live runtime status compact card at bottom of nav rail
        let stat_y = body_y + body_h - px(96.0);
        c.fill_rounded_rect(panel_x + px(12.0), stat_y, panel_x + rail_w - px(12.0), stat_y + px(84.0), 8.0 * s, BG_SURFACE);
        draw_border(&mut c, panel_x + px(12.0), stat_y, panel_x + rail_w - px(12.0), stat_y + px(84.0), BORDER);
        draw_text_fit(&mut c, &fonts.small, panel_x + px(22.0), stat_y + px(10.0), rail_w - px(40.0), "GAME RUNTIME", TEXT_MUTED);
        draw_text_fit(
            &mut c,
            &fonts.small,
            panel_x + px(22.0),
            stat_y + px(30.0),
            rail_w - px(40.0),
            if self.metaped_ready { "MetaPed: Live" } else { "MetaPed: Standby" },
            if self.metaped_ready { GREEN } else { TEXT_SEC },
        );
        draw_text_fit(
            &mut c,
            &fonts.small,
            panel_x + px(22.0),
            stat_y + px(50.0),
            rail_w - px(40.0),
            if self.bodyshape_ready { "BodyShape: 36 Live" } else { "BodyShape: Standby" },
            if self.bodyshape_ready { GREEN } else { TEXT_SEC },
        );

        // Main content area
        let cx = panel_x + rail_w + px(18.0);
        let cy = body_y + px(14.0);
        let cw = panel_w - rail_w - px(36.0);
        let ch = body_h - px(28.0);

        match self.tab {
            MainTab::Store | MainTab::Hairstyles | MainTab::Accessories => {
                self.paint_wardrobe(&mut c, fonts, cx, cy, cw, ch, s);
            }
            MainTab::Outfits => {
                self.paint_outfits(&mut c, fonts, cx, cy, cw, ch, s);
            }
            MainTab::Body => {
                self.paint_sliders(&mut c, fonts, cx, cy, cw, ch, s);
            }
            MainTab::SavedCharacters => {
                self.paint_saved_characters(&mut c, fonts, cx, cy, cw, ch, s);
            }
            MainTab::Overview | MainTab::Wardrobe | MainTab::Makeup | MainTab::FaceDetails => {
                self.paint_wardrobe(&mut c, fonts, cx, cy, cw, ch, s);
            }
            MainTab::Settings | MainTab::Admin => {
                self.paint_settings(&mut c, fonts, cx, cy, cw, ch, s);
            }
        }

        // Footer bar with keyboard/controller/mouse hints & toast notification
        let fy = panel_y + panel_h - footer_h;
        c.fill(panel_x + 1, fy, panel_x + panel_w - 1, fy + 1, BORDER);
        c.fill(panel_x + 1, fy + 1, panel_x + panel_w - 1, panel_y + panel_h - 1, BG_RAIL);
        if let Some((ref msg, is_err, _)) = self.toast {
            draw_text_fit(
                &mut c,
                &fonts.body,
                panel_x + px(20.0),
                fy + px(13.0),
                panel_w - px(40.0),
                msg,
                if is_err { RED_BRIGHT } else { GREEN },
            );
        } else {
            let hint = format!(
                "{} Open/Close   |   Hover: Live Preview   |   Click/Enter: Wear   |   Esc: Cancel Preview   |   Q/E: Tabs",
                vk_name(self.open_vk())
            );
            draw_text_fit(&mut c, &fonts.small, panel_x + px(20.0), fy + px(14.0), panel_w - px(40.0), &hint, TEXT_MUTED);
        }

        // Floating Top-Right TEMPORARY PREVIEW pill (ONLY when preview is active; zero clutter otherwise!)
        if self.preview.active().is_some() {
            let pw = px(430.0);
            let ph = px(44.0);
            let px0 = w as i32 - pw - px(28.0);
            let py0 = px(28.0);
            c.fill_rounded_rect(px0, py0, px0 + pw, py0 + ph, 10.0 * s, AMBER_BG);
            draw_border(&mut c, px0, py0, px0 + pw, py0 + ph, AMBER);
            draw_text_fit(
                &mut c,
                &fonts.heading,
                px0 + px(16.0),
                py0 + px(12.0),
                pw - px(32.0),
                "TEMPORARY PREVIEW  |  Click again to wear",
                AMBER,
            );
        }

        // Floating Bottom-Right Camera Preset Bar (compact, transparent surroundings so character stays 100% clear!)
        let cam_w = px(540.0);
        let cam_h = px(46.0);
        let cam_x = (w as i32 - cam_w - px(28.0)).max(panel_x + panel_w + px(16.0));
        let cam_y = h as i32 - cam_h - px(28.0);
        if cam_x + cam_w <= w as i32 {
            c.fill_rounded_rect(cam_x, cam_y, cam_x + cam_w, cam_y + cam_h, 10.0 * s, BG_PANEL);
            draw_border(&mut c, cam_x, cam_y, cam_x + cam_w, cam_y + cam_h, BORDER);
            const PRESETS: [(CameraPreset, &str); 5] = [
                (CameraPreset::Front, "Front"),
                (CameraPreset::Side, "Side"),
                (CameraPreset::Back, "Back"),
                (CameraPreset::FullBody, "Full"),
                (CameraPreset::FaceCloseUp, "Face"),
            ];
            let mut bx = cam_x + px(10.0);
            for (preset, lbl) in PRESETS {
                let bw = px(68.0);
                let active = self.cam_preset == preset;
                c.fill_rounded_rect(bx, cam_y + px(8.0), bx + bw, cam_y + cam_h - px(8.0), 6.0 * s, if active { RED } else { BG_ELEVATED });
                draw_text_fit(&mut c, &fonts.small, bx + px(14.0), cam_y + px(11.0), bw - px(16.0), lbl, TEXT_PRI);
                self.hits.push(HitBox {
                    x0: bx,
                    y0: cam_y + px(8.0),
                    x1: bx + bw,
                    y1: cam_y + cam_h - px(8.0),
                    action: HitAction::SelectCameraPreset(preset),
                });
                bx += bw + px(6.0);
            }
            // Rotate - / + and Zoom - / +
            for (lbl, act) in [
                ("<", HitAction::CameraYaw(-22.5)),
                (">", HitAction::CameraYaw(22.5)),
                ("-", HitAction::CameraZoom(-0.15)),
                ("+", HitAction::CameraZoom(0.15)),
            ] {
                let bw = px(32.0);
                c.fill_rounded_rect(bx, cam_y + px(8.0), bx + bw, cam_y + cam_h - px(8.0), 6.0 * s, BG_ELEVATED);
                draw_text_fit(&mut c, &fonts.body, bx + px(10.0), cam_y + px(13.0), bw - px(8.0), lbl, TEXT_PRI);
                self.hits.push(HitBox {
                    x0: bx,
                    y0: cam_y + px(8.0),
                    x1: bx + bw,
                    y1: cam_y + cam_h - px(8.0),
                    action: act,
                });
                bx += bw + px(5.0);
            }
        }

        // Modal dialog for New Outfit Name / Save Character / Admin Password
        if matches!(
            self.text_target,
            TextTarget::NewOutfitName | TextTarget::SaveCharName | TextTarget::AdminPassword
        ) {
            c.fill(0, 0, w as i32, h as i32, MODAL_SCRIM);
            let mw = px(440.0);
            let mh = px(190.0);
            let mx = (w as i32 - mw) / 2;
            let my = (h as i32 - mh) / 2;
            c.fill_rounded_rect(mx, my, mx + mw, my + mh, 12.0 * s, BG_PANEL);
            draw_border(&mut c, mx, my, mx + mw, my + mh, BORDER_RED);
            let title = match self.text_target {
                TextTarget::NewOutfitName => "Save Custom Outfit",
                TextTarget::SaveCharName => "Save Character Look",
                TextTarget::AdminPassword => "Unlock Admin Mode",
                _ => "",
            };
            draw_text_fit(&mut c, &fonts.heading, mx + px(22.0), my + px(20.0), mw - px(44.0), title, TEXT_PRI);

            // Input box
            c.fill_rounded_rect(mx + px(22.0), my + px(60.0), mx + mw - px(22.0), my + px(104.0), 8.0 * s, BG_SURFACE);
            draw_border(&mut c, mx + px(22.0), my + px(60.0), mx + mw - px(22.0), my + px(104.0), BORDER_RED);
            let shown = if self.text_target == TextTarget::AdminPassword {
                format!("{}|", "*".repeat(self.text_buf.len()))
            } else {
                format!("{}|", self.text_buf)
            };
            draw_text_fit(&mut c, &fonts.body, mx + px(34.0), my + px(74.0), mw - px(68.0), &shown, TEXT_PRI);

            // Cancel + Confirm buttons
            let by = my + mh - px(56.0);
            c.fill_rounded_rect(mx + mw - px(236.0), by, mx + mw - px(134.0), by + px(36.0), 8.0 * s, BG_ELEVATED);
            draw_text_fit(&mut c, &fonts.body, mx + mw - px(208.0), by + px(9.0), px(80.0), "Cancel", TEXT_SEC);
            self.hits.push(HitBox {
                x0: mx + mw - px(236.0),
                y0: by,
                x1: mx + mw - px(134.0),
                y1: by + px(36.0),
                action: HitAction::CloseModal,
            });

            c.fill_rounded_rect(mx + mw - px(122.0), by, mx + mw - px(22.0), by + px(36.0), 8.0 * s, RED);
            draw_text_fit(&mut c, &fonts.body, mx + mw - px(96.0), by + px(9.0), px(80.0), "Save", TEXT_PRI);
            self.hits.push(HitBox {
                x0: mx + mw - px(122.0),
                y0: by,
                x1: mx + mw - px(22.0),
                y1: by + px(36.0),
                action: HitAction::SubmitModal,
            });
        }

        let buf = Arc::new(c.px);
        Layers {
            width: w,
            height: h,
            normal: Arc::clone(&buf),
            selected: buf,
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

    fn paint_wardrobe(&mut self, c: &mut Canvas, fonts: &StudioFonts, x: i32, y: i32, w: i32, h: i32, s: f32) {
        let px = |v: f32| (v * s).round() as i32;

        // Top search + filter + sort bar
        let search_w = w - px(236.0);
        let search_focused = self.text_target == TextTarget::Search;
        c.fill_rounded_rect(x, y, x + search_w, y + px(38.0), 8.0 * s, BG_SURFACE);
        draw_border(c, x, y, x + search_w, y + px(38.0), if search_focused { BORDER_RED } else { BORDER });
        let stxt = if search_focused {
            format!("{}|", self.text_buf)
        } else if self.search_query.is_empty() {
            "Search items, styles, tags...".into()
        } else {
            self.search_query.clone()
        };
        draw_text_fit(
            c,
            &fonts.body,
            x + px(14.0),
            y + px(10.0),
            search_w - px(28.0),
            &stxt,
            if self.search_query.is_empty() && !search_focused { TEXT_MUTED } else { TEXT_PRI },
        );
        self.hits.push(HitBox {
            x0: x,
            y0: y,
            x1: x + search_w,
            y1: y + px(38.0),
            action: HitAction::FocusSearch,
        });

        let fx = x + search_w + px(8.0);
        let flbl = match self.filter {
            StoreFilter::All => "Filter: All",
            StoreFilter::Featured => "Filter: Featured",
            StoreFilter::NewArrivals => "Filter: New",
            StoreFilter::Popular => "Filter: Popular",
            StoreFilter::Unowned => "Filter: Store",
        };
        c.fill_rounded_rect(fx, y, fx + px(110.0), y + px(38.0), 8.0 * s, BG_ELEVATED);
        draw_border(c, fx, y, fx + px(110.0), y + px(38.0), BORDER);
        draw_text_fit(c, &fonts.small, fx + px(12.0), y + px(12.0), px(90.0), flbl, TEXT_PRI);
        self.hits.push(HitBox { x0: fx, y0: y, x1: fx + px(110.0), y1: y + px(38.0), action: HitAction::CycleFilter });

        let sx = fx + px(118.0);
        let slbl = match self.sort {
            SortMode::Alphabetical => "Sort: A-Z",
            SortMode::PriceAsc => "Sort: Price",
            SortMode::Category => "Sort: Category",
            SortMode::Recent => "Sort: Recent",
        };
        c.fill_rounded_rect(sx, y, sx + px(110.0), y + px(38.0), 8.0 * s, BG_ELEVATED);
        draw_border(c, sx, y, sx + px(110.0), y + px(38.0), BORDER);
        draw_text_fit(c, &fonts.small, sx + px(12.0), y + px(12.0), px(90.0), slbl, TEXT_PRI);
        self.hits.push(HitBox { x0: sx, y0: y, x1: sx + px(110.0), y1: y + px(38.0), action: HitAction::CycleSort });

        // Category pill strip
        let cat_y = y + px(48.0);
        let cats: Vec<(usize, String)> = self
            .filtered_categories()
            .into_iter()
            .enumerate()
            .map(|(i, (_, cat))| (i, cat.label_for(self.state.active_character.gender()).to_string()))
            .collect();
        let mut cx_pill = x;
        for (i, label) in cats.iter().take(7) {
            let pw = (fonts.small.measure(label) + px(24.0)).clamp(px(64.0), px(130.0));
            if cx_pill + pw > x + w {
                break;
            }
            let active = self.category_idx == *i;
            c.fill_rounded_rect(cx_pill, cat_y, cx_pill + pw, cat_y + px(30.0), 6.0 * s, if active { RED } else { BG_SURFACE });
            draw_text_fit(c, &fonts.small, cx_pill + px(10.0), cat_y + px(7.0), pw - px(16.0), label, if active { TEXT_PRI } else { TEXT_SEC });
            self.hits.push(HitBox {
                x0: cx_pill,
                y0: cat_y,
                x1: cx_pill + pw,
                y1: cat_y + px(30.0),
                action: HitAction::SelectCategory(*i),
            });
            cx_pill += pw + px(6.0);
        }

        // Item list
        let list_y = cat_y + px(60.0);
        let list_h = h - px(108.0);
        let row_h = px(56.0);
        let visible = (list_h / row_h).max(1) as usize;
        let items = self.filtered_items();

        draw_text_fit(
            c,
            &fonts.small,
            x,
            cat_y + px(38.0),
            w,
            &format!("{} items available", items.len()),
            TEXT_MUTED,
        );

        let start = self.item_scroll.min(items.len().saturating_sub(1));
        for (vi, &item_id) in items.iter().skip(start).take(visible).enumerate() {
            let idx = start + vi;
            let ry = list_y + vi as i32 * row_h;
            let Some(item) = self.catalog.get(item_id).cloned() else { continue };
            let owned = self.state.owned_items.contains(&item_id);
            let equipped = self.state.active_profile().is_equipped(item_id);
            let previewing = self.preview.is_previewing_item(item_id);
            let selected = idx == self.item_cursor || self.hovered_item_id == Some(item_id);

            let bg = if previewing {
                AMBER_BG
            } else if selected {
                BG_HOVER
            } else {
                BG_SURFACE
            };
            c.fill_rounded_rect(x, ry, x + w, ry + row_h - px(6.0), 8.0 * s, bg);
            if equipped || previewing {
                draw_border(c, x, ry, x + w, ry + row_h - px(6.0), if previewing { AMBER } else { BORDER_RED });
            }

            // Item name + subtitle
            draw_text_fit(c, &fonts.body, x + px(14.0), ry + px(8.0), w - px(220.0), &item.name, TEXT_PRI);
            let cat_lbl = self.catalog.categories.iter().find(|c| c.index == item.cat).map_or("Wardrobe", |c| c.label_for(self.state.active_character.gender()));
            let sub = format!("0x{:08X}  |  {}", item.id, cat_lbl);
            draw_text_fit(c, &fonts.small, x + px(14.0), ry + px(28.0), w - px(220.0), &sub, TEXT_MUTED);

            // Status / Price badge + Action button
            let btn_w = px(110.0);
            let bx = x + w - btn_w - px(10.0);
            let (btn_lbl, btn_bg) = if equipped {
                ("Remove".to_string(), BG_ELEVATED)
            } else if previewing {
                if owned || self.state.settings.free_mode {
                    ("Confirm Wear".to_string(), RED_BRIGHT)
                } else {
                    (format!("Buy ${}", item.base_price), RED_BRIGHT)
                }
            } else if owned || self.state.settings.free_mode {
                ("Wear".to_string(), RED)
            } else {
                (format!("Buy ${}", item.base_price), RED_DIM)
            };

            c.fill_rounded_rect(bx, ry + px(10.0), bx + btn_w, ry + row_h - px(16.0), 6.0 * s, btn_bg);
            draw_text_fit(c, &fonts.small, bx + px(10.0), ry + px(15.0), btn_w - px(16.0), &btn_lbl, TEXT_PRI);

            if owned && !equipped {
                let badge_x = bx - px(80.0);
                c.fill_rounded_rect(badge_x, ry + px(13.0), badge_x + px(70.0), ry + px(37.0), 5.0 * s, GREEN_BG);
                draw_text_fit(c, &fonts.small, badge_x + px(10.0), ry + px(16.0), px(58.0), "OWNED", GREEN);
            } else if equipped {
                let badge_x = bx - px(76.0);
                c.fill_rounded_rect(badge_x, ry + px(13.0), badge_x + px(66.0), ry + px(37.0), 5.0 * s, RED_DIM);
                draw_text_fit(c, &fonts.small, badge_x + px(11.0), ry + px(16.0), px(52.0), "WORN", TEXT_PRI);
            }

            self.hits.push(HitBox {
                x0: x,
                y0: ry,
                x1: bx - px(4.0),
                y1: ry + row_h - px(6.0),
                action: HitAction::SelectItemRow(idx),
            });
            self.hits.push(HitBox {
                x0: bx,
                y0: ry + px(10.0),
                x1: bx + btn_w,
                y1: ry + row_h - px(16.0),
                action: HitAction::PrimaryItemAction(item_id),
            });
        }
    }

    fn paint_outfits(&mut self, c: &mut Canvas, fonts: &StudioFonts, x: i32, y: i32, w: i32, _h: i32, s: f32) {
        let px = |v: f32| (v * s).round() as i32;

        draw_text_fit(c, &fonts.heading, x, y + px(4.0), w - px(180.0), "Pre-Made & Custom Outfits", TEXT_PRI);
        let save_bx = x + w - px(170.0);
        c.fill_rounded_rect(save_bx, y, save_bx + px(170.0), y + px(34.0), 8.0 * s, RED);
        draw_text_fit(c, &fonts.small, save_bx + px(16.0), y + px(9.0), px(140.0), "+ Save Current Look", TEXT_PRI);
        self.hits.push(HitBox {
            x0: save_bx,
            y0: y,
            x1: save_bx + px(170.0),
            y1: y + px(34.0),
            action: HitAction::CreateCustomOutfitPrompt,
        });

        let mut cy = y + px(48.0);
        for outfit in self.catalog.premade_outfits.clone() {
            let owned = self.state.owned_outfits.contains(&outfit.id);
            c.fill_rounded_rect(x, cy, x + w, cy + px(54.0), 8.0 * s, BG_SURFACE);
            draw_border(c, x, cy, x + w, cy + px(54.0), BORDER);
            draw_text_fit(c, &fonts.body, x + px(14.0), cy + px(8.0), w - px(160.0), &outfit.name, TEXT_PRI);
            draw_text_fit(
                c,
                &fonts.small,
                x + px(14.0),
                cy + px(28.0),
                w - px(160.0),
                &format!("{} pieces  |  Pre-made collection", outfit.items.len()),
                TEXT_MUTED,
            );
            let bx = x + w - px(120.0);
            let lbl = if owned || self.state.settings.free_mode {
                "Wear Outfit".into()
            } else {
                format!("Buy ${}", outfit.price)
            };
            c.fill_rounded_rect(bx, cy + px(10.0), bx + px(108.0), cy + px(44.0), 6.0 * s, RED);
            draw_text_fit(c, &fonts.small, bx + px(12.0), cy + px(17.0), px(88.0), &lbl, TEXT_PRI);
            self.hits.push(HitBox {
                x0: bx,
                y0: cy + px(10.0),
                x1: bx + px(108.0),
                y1: cy + px(44.0),
                action: HitAction::EquipPremadeOutfit(outfit.id),
            });
            cy += px(62.0);
        }

        let customs = self.state.active_profile().custom_outfits.clone();
        if !customs.is_empty() {
            cy += px(8.0);
            draw_text_fit(c, &fonts.heading, x, cy, w, "Your Custom Outfits", TEXT_SEC);
            cy += px(28.0);
            for co in customs {
                c.fill_rounded_rect(x, cy, x + w, cy + px(48.0), 8.0 * s, BG_ELEVATED);
                draw_text_fit(c, &fonts.body, x + px(14.0), cy + px(14.0), w - px(200.0), &co.name, TEXT_PRI);
                let ex = x + w - px(180.0);
                c.fill_rounded_rect(ex, cy + px(8.0), ex + px(80.0), cy + px(40.0), 6.0 * s, RED);
                draw_text_fit(c, &fonts.small, ex + px(22.0), cy + px(16.0), px(48.0), "Wear", TEXT_PRI);
                self.hits.push(HitBox { x0: ex, y0: cy + px(8.0), x1: ex + px(80.0), y1: cy + px(40.0), action: HitAction::EquipCustomOutfit(co.id.clone()) });

                let dx = x + w - px(90.0);
                c.fill_rounded_rect(dx, cy + px(8.0), dx + px(78.0), cy + px(40.0), 6.0 * s, BG_SURFACE);
                draw_text_fit(c, &fonts.small, dx + px(16.0), cy + px(16.0), px(52.0), "Delete", TEXT_SEC);
                self.hits.push(HitBox { x0: dx, y0: cy + px(8.0), x1: dx + px(78.0), y1: cy + px(40.0), action: HitAction::DeleteCustomOutfit(co.id) });
                cy += px(56.0);
            }
        }
    }

    fn paint_sliders(&mut self, c: &mut Canvas, fonts: &StudioFonts, x: i32, y: i32, w: i32, _h: i32, s: f32) {
        let px = |v: f32| (v * s).round() as i32;

        // Sub-tabs: Body Shape (36 LIVE) vs honestly marked unsupported tabs
        const SUBS: [(SliderSubTab, &str, bool); 4] = [
            (SliderSubTab::BodyReal, "Body Shape (36)", true),
            (SliderSubTab::FaceUnsupported, "Face (Unsupported)", false),
            (SliderSubTab::HeightUnsupported, "Height (Unsupported)", false),
            (SliderSubTab::FitUnsupported, "Fit (Unsupported)", false),
        ];
        let mut sx = x;
        for (st, lbl, supported) in SUBS {
            let sw = fonts.small.measure(lbl) + px(22.0);
            let active = self.slider_subtab == st;
            let bg = if active {
                if supported { RED } else { SLATE_BG }
            } else {
                BG_SURFACE
            };
            c.fill_rounded_rect(sx, y, sx + sw, y + px(32.0), 6.0 * s, bg);
            draw_text_fit(c, &fonts.small, sx + px(10.0), y + px(8.0), sw - px(16.0), lbl, if supported || active { TEXT_PRI } else { SLATE_TXT });
            self.hits.push(HitBox { x0: sx, y0: y, x1: sx + sw, y1: y + px(32.0), action: HitAction::SelectSliderSubTab(st) });
            sx += sw + px(6.0);
        }

        if self.slider_subtab != SliderSubTab::BodyReal {
            let cy = y + px(54.0);
            c.fill_rounded_rect(x, cy, x + w, cy + px(120.0), 10.0 * s, BG_SURFACE);
            draw_border(c, x, cy, x + w, cy + px(120.0), BORDER);
            draw_text_fit(c, &fonts.heading, x + px(20.0), cy + px(20.0), w - px(40.0), "Not Supported in v0.01", AMBER);
            draw_text_fit(
                c,
                &fonts.body,
                x + px(20.0),
                cy + px(52.0),
                w - px(40.0),
                "Face bone, height, and clothes-fit sliders require an inline skeleton update hook",
                TEXT_SEC,
            );
            draw_text_fit(
                c,
                &fonts.body,
                x + px(20.0),
                cy + px(76.0),
                w - px(40.0),
                "(kSkelUpdate) not yet wired in v0.01. Use Body Shape (36 controls) for live shaping.",
                TEXT_MUTED,
            );
            return;
        }

        // Group selector pills for the 36 proven BodyShape controls (6 groups x 6 sliders)
        let gy = y + px(44.0);
        let mut gx = x;
        for (gi, gname) in BODY_GROUPS.iter().enumerate() {
            let gw = fonts.small.measure(gname) + px(20.0);
            let active = self.body_group == gi;
            c.fill_rounded_rect(gx, gy, gx + gw, gy + px(28.0), 6.0 * s, if active { RED_DIM } else { BG_ELEVATED });
            if active {
                draw_border(c, gx, gy, gx + gw, gy + px(28.0), BORDER_RED);
            }
            draw_text_fit(c, &fonts.small, gx + px(10.0), gy + px(6.0), gw - px(14.0), gname, TEXT_PRI);
            self.hits.push(HitBox { x0: gx, y0: gy, x1: gx + gw, y1: gy + px(28.0), action: HitAction::SelectBodyGroup(gi) });
            gx += gw + px(6.0);
        }

        // Reset button
        let rbx = x + w - px(104.0);
        c.fill_rounded_rect(rbx, gy, rbx + px(104.0), gy + px(28.0), 6.0 * s, BG_ELEVATED);
        draw_border(c, rbx, gy, rbx + px(104.0), gy + px(28.0), BORDER);
        draw_text_fit(c, &fonts.small, rbx + px(18.0), gy + px(6.0), px(80.0), "Reset All", TEXT_SEC);
        self.hits.push(HitBox { x0: rbx, y0: gy, x1: rbx + px(104.0), y1: gy + px(28.0), action: HitAction::ResetBodySliders });

        // 6 live sliders in the active group
        let mut sy = gy + px(46.0);
        for (idx, &(label, grp)) in BODY_CONTROLS.iter().enumerate() {
            if grp != self.body_group {
                continue;
            }
            let val = self.body_sliders[idx];
            let norm = ((val + 0.5) / 2.0).clamp(0.0, 1.0);
            c.fill_rounded_rect(x, sy, x + w, sy + px(58.0), 8.0 * s, BG_SURFACE);
            draw_text_fit(c, &fonts.body, x + px(14.0), sy + px(8.0), px(260.0), label, TEXT_PRI);
            let vtxt = format!("{:+.0}%", val * 100.0);
            draw_text_fit(c, &fonts.small, x + w - px(70.0), sy + px(9.0), px(60.0), &vtxt, RED_BRIGHT);

            // Track
            let tx0 = x + px(16.0);
            let tx1 = x + w - px(16.0);
            let ty = sy + px(38.0);
            c.fill_rounded_rect(tx0, ty - px(3.0), tx1, ty + px(3.0), 3.0 * s, BG_ELEVATED);
            let fill_x = tx0 + ((tx1 - tx0) as f32 * norm) as i32;
            c.fill_rounded_rect(tx0, ty - px(3.0), fill_x.max(tx0 + 2), ty + px(3.0), 3.0 * s, RED);
            // Knob
            c.fill_rounded_rect(fill_x - px(7.0), ty - px(7.0), fill_x + px(7.0), ty + px(7.0), 7.0 * s, TEXT_PRI);

            self.hits.push(HitBox {
                x0: tx0 - px(6.0),
                y0: sy + px(22.0),
                x1: tx1 + px(6.0),
                y1: sy + px(54.0),
                action: HitAction::DragSlider { idx, x0: tx0, x1: tx1 },
            });
            sy += px(68.0);
        }
    }

    fn paint_saved_characters(&mut self, c: &mut Canvas, fonts: &StudioFonts, x: i32, y: i32, w: i32, _h: i32, s: f32) {
        let px = |v: f32| (v * s).round() as i32;
        draw_text_fit(c, &fonts.heading, x, y + px(4.0), w - px(190.0), "Saved Character Looks", TEXT_PRI);
        let bx = x + w - px(180.0);
        c.fill_rounded_rect(bx, y, bx + px(180.0), y + px(34.0), 8.0 * s, RED);
        draw_text_fit(c, &fonts.small, bx + px(18.0), y + px(9.0), px(150.0), "+ Save Current Character", TEXT_PRI);
        self.hits.push(HitBox { x0: bx, y0: y, x1: bx + px(180.0), y1: y + px(34.0), action: HitAction::SaveCharPrompt });

        let mut cy = y + px(52.0);
        let saved = self.state.active_profile().saved_appearances.clone();
        if saved.is_empty() {
            c.fill_rounded_rect(x, cy, x + w, cy + px(84.0), 8.0 * s, BG_SURFACE);
            draw_text_fit(c, &fonts.body, x + px(18.0), cy + px(28.0), w - px(36.0), "No saved looks yet. Click '+ Save Current Character' to snapshot your look & sliders.", TEXT_MUTED);
        } else {
            for sc in saved {
                c.fill_rounded_rect(x, cy, x + w, cy + px(54.0), 8.0 * s, BG_SURFACE);
                draw_text_fit(c, &fonts.body, x + px(14.0), cy + px(10.0), w - px(200.0), &sc.name, TEXT_PRI);
                draw_text_fit(c, &fonts.small, x + px(14.0), cy + px(30.0), w - px(200.0), &format!("{} equipped items  |  {} sliders", sc.equipped.len(), sc.body_sliders.len()), TEXT_MUTED);

                let lx = x + w - px(176.0);
                c.fill_rounded_rect(lx, cy + px(10.0), lx + px(78.0), cy + px(44.0), 6.0 * s, RED);
                draw_text_fit(c, &fonts.small, lx + px(22.0), cy + px(19.0), px(46.0), "Load", TEXT_PRI);
                self.hits.push(HitBox { x0: lx, y0: cy + px(10.0), x1: lx + px(78.0), y1: cy + px(44.0), action: HitAction::LoadSavedChar(sc.id.clone()) });

                let dx = x + w - px(88.0);
                c.fill_rounded_rect(dx, cy + px(10.0), dx + px(76.0), cy + px(44.0), 6.0 * s, BG_ELEVATED);
                draw_text_fit(c, &fonts.small, dx + px(16.0), cy + px(19.0), px(50.0), "Delete", TEXT_SEC);
                self.hits.push(HitBox { x0: dx, y0: cy + px(10.0), x1: dx + px(76.0), y1: cy + px(44.0), action: HitAction::DeleteSavedChar(sc.id) });
                cy += px(62.0);
            }
        }
    }

    fn paint_settings(&mut self, c: &mut Canvas, fonts: &StudioFonts, x: i32, y: i32, w: i32, _h: i32, s: f32) {
        let px = |v: f32| (v * s).round() as i32;
        draw_text_fit(c, &fonts.heading, x, y + px(4.0), w, "Settings & Coexistence", TEXT_PRI);

        let rows: [(&str, String, HitAction); 4] = [
            (
                "Preview while browsing",
                if self.state.settings.preview_while_browsing { "ON - live preview, 2nd click wears".into() } else { "OFF".into() },
                HitAction::TogglePreviewWhileBrowsing,
            ),
            (
                "Economy Mode",
                if self.state.settings.free_mode { "Free Mode (no cost)".into() } else { format!("Wallet (${})", format_num(self.state.wallet_balance)) },
                HitAction::ToggleFreeMode,
            ),
            (
                "Open / Close Hotkey",
                if self.rebinding_open_key { "Press any key...".into() } else { format!("{} (click to rebind)", vk_name(self.open_vk())) },
                HitAction::StartRebindOpenKey,
            ),
            (
                "Admin Mode",
                if self.state.admin.unlocked { "Unlocked".into() } else { "Locked (click to unlock)".into() },
                HitAction::OpenAdminPrompt,
            ),
        ];

        let mut cy = y + px(42.0);
        for (lbl, val, act) in rows {
            c.fill_rounded_rect(x, cy, x + w, cy + px(54.0), 8.0 * s, BG_SURFACE);
            draw_border(c, x, cy, x + w, cy + px(54.0), BORDER);
            draw_text_fit(c, &fonts.body, x + px(16.0), cy + px(16.0), px(240.0), lbl, TEXT_PRI);
            draw_text_fit(c, &fonts.small, x + px(260.0), cy + px(18.0), w - px(280.0), &val, RED_BRIGHT);
            self.hits.push(HitBox { x0: x, y0: cy, x1: x + w, y1: cy + px(54.0), action: act });
            cy += px(64.0);
        }

        // Coexistence & diagnostics summary card
        cy += px(10.0);
        c.fill_rounded_rect(x, cy, x + w, cy + px(136.0), 10.0 * s, BG_SURFACE);
        draw_border(c, x, cy, x + w, cy + px(136.0), BORDER);
        draw_text_fit(c, &fonts.heading, x + px(16.0), cy + px(14.0), w - px(32.0), "Runtime & viseSOR Coexistence", TEXT_PRI);
        draw_text_fit(c, &fonts.small, x + px(16.0), cy + px(44.0), w - px(32.0), "DLL: bodySOR.dll  |  Mutex: Local\\bodySOR-running-{pid}  |  Window: bodySOROverlay", TEXT_SEC);
        draw_text_fit(c, &fonts.small, x + px(16.0), cy + px(66.0), w - px(32.0), "Script-Thread Hook: Chained PLAYER_PED_ID (serialized via Local\\SOR-scriptthread-hook-{pid})", TEXT_SEC);
        draw_text_fit(c, &fonts.small, x + px(16.0), cy + px(88.0), w - px(32.0), &format!("Streamed MetaPed assets cleanly released: {}  |  Live worn pieces: {}", self.assets_released, self.live_worn_count), TEXT_MUTED);
        draw_text_fit(c, &fonts.small, x + px(16.0), cy + px(110.0), w - px(32.0), &format!("State file: {}", self.state_path.display()), TEXT_MUTED);
    }
}



fn draw_border(c: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, col: Colour) {
    c.fill(x0, y0, x1, y0 + 1, col);
    c.fill(x0, y1 - 1, x1, y1, col);
    c.fill(x0, y0, x0 + 1, y1, col);
    c.fill(x1 - 1, y0, x1, y1, col);
}

fn draw_text_fit(c: &mut Canvas, atlas: &Atlas, x: i32, y: i32, max_w: i32, text: &str, col: Colour) {
    if max_w <= 8 || text.is_empty() {
        return;
    }
    if atlas.measure(text) <= max_w {
        c.text(atlas, x, y + (atlas.ascent * 4 / 5), text, col);
        return;
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut cand = out.clone();
        cand.push(ch);
        cand.push_str("...");
        if atlas.measure(&cand) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push_str("...");
    c.text(atlas, x, y + (atlas.ascent * 4 / 5), &out, col);
}

fn format_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn vk_name(vk: u8) -> String {
    match vk {
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x2D => "Insert".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        b'A'..=b'Z' | b'0'..=b'9' => (vk as char).to_string(),
        _ => format!("VK_{vk:#04X}"),
    }
}

fn default_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("bodySOR");
    }
    std::env::temp_dir().join("bodySOR")
}

fn find_visesor_settings() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let candidates = [
        PathBuf::from(&local).join("victory").join("CptnTrainer").join("viseSOR-Setting.toml"),
        PathBuf::from(&local).join("viseSOR").join("viseSOR-Setting.toml"),
    ];
    candidates.into_iter().find(|p| p.exists())
}
