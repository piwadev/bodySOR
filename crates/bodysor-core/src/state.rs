//! Persistent bodySOR state: per-character profiles, shared wardrobe ownership,
//! custom outfits, saved appearances, wallet, settings, and admin audit log.
//! Temporary browsing previews are intentionally excluded from this struct and NEVER persisted.

use crate::catalog::{Catalog, Gender, ItemOverride, PreMadeOutfit};
use crate::sliders::{BODY_SLIDER_MAX_PCT, BODY_SLIDER_MIN_PCT, HEIGHT_MAX_PCT, HEIGHT_MIN_PCT};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_OPEN_KEY: u32 = 0x72; // VK_F3
pub const DEFAULT_WALLET: u64 = 25_000;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CharacterId {
    Jason,
    Lucia,
    Custom(String),
}

impl CharacterId {
    pub fn key(&self) -> String {
        match self {
            CharacterId::Jason => "jason".to_string(),
            CharacterId::Lucia => "lucia".to_string(),
            CharacterId::Custom(s) => format!("custom:{s}"),
        }
    }

    pub fn from_key(k: &str) -> Self {
        match k {
            "jason" => CharacterId::Jason,
            "lucia" => CharacterId::Lucia,
            other => CharacterId::Custom(other.strip_prefix("custom:").unwrap_or(other).to_string()),
        }
    }

    pub fn display_name(&self) -> &str {
        match self {
            CharacterId::Jason => "Jason",
            CharacterId::Lucia => "Lucia",
            CharacterId::Custom(s) => s.as_str(),
        }
    }

