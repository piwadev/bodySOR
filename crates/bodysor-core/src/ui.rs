//! Interactive UI controller for bodySOR: 11 main categories + Admin,
//! search/filter/sort, purchase confirmation modal, camera preset bar,
//! and "Preview while browsing" integration.

use crate::admin;
use crate::catalog::{Catalog, Gender, SectionKind};
use crate::economy::{self, add_wallet_funds};
use crate::preview::{PreviewAction, PreviewController, PreviewTarget};
use crate::sliders::{BodyGroup, FaceSection, BODY_CONTROLS, FACE_CONTROLS, FIT_CONTROLS};
use crate::state::{BodySorState, CharacterId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Overview,
    Wardrobe,
    Store,
    Outfits,
    Body,
    Hairstyles,
    Makeup,
    FaceDetails,
    Accessories,
    SavedCharacters,
    Settings,
    Admin,
}

impl MainTab {
    pub const ALL: [MainTab; 12] = [
        MainTab::Overview,
        MainTab::Wardrobe,
        MainTab::Store,
        MainTab::Outfits,
        MainTab::Body,
        MainTab::Hairstyles,
        MainTab::Makeup,
        MainTab::FaceDetails,
        MainTab::Accessories,
        MainTab::SavedCharacters,
        MainTab::Settings,
        MainTab::Admin,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MainTab::Overview => "Overview",
            MainTab::Wardrobe => "Wardrobe",
            MainTab::Store => "Clothing Store",
            MainTab::Outfits => "Outfits",
            MainTab::Body => "Body Studio",
            MainTab::Hairstyles => "Hairstyles",
            MainTab::Makeup => "Makeup",
            MainTab::FaceDetails => "Face & Details",
            MainTab::Accessories => "Accessories",
            MainTab::SavedCharacters => "Saved Characters",
            MainTab::Settings => "Settings",
            MainTab::Admin => "Admin",
        }
    }

    pub fn icon_code(self) -> &'static str {
        match self {
            MainTab::Overview => "OV",
            MainTab::Wardrobe => "WD",
            MainTab::Store => "ST",
            MainTab::Outfits => "OF",
            MainTab::Body => "BD",
            MainTab::Hairstyles => "HR",
            MainTab::Makeup => "MK",
            MainTab::FaceDetails => "FC",
            MainTab::Accessories => "AC",
            MainTab::SavedCharacters => "SV",
            MainTab::Settings => "CF",
            MainTab::Admin => "AD",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Recent,
    Alphabetical,
    Category,
    PriceAsc,
}