    pub fn gender(&self) -> Gender {
        match self {
            CharacterId::Jason => Gender::Male,
            CharacterId::Lucia => Gender::Female,
            CharacterId::Custom(_) => Gender::Any,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CustomOutfit {
    pub id: String,
    pub name: String,
    pub items: Vec<u32>,
    pub created_ts: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SavedAppearance {
    pub id: String,
    pub name: String,
    pub equipped: BTreeMap<u16, u32>,
    pub layered_items: BTreeSet<u32>,
    pub body_sliders: BTreeMap<String, f32>,
    pub height_pct: f32,
    pub face_sliders: BTreeMap<String, f32>,
    pub fit_sliders: BTreeMap<String, f32>,
    pub created_ts: u64,
}

#[derive(Debug, Clone)]
pub struct CharacterProfile {
    pub equipped: BTreeMap<u16, u32>,
    pub layered_items: BTreeSet<u32>,
    pub body_sliders: BTreeMap<String, f32>,
    pub body_base: BTreeMap<String, f32>,
    pub height_pct: f32,
    pub face_sliders: BTreeMap<String, f32>,
    pub fit_sliders: BTreeMap<String, f32>,
    pub player_stats: BTreeMap<String, i32>,
    pub custom_outfits: Vec<CustomOutfit>,
    pub saved_appearances: Vec<SavedAppearance>,
}

impl Default for CharacterProfile {
    fn default() -> Self {
        Self {
            equipped: BTreeMap::new(),
            layered_items: BTreeSet::new(),
            body_sliders: BTreeMap::new(),
            body_base: BTreeMap::new(),
            height_pct: 100.0,
            face_sliders: BTreeMap::new(),
            fit_sliders: BTreeMap::new(),
            player_stats: BTreeMap::new(),
            custom_outfits: Vec::new(),
            saved_appearances: Vec::new(),
        }
    }
}

impl CharacterProfile {
    pub fn all_worn_items(&self) -> Vec<u32> {
        let mut out: Vec<u32> = self.equipped.values().copied().collect();
        for &id in &self.layered_items {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    pub fn is_equipped(&self, id: u32) -> bool {
        self.equipped.values().any(|&v| v == id) || self.layered_items.contains(&id)
    }

    pub fn snapshot(&self, id: String, name: String, ts: u64) -> SavedAppearance {
        SavedAppearance {
            id,
            name,
            equipped: self.equipped.clone(),
            layered_items: self.layered_items.clone(),
            body_sliders: self.body_sliders.clone(),
            height_pct: self.height_pct,
            face_sliders: self.face_sliders.clone(),
            fit_sliders: self.fit_sliders.clone(),
            created_ts: ts,
        }
    }

    pub fn restore_snapshot(&mut self, snap: &SavedAppearance) {
        self.equipped = snap.equipped.clone();
        self.layered_items = snap.layered_items.clone();
        self.body_sliders = snap.body_sliders.clone();
        self.height_pct = snap.height_pct.clamp(HEIGHT_MIN_PCT, HEIGHT_MAX_PCT);
        self.face_sliders = snap.face_sliders.clone();
        self.fit_sliders = snap.fit_sliders.clone();
    }
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub open_key: u32,
    pub debug_hotkey_label: String,
    pub preview_while_browsing: bool,
    pub auto_apply_on_enter: bool,
    pub free_mode: bool,
    pub preview_camera: bool,
    /// Keep the last worn outfit on, putting it back if the game changes it.
    pub force_outfit: bool,
    /// Play a brief undress/dress animation when changing outfits (skipped when unsafe).
    pub dress_animation: bool,
    /// Optional HTTPS endpoint URL for 12-character online share codes.
    pub share_backend_url: String,
    pub accent_red_intensity: f32,
    /// Save a photo of each item when it is shown on the character while browsing.
    pub save_item_photos: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            open_key: DEFAULT_OPEN_KEY,
            debug_hotkey_label: "Ctrl+Shift+F9".to_string(),
            preview_while_browsing: true,
            auto_apply_on_enter: true,
            free_mode: false,
            preview_camera: true,
            force_outfit: false,
            dress_animation: true,
            share_backend_url: crate::share::DEFAULT_SHARE_BACKEND_URL.to_string(),
            accent_red_intensity: 1.0,
            save_item_photos: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SliderLimits {
    pub body_min_pct: f32,
    pub body_max_pct: f32,
    pub height_max_pct: f32,
    pub face_min_pct: f32,
    pub face_max_pct: f32,
    pub default_body_pct: f32,
}

impl Default for SliderLimits {
    fn default() -> Self {
        Self {
            body_min_pct: BODY_SLIDER_MIN_PCT,
            body_max_pct: BODY_SLIDER_MAX_PCT,
            height_max_pct: HEIGHT_MAX_PCT,
            face_min_pct: -100.0,
            face_max_pct: 100.0,
            default_body_pct: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AdminLogEntry {
    pub seq: u64,
    pub timestamp: u64,
    pub action: String,
    pub target: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct AdminState {
    pub unlocked: bool,
    pub pin: Option<String>,
    pub item_overrides: BTreeMap<u32, ItemOverride>,
    pub custom_outfits: Vec<PreMadeOutfit>,
    pub slider_limits: SliderLimits,
    pub action_log: Vec<AdminLogEntry>,
    pub next_log_seq: u64,
}

#[derive(Debug, Clone)]
pub struct BodySorState {
    pub schema_version: u32,
    pub wallet_balance: u64,
    pub owned_items: BTreeSet<u32>,
    pub acquired_order: Vec<u32>,
    pub owned_outfits: BTreeSet<String>,
    /// Item IDs confirmed committed into GTA VI's in-game wardrobe inventory.
    pub synced_wardrobe_items: BTreeSet<u32>,
    /// Item IDs that failed or had no in-game wardrobe slot, with the reason.
    pub failed_wardrobe_items: BTreeMap<u32, String>,
    pub active_character: CharacterId,
    pub profiles: BTreeMap<String, CharacterProfile>,
    pub settings: Settings,
    pub admin: AdminState,
    pub migrated_from_visesor: bool,
    pub storage_read_only: bool,
    pub load_warning: Option<String>,
}

impl BodySorState {
    pub fn new_with_starter(catalog: &Catalog) -> Self {
        let owned = catalog.starter_owned_ids();
        let acquired_order: Vec<u32> = owned.iter().copied().collect();
        let mut profiles = BTreeMap::new();
        profiles.insert("jason".to_string(), CharacterProfile::default());
        profiles.insert("lucia".to_string(), CharacterProfile::default());
        Self {
            schema_version: SCHEMA_VERSION,
            wallet_balance: DEFAULT_WALLET,
            owned_items: owned,
            acquired_order,
            owned_outfits: BTreeSet::new(),
            synced_wardrobe_items: BTreeSet::new(),
            failed_wardrobe_items: BTreeMap::new(),
            active_character: CharacterId::Jason,
            profiles,
            settings: Settings::default(),
            admin: AdminState::default(),
            migrated_from_visesor: false,
            storage_read_only: false,
            load_warning: None,
        }
    }

    pub fn active_profile(&self) -> &CharacterProfile {
        let key = self.active_character.key();
        self.profiles
            .get(&key)
            .or_else(|| self.profiles.get("jason"))
            .expect("default profile exists")
    }

    pub fn active_profile_mut(&mut self) -> &mut CharacterProfile {
        let key = self.active_character.key();
        self.profiles.entry(key).or_default()
    }

    pub fn profile_mut(&mut self, who: &CharacterId) -> &mut CharacterProfile {
        self.profiles.entry(who.key()).or_default()
    }

    pub fn equip_item(&mut self, catalog: &Catalog, item_id: u32) -> Result<(), &'static str> {
        if !self.owned_items.contains(&item_id) {
            return Err("Item is not owned in wardrobe");
        }
        let item = catalog.get(item_id).ok_or("Item not found in catalog")?;
        if !item.enabled {
            return Err("Item is disabled");
        }
        let cat = item.cat;
        let is_layered = catalog
            .category_of(cat)
            .map(|c| matches!(c.key.as_str(), "Tattoos" | "Piercings & Earrings" | "Rings"))
            .unwrap_or(false);
        let prof = self.active_profile_mut();
        if is_layered {
            prof.layered_items.insert(item_id);
        } else {
            prof.equipped.insert(cat, item_id);
        }
        Ok(())
    }

    pub fn unequip_item(&mut self, catalog: &Catalog, item_id: u32) -> bool {
        let prof = self.active_profile_mut();
        if prof.layered_items.remove(&item_id) {
            return true;
        }
        if let Some(item) = catalog.get(item_id) {
            if prof.equipped.get(&item.cat) == Some(&item_id) {
                prof.equipped.remove(&item.cat);
                return true;
            }
        }
        let mut removed = false;
        prof.equipped.retain(|_, &mut v| {
            if v == item_id {
                removed = true;
                false
            } else {
                true
            }
        });
        removed
    }

    pub fn apply_outfit_items(&mut self, catalog: &Catalog, items: &[u32]) -> usize {
        let mut applied = 0;
        for &id in items {
            if self.equip_item(catalog, id).is_ok() {
                applied += 1;
            }
        }
        applied
    }

    pub fn create_custom_outfit(&mut self, name: String, items: Vec<u32>, ts: u64) -> String {
        let prof = self.active_profile_mut();
        let id = format!("custom_{}_{}", prof.custom_outfits.len() + 1, ts);
        prof.custom_outfits.push(CustomOutfit {
            id: id.clone(),
            name,
            items,
            created_ts: ts,
        });
        id
    }

    pub fn delete_custom_outfit(&mut self, outfit_id: &str) -> bool {
        let prof = self.active_profile_mut();
        let before = prof.custom_outfits.len();
        prof.custom_outfits.retain(|o| o.id != outfit_id);
        prof.custom_outfits.len() < before
    }

    pub fn rename_custom_outfit(&mut self, outfit_id: &str, new_name: String) -> bool {
        let prof = self.active_profile_mut();
        if let Some(o) = prof.custom_outfits.iter_mut().find(|o| o.id == outfit_id) {
            o.name = new_name;
            return true;
        }
        false
    }

    pub fn set_body_slider(&mut self, key: &str, pct: f32) {
        let lo = self.admin.slider_limits.body_min_pct;
        let hi = self.admin.slider_limits.body_max_pct;
        let clamped = pct.clamp(lo, hi);
        let prof = self.active_profile_mut();
        if clamped.abs() < 0.01 {
            prof.body_sliders.remove(key);
        } else {
            prof.body_sliders.insert(key.to_string(), clamped);
        }
    }

    pub fn set_height_pct(&mut self, pct: f32) {
        let hi = self.admin.slider_limits.height_max_pct.min(HEIGHT_MAX_PCT);
        let clamped = pct.clamp(HEIGHT_MIN_PCT, hi);
        self.active_profile_mut().height_pct = clamped;
    }

    pub fn set_face_slider(&mut self, key: &str, pct: f32) {
        let lo = self.admin.slider_limits.face_min_pct;
        let hi = self.admin.slider_limits.face_max_pct;
        let clamped = pct.clamp(lo, hi);
        let prof = self.active_profile_mut();
        if clamped.abs() < 0.01 {
            prof.face_sliders.remove(key);
        } else {
            prof.face_sliders.insert(key.to_string(), clamped);
        }
    }

    pub fn set_fit_slider(&mut self, key: &str, cm: f32) {
        let clamped = cm.clamp(-6.0, 10.0);
        let prof = self.active_profile_mut();
        if clamped.abs() < 0.01 {
            prof.fit_sliders.remove(key);
        } else {
            prof.fit_sliders.insert(key.to_string(), clamped);
        }
    }

    pub fn save_appearance(&mut self, name: String, ts: u64) -> String {
        let prof = self.active_profile_mut();
        let id = format!("char_{}_{}", prof.saved_appearances.len() + 1, ts);
        let snap = prof.snapshot(id.clone(), name, ts);
        prof.saved_appearances.push(snap);
        id
    }

    pub fn load_appearance(&mut self, snap_id: &str) -> bool {
        let prof = self.active_profile_mut();
        if let Some(snap) = prof.saved_appearances.iter().find(|s| s.id == snap_id).cloned() {
            prof.restore_snapshot(&snap);
            return true;
        }
        false
    }

    pub fn delete_appearance(&mut self, snap_id: &str) -> bool {
        let prof = self.active_profile_mut();
        let before = prof.saved_appearances.len();
        prof.saved_appearances.retain(|s| s.id != snap_id);
        prof.saved_appearances.len() < before
    }

    pub fn duplicate_custom_outfit(&mut self, outfit_id: &str, ts: u64) -> Option<String> {
        let prof = self.active_profile_mut();
        let orig = prof.custom_outfits.iter().find(|o| o.id == outfit_id)?.clone();
        let id = format!("custom_{}_{}", prof.custom_outfits.len() + 1, ts);
        prof.custom_outfits.push(CustomOutfit {
            id: id.clone(),
            name: format!("{} (Copy)", orig.name),
            items: orig.items,
            created_ts: ts,
        });
        Some(id)
    }

    pub fn update_custom_outfit(&mut self, outfit_id: &str) -> bool {
        let prof = self.active_profile_mut();
        let items = prof.all_worn_items();
        if let Some(o) = prof.custom_outfits.iter_mut().find(|o| o.id == outfit_id) {
            o.items = items;
            return true;
        }
        false
    }
}