impl SortMode {
    pub fn label(self) -> &'static str {
        match self {
            SortMode::Recent => "Recent",
            SortMode::Alphabetical => "A-Z",
            SortMode::Category => "Category",
            SortMode::PriceAsc => "Price",
        }
    }
    pub fn next(self) -> Self {
        match self {
            SortMode::Recent => SortMode::Alphabetical,
            SortMode::Alphabetical => SortMode::Category,
            SortMode::Category => SortMode::PriceAsc,
            SortMode::PriceAsc => SortMode::Recent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreFilter {
    All,
    Featured,
    NewArrivals,
    Popular,
    Unowned,
}

impl StoreFilter {
    pub fn label(self) -> &'static str {
        match self {
            StoreFilter::All => "All",
            StoreFilter::Featured => "Featured",
            StoreFilter::NewArrivals => "New",
            StoreFilter::Popular => "Popular",
            StoreFilter::Unowned => "Unowned",
        }
    }
    pub fn next(self) -> Self {
        match self {
            StoreFilter::All => StoreFilter::Featured,
            StoreFilter::Featured => StoreFilter::NewArrivals,
            StoreFilter::NewArrivals => StoreFilter::Popular,
            StoreFilter::Popular => StoreFilter::Unowned,
            StoreFilter::Unowned => StoreFilter::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraFocus {
    #[default]
    Auto,
    FullBody,
    Head,
    Face,
    Torso,
    Hands,
    Legs,
    Feet,
}

impl CameraFocus {
    /// Maps a catalog category key to its natural camera focus point.
    pub fn for_category_key(key: &str) -> Self {
        match key {
            "Hats & Caps"
            | "Helmets"
            | "Hairstyles"
            | "Hair Color"
            | "Headphones & Earbuds" => Self::Head,

            "Masks"
            | "Glasses"
            | "Facial Hair"
            | "Facial Hair & Brow Color"
            | "Eyebrows"
            | "Makeup"
            | "Piercings & Earrings"
            | "Grills" => Self::Face,

            "T-Shirts & Tops"
            | "Shirts"
            | "Sweatshirts"
            | "Hoodies"
            | "Jackets & Coats"
            | "Vests & Gilets"
            | "Bras & Bikini Tops"
            | "Necklaces & Chains"
            | "Bags"
            | "Body Armor"
            | "Chest Hair" => Self::Torso,

            "Watches" | "Bracelets" | "Rings" | "Gloves" | "Nails" => Self::Hands,

            "Pants"
            | "Shorts"
            | "Skirts"
            | "Bikini Bottoms & Leggings"
            | "Leggings" => Self::Legs,

            "Shoes" | "Socks" => Self::Feet,

            _ => Self::FullBody,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto | Self::FullBody => "Full",
            Self::Head => "Head",
            Self::Face => "Face",
            Self::Torso => "Torso",
            Self::Hands => "Hands",
            Self::Legs => "Legs",
            Self::Feet => "Feet",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraPreset {
    Front,
    Side,
    Back,
    FullBody,
    FaceCloseUp,
}

impl CameraPreset {
    pub const ALL: [CameraPreset; 5] = [
        CameraPreset::Front,
        CameraPreset::Side,
        CameraPreset::Back,
        CameraPreset::FullBody,
        CameraPreset::FaceCloseUp,
    ];
    pub fn label(self) -> &'static str {
        match self {
            CameraPreset::Front => "Front",
            CameraPreset::Side => "Side",
            CameraPreset::Back => "Back",
            CameraPreset::FullBody => "Full Body",
            CameraPreset::FaceCloseUp => "Face",
        }
    }
}

#[derive(Debug, Clone)]
pub enum ConfirmModal {
    BuyItem { item_id: u32, name: String, price: u64 },
    BuyOutfit { outfit_id: String, name: String, price: u64, pieces: usize },
}

#[derive(Debug, Clone)]
pub enum GameCommand {
    ApplyWornLook,
    ApplyTemporaryPreview(Vec<u32>),
    RestoreWornLook,
    ApplyBodyAndFace,
    SetCamera { preset: CameraPreset, yaw_deg: f32, zoom: f32, enabled: bool },
    SaveState,
}

pub struct UiApp {
    pub open: bool,
    pub tab: MainTab,
    pub selected_index: usize,
    pub scroll_offset: usize,
    pub selected_category: Option<u16>,
    pub search_query: String,
    pub sort_mode: SortMode,
    pub store_filter: StoreFilter,
    pub body_group: BodyGroup,
    pub face_section: FaceSection,
    pub face_subtab_items: bool, // false = 30 bone sliders, true = tattoos/piercings/grillz
    pub outfits_subtab_custom: bool, // false = pre-made, true = custom
    pub camera_preset: CameraPreset,
    pub camera_yaw_deg: f32,
    pub camera_zoom: f32,
    pub modal: Option<ConfirmModal>,
    pub toast: Option<(String, u64)>,
    pub preview: PreviewController,
    pub pending_commands: Vec<GameCommand>,
    pub dirty: bool,
}

impl Default for UiApp {
    fn default() -> Self {
        Self::new()
    }
}

impl UiApp {
    pub fn new() -> Self {
        Self {
            open: false,
            tab: MainTab::Overview,
            selected_index: 0,
            scroll_offset: 0,
            selected_category: None,
            search_query: String::new(),
            sort_mode: SortMode::Recent,
            store_filter: StoreFilter::All,
            body_group: BodyGroup::Chest,
            face_section: FaceSection::Head,
            face_subtab_items: false,
            outfits_subtab_custom: false,
            camera_preset: CameraPreset::FullBody,
            camera_yaw_deg: 0.0,
            camera_zoom: 1.0,
            modal: None,
            toast: None,
            preview: PreviewController::new(),
            pending_commands: Vec::new(),
            dirty: true,
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, now_ms: u64) {
        self.toast = Some((msg.into(), now_ms + 3200));
        self.dirty = true;
    }

    pub fn toggle_open(&mut self, state: &BodySorState, now_ms: u64) {
        self.open = !self.open;
        if !self.open {
            if let PreviewAction::RestoreWorn = self.preview.cancel() {
                self.pending_commands.push(GameCommand::RestoreWornLook);
            }
            self.modal = None;
            self.pending_commands.push(GameCommand::SetCamera {
                preset: self.camera_preset,
                yaw_deg: self.camera_yaw_deg,
                zoom: self.camera_zoom,
                enabled: false,
            });
        } else {
            self.pending_commands.push(GameCommand::SetCamera {
                preset: self.camera_preset,
                yaw_deg: self.camera_yaw_deg,
                zoom: self.camera_zoom,
                enabled: state.settings.preview_camera,
            });
            if let Some(ref warn) = state.load_warning {
                self.set_toast(warn.clone(), now_ms);
            }
        }
        self.dirty = true;
    }

    pub fn switch_tab(&mut self, next: MainTab) {
        if self.tab != next {
            if let PreviewAction::RestoreWorn = self.preview.cancel() {
                self.pending_commands.push(GameCommand::RestoreWornLook);
            }
            self.tab = next;
            self.selected_index = 0;
            self.scroll_offset = 0;
            self.selected_category = None;
            self.modal = None;
            // Smart camera framing per category
            self.camera_preset = match next {
                MainTab::Hairstyles | MainTab::Makeup | MainTab::FaceDetails => CameraPreset::FaceCloseUp,
                _ => CameraPreset::FullBody,
            };
            self.dirty = true;
        }
    }

    pub fn set_camera_preset(&mut self, preset: CameraPreset, state: &BodySorState) {
        self.camera_preset = preset;
        self.camera_yaw_deg = match preset {
            CameraPreset::Front | CameraPreset::FullBody | CameraPreset::FaceCloseUp => 0.0,
            CameraPreset::Side => 90.0,
            CameraPreset::Back => 180.0,
        };
        self.pending_commands.push(GameCommand::SetCamera {
            preset,
            yaw_deg: self.camera_yaw_deg,
            zoom: self.camera_zoom,
            enabled: self.open && state.settings.preview_camera,
        });
        self.dirty = true;
    }

    pub fn rotate_camera(&mut self, delta_deg: f32, state: &BodySorState) {
        self.camera_yaw_deg = (self.camera_yaw_deg + delta_deg).rem_euclid(360.0);
        self.pending_commands.push(GameCommand::SetCamera {
            preset: self.camera_preset,
            yaw_deg: self.camera_yaw_deg,
            zoom: self.camera_zoom,
            enabled: self.open && state.settings.preview_camera,
        });
        self.dirty = true;
    }

    pub fn zoom_camera(&mut self, delta: f32, state: &BodySorState) {
        self.camera_zoom = (self.camera_zoom + delta).clamp(0.45, 2.2);
        self.pending_commands.push(GameCommand::SetCamera {
            preset: self.camera_preset,
            yaw_deg: self.camera_yaw_deg,
            zoom: self.camera_zoom,
            enabled: self.open && state.settings.preview_camera,
        });
        self.dirty = true;
    }

    /// Filtered item list for Wardrobe, Store, Hairstyles, Makeup, Face & Details (items), Accessories.
    pub fn visible_items(&self, state: &BodySorState, catalog: &Catalog) -> Vec<u32> {
        let gender = state.active_character.gender();
        let q = self.search_query.to_lowercase();
        let mut ids: Vec<u32> = match self.tab {
            MainTab::Wardrobe => catalog
                .items
                .iter()
                .filter(|it| it.enabled && state.owned_items.contains(&it.id) && it.gender.matches(gender))
                .filter(|it| self.selected_category.map(|c| it.cat == c).unwrap_or(true))
                .filter(|it| q.is_empty() || it.display_name().to_lowercase().contains(&q))
                .map(|it| it.id)
                .collect(),
            MainTab::Store => catalog
                .items
                .iter()
                .filter(|it| it.enabled && it.gender.matches(gender))
                .filter(|it| self.selected_category.map(|c| it.cat == c).unwrap_or(true))
                .filter(|it| match self.store_filter {
                    StoreFilter::All => true,
                    StoreFilter::Featured => it.featured,
                    StoreFilter::NewArrivals => it.new_arrival,
                    StoreFilter::Popular => it.popular,
                    StoreFilter::Unowned => !state.owned_items.contains(&it.id),
                })
                .filter(|it| q.is_empty() || it.display_name().to_lowercase().contains(&q))
                .map(|it| it.id)
                .collect(),
            MainTab::Hairstyles => self.filter_section(catalog, SectionKind::Hairstyles, gender, &q),
            MainTab::Makeup => self.filter_section(catalog, SectionKind::Makeup, gender, &q),
            MainTab::FaceDetails if self.face_subtab_items => {
                self.filter_section(catalog, SectionKind::FaceDetails, gender, &q)
            }
            MainTab::Accessories => self.filter_section(catalog, SectionKind::Accessories, gender, &q),
            _ => Vec::new(),
        };

        match self.sort_mode {
            SortMode::Recent => {
                if self.tab == MainTab::Wardrobe {
                    ids.sort_by_key(|id| {
                        let pos = state.acquired_order.iter().position(|x| x == id).unwrap_or(0);
                        std::cmp::Reverse(pos)
                    });
                }
            }
            SortMode::Alphabetical => {
                ids.sort_by(|a, b| {
                    let na = catalog.get(*a).map(|i| i.name.as_str()).unwrap_or("");
                    let nb = catalog.get(*b).map(|i| i.name.as_str()).unwrap_or("");
                    na.cmp(nb)
                });
            }
            SortMode::Category => {
                ids.sort_by_key(|id| catalog.get(*id).map(|i| (i.cat, i.id)).unwrap_or((999, *id)));
            }
            SortMode::PriceAsc => {
                ids.sort_by_key(|id| catalog.get(*id).map(|i| (i.base_price, i.id)).unwrap_or((0, *id)));
            }
        }
        ids
    }

    fn filter_section(&self, catalog: &Catalog, sec: SectionKind, gender: Gender, q: &str) -> Vec<u32> {
        catalog
            .items
            .iter()
            .filter(|it| it.enabled && catalog.section_of(it) == sec && it.gender.matches(gender))
            .filter(|it| self.selected_category.map(|c| it.cat == c).unwrap_or(true))
            .filter(|it| q.is_empty() || it.display_name().to_lowercase().contains(q))
            .map(|it| it.id)
            .collect()
    }

    /// Move focus/selection and feed "Preview while browsing" (debounced).
    pub fn move_selection(&mut self, delta: isize, state: &BodySorState, catalog: &Catalog, now_ms: u64) {
        let len = self.current_list_len(state, catalog);
        if len == 0 {
            return;
        }
        let next = (self.selected_index as isize + delta).clamp(0, (len - 1) as isize) as usize;
        self.set_selection(next, state, catalog, now_ms);
    }

    pub fn set_selection(&mut self, idx: usize, state: &BodySorState, catalog: &Catalog, now_ms: u64) {
        let len = self.current_list_len(state, catalog);
        if len == 0 {
            self.selected_index = 0;
            return;
        }
        self.selected_index = idx.min(len - 1);
        if self.selected_index < self.scroll_offset {
            self.scroll_offset = self.selected_index;
        } else if self.selected_index >= self.scroll_offset + 10 {
            self.scroll_offset = self.selected_index - 9;
        }

        // Feed "Preview while browsing" when browsing items or outfits
        if state.settings.preview_while_browsing {
            if let Some(target) = self.focused_preview_target(state, catalog) {
                match self.preview.on_focus(true, target, now_ms) {
                    PreviewAction::ApplyTemporary(t) => {
                        self.pending_commands.push(GameCommand::ApplyTemporaryPreview(t.items));
                    }
                    PreviewAction::RestoreWorn => {
                        self.pending_commands.push(GameCommand::RestoreWornLook);
                    }
                    PreviewAction::None => {}
                }
            }
        }
        self.dirty = true;
    }

    fn focused_preview_target(&self, state: &BodySorState, catalog: &Catalog) -> Option<PreviewTarget> {
        match self.tab {
            MainTab::Wardrobe
            | MainTab::Store
            | MainTab::Hairstyles
            | MainTab::Makeup
            | MainTab::Accessories => {
                let items = self.visible_items(state, catalog);
                let &id = items.get(self.selected_index)?;
                let label = catalog.get(id).map(|i| i.display_name()).unwrap_or_default();
                Some(PreviewTarget { items: vec![id], label })
            }
            MainTab::FaceDetails if self.face_subtab_items => {
                let items = self.visible_items(state, catalog);
                let &id = items.get(self.selected_index)?;
                let label = catalog.get(id).map(|i| i.display_name()).unwrap_or_default();
                Some(PreviewTarget { items: vec![id], label })
            }
            MainTab::Outfits => {
                if self.outfits_subtab_custom {
                    let o = state.active_profile().custom_outfits.get(self.selected_index)?;
                    Some(PreviewTarget { items: o.items.clone(), label: o.name.clone() })
                } else {
                    let gender = state.active_character.gender();
                    let list: Vec<_> = catalog
                        .premade_outfits
                        .iter()
                        .filter(|o| o.enabled && o.gender.matches(gender))
                        .collect();
                    let o = list.get(self.selected_index)?;
                    Some(PreviewTarget { items: o.items.clone(), label: o.name.clone() })
                }
            }
            _ => None,
        }
    }

    pub fn tick(&mut self, state: &BodySorState, now_ms: u64) {
        if let Some((_, exp)) = self.toast {
            if now_ms >= exp {
                self.toast = None;
                self.dirty = true;
            }
        }
        match self.preview.tick(state.settings.preview_while_browsing, now_ms) {
            PreviewAction::ApplyTemporary(t) => {
                self.pending_commands.push(GameCommand::ApplyTemporaryPreview(t.items));
                self.dirty = true;
            }
            PreviewAction::RestoreWorn => {
                self.pending_commands.push(GameCommand::RestoreWornLook);
                self.dirty = true;
            }
            PreviewAction::None => {}
        }
    }

    pub fn current_list_len(&self, state: &BodySorState, catalog: &Catalog) -> usize {
        match self.tab {
            MainTab::Overview => 5,
            MainTab::Wardrobe
            | MainTab::Store
            | MainTab::Hairstyles
            | MainTab::Makeup
            | MainTab::Accessories => self.visible_items(state, catalog).len(),
            MainTab::FaceDetails => {
                if self.face_subtab_items {
                    self.visible_items(state, catalog).len()
                } else {
                    FACE_CONTROLS.iter().filter(|c| c.section == self.face_section).count()
                }
            }
            MainTab::Outfits => {
                if self.outfits_subtab_custom {
                    state.active_profile().custom_outfits.len() + 1
                } else {
                    let g = state.active_character.gender();
                    catalog.premade_outfits.iter().filter(|o| o.enabled && o.gender.matches(g)).count()
                }
            }
            MainTab::Body => {
                BODY_CONTROLS.iter().filter(|c| c.group == self.body_group).count() + 1 + FIT_CONTROLS.len()
            }
            MainTab::SavedCharacters => state.active_profile().saved_appearances.len() + 1,
            MainTab::Settings => 7,
            MainTab::Admin => 6,
        }
    }

    /// Confirm / Enter / Click on the currently focused item.
    pub fn confirm(&mut self, state: &mut BodySorState, catalog: &mut Catalog, now_ms: u64) {
        // Handle modal confirmation first
        if let Some(modal) = self.modal.take() {
            match modal {
                ConfirmModal::BuyItem { item_id, name, .. } => {
                    match economy::purchase_item(state, catalog, item_id) {
                        Ok(rec) => {
                            let _ = state.equip_item(catalog, item_id);
                            self.preview.commit();
                            self.pending_commands.push(GameCommand::ApplyWornLook);
                            self.pending_commands.push(GameCommand::SaveState);
                            self.set_toast(format!("Purchased & equipped {} (-${})", name, rec.charged), now_ms);
                        }
                        Err(e) => self.set_toast(e.message(), now_ms),
                    }
                }
                ConfirmModal::BuyOutfit { outfit_id, name, .. } => {
                    match economy::purchase_outfit(state, catalog, &outfit_id) {
                        Ok(rec) => {
                            if let Some(o) = catalog.outfit_by_id(&outfit_id) {
                                let items = o.items.clone();
                                state.apply_outfit_items(catalog, &items);
                            }
                            self.preview.commit();
                            self.pending_commands.push(GameCommand::ApplyWornLook);
                            self.pending_commands.push(GameCommand::SaveState);
                            self.set_toast(format!("Unlocked outfit {} (-${})", name, rec.charged), now_ms);
                        }
                        Err(e) => self.set_toast(e.message(), now_ms),
                    }
                }
            }
            self.dirty = true;
            return;
        }

        match self.tab {
            MainTab::Wardrobe => {
                let items = self.visible_items(state, catalog);
                if let Some(&id) = items.get(self.selected_index) {
                    if state.active_profile().is_equipped(id) {
                        state.unequip_item(catalog, id);
                        self.set_toast("Unequipped item", now_ms);
                    } else if state.equip_item(catalog, id).is_ok() {
                        self.set_toast("Equipped item", now_ms);
                    }
                    self.preview.commit();
                    self.pending_commands.push(GameCommand::ApplyWornLook);
                    self.pending_commands.push(GameCommand::SaveState);
                }
            }
            MainTab::Store
            | MainTab::Hairstyles
            | MainTab::Makeup
            | MainTab::Accessories
            | MainTab::FaceDetails
                if self.tab != MainTab::FaceDetails || self.face_subtab_items =>
            {
                let items = self.visible_items(state, catalog);
                if let Some(&id) = items.get(self.selected_index) {
                    if state.owned_items.contains(&id) {
                        let _ = state.equip_item(catalog, id);
                        self.preview.commit();
                        self.pending_commands.push(GameCommand::ApplyWornLook);
                        self.pending_commands.push(GameCommand::SaveState);
                        self.set_toast("Equipped owned item", now_ms);
                    } else if let Some(it) = catalog.get(id) {
                        let price = if state.settings.free_mode { 0 } else { it.base_price as u64 };
                        self.modal = Some(ConfirmModal::BuyItem {
                            item_id: id,
                            name: it.display_name(),
                            price,
                        });
                    }
                }
            }
            MainTab::Outfits => {
                if self.outfits_subtab_custom {
                    if self.selected_index == 0 {
                        let worn = state.active_profile().all_worn_items();
                        let n = state.active_profile().custom_outfits.len() + 1;
                        state.create_custom_outfit(format!("Custom Outfit #{n}"), worn, now_ms);
                        self.pending_commands.push(GameCommand::SaveState);
                        self.set_toast(format!("Saved Custom Outfit #{n}"), now_ms);
                    } else if let Some(o) = state.active_profile().custom_outfits.get(self.selected_index - 1).cloned() {
                        state.apply_outfit_items(catalog, &o.items);
                        self.preview.commit();
                        self.pending_commands.push(GameCommand::ApplyWornLook);
                        self.pending_commands.push(GameCommand::SaveState);
                        self.set_toast(format!("Applied {}", o.name), now_ms);
                    }
                } else {
                    let g = state.active_character.gender();
                    let list: Vec<_> = catalog
                        .premade_outfits
                        .iter()
                        .filter(|o| o.enabled && o.gender.matches(g))
                        .cloned()
                        .collect();
                    if let Some(o) = list.get(self.selected_index) {
                        if state.owned_outfits.contains(&o.id) {
                            state.apply_outfit_items(catalog, &o.items);
                            self.preview.commit();
                            self.pending_commands.push(GameCommand::ApplyWornLook);
                            self.pending_commands.push(GameCommand::SaveState);
                            self.set_toast(format!("Applied {}", o.name), now_ms);
                        } else {
                            let price = if state.settings.free_mode { 0 } else { o.price as u64 };
                            self.modal = Some(ConfirmModal::BuyOutfit {
                                outfit_id: o.id.clone(),
                                name: o.name.clone(),
                                price,
                                pieces: o.items.len(),
                            });
                        }
                    }
                }
            }
            MainTab::SavedCharacters => {
                if self.selected_index == 0 {
                    let n = state.active_profile().saved_appearances.len() + 1;
                    let who = state.active_character.display_name().to_string();
                    state.save_appearance(format!("{who} Look #{n}"), now_ms);
                    self.pending_commands.push(GameCommand::SaveState);
                    self.set_toast(format!("Saved {who} Look #{n}"), now_ms);
                } else if let Some(s) = state.active_profile().saved_appearances.get(self.selected_index - 1).cloned() {
                    state.load_appearance(&s.id);
                    self.pending_commands.push(GameCommand::ApplyWornLook);
                    self.pending_commands.push(GameCommand::ApplyBodyAndFace);
                    self.pending_commands.push(GameCommand::SaveState);
                    self.set_toast(format!("Loaded {}", s.name), now_ms);
                }
            }
            MainTab::Settings => {
                match self.selected_index {
                    0 => {
                        state.settings.preview_while_browsing = !state.settings.preview_while_browsing;
                        if !state.settings.preview_while_browsing {
                            if let PreviewAction::RestoreWorn = self.preview.cancel() {
                                self.pending_commands.push(GameCommand::RestoreWornLook);
                            }
                        }
                        self.pending_commands.push(GameCommand::SaveState);
                        self.set_toast(
                            format!("Preview while browsing: {}", if state.settings.preview_while_browsing { "ON" } else { "OFF" }),
                            now_ms,
                        );
                    }
                    1 => {
                        state.settings.auto_apply_on_enter = !state.settings.auto_apply_on_enter;
                        self.pending_commands.push(GameCommand::SaveState);
                    }
                    2 => {
                        state.settings.free_mode = !state.settings.free_mode;
                        self.pending_commands.push(GameCommand::SaveState);
                    }
                    3 => {
                        state.settings.preview_camera = !state.settings.preview_camera;
                        self.pending_commands.push(GameCommand::SaveState);
                    }
                    4 => {
                        let bal = add_wallet_funds(state, 10_000);
                        self.pending_commands.push(GameCommand::SaveState);
                        self.set_toast(format!("Added +$10,000 (Wallet: ${bal})"), now_ms);
                    }
                    5 => {
                        state.active_character = match state.active_character {
                            CharacterId::Jason => CharacterId::Lucia,
                            _ => CharacterId::Jason,
                        };
                        self.pending_commands.push(GameCommand::SaveState);
                        self.set_toast(format!("Profile: {}", state.active_character.display_name()), now_ms);
                    }
                    _ => {}
                }
            }
            MainTab::Admin => {
                if self.selected_index == 0 {
                    if state.admin.unlocked {
                        admin::lock(state, now_ms);
                        self.set_toast("Admin panel locked", now_ms);
                    } else {
                        admin::unlock(state, now_ms);
                        self.set_toast("Admin panel unlocked", now_ms);
                    }
                    self.pending_commands.push(GameCommand::SaveState);
                } else if state.admin.unlocked && self.selected_index == 1 {
                    let who = state.active_character.clone();
                    let _ = admin::reset_character(state, &who, now_ms);
                    self.pending_commands.push(GameCommand::ApplyWornLook);
                    self.pending_commands.push(GameCommand::ApplyBodyAndFace);
                    self.pending_commands.push(GameCommand::SaveState);
                    self.set_toast("Character customization reset (logged)", now_ms);
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    pub fn cancel_or_back(&mut self, now_ms: u64) {
        if self.modal.take().is_some() {
            self.dirty = true;
            return;
        }
        if let PreviewAction::RestoreWorn = self.preview.cancel() {
            self.pending_commands.push(GameCommand::RestoreWornLook);
            self.set_toast("Preview cancelled - restored worn look", now_ms);
            self.dirty = true;
        }
    }

    /// Adjust currently selected slider (Body or Face) by delta.
    pub fn adjust_slider(&mut self, state: &mut BodySorState, delta: f32) {
        match self.tab {
            MainTab::Body => {
                if self.selected_index == 0 {
                    let cur = state.active_profile().height_pct;
                    state.set_height_pct(cur + delta * 0.5);
                } else {
                    let group_ctls: Vec<_> = BODY_CONTROLS.iter().filter(|c| c.group == self.body_group).collect();
                    let idx = self.selected_index - 1;
                    if let Some(ctl) = group_ctls.get(idx) {
                        let cur = state.active_profile().body_sliders.get(ctl.key).copied().unwrap_or(0.0);
                        state.set_body_slider(ctl.key, cur + delta * 5.0);
                    } else if let Some(fit) = FIT_CONTROLS.get(idx.saturating_sub(group_ctls.len())) {
                        let cur = state.active_profile().fit_sliders.get(fit.key).copied().unwrap_or(0.0);
                        state.set_fit_slider(fit.key, cur + delta * 0.5);
                    }
                }
                self.pending_commands.push(GameCommand::ApplyBodyAndFace);
                self.pending_commands.push(GameCommand::SaveState);
                self.dirty = true;
            }
            MainTab::FaceDetails if !self.face_subtab_items => {
                let ctls: Vec<_> = FACE_CONTROLS.iter().filter(|c| c.section == self.face_section).collect();
                if let Some(ctl) = ctls.get(self.selected_index) {
                    let cur = state.active_profile().face_sliders.get(ctl.key).copied().unwrap_or(0.0);
                    state.set_face_slider(ctl.key, cur + delta * 5.0);
                    self.pending_commands.push(GameCommand::ApplyBodyAndFace);
                    self.pending_commands.push(GameCommand::SaveState);
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }
}
