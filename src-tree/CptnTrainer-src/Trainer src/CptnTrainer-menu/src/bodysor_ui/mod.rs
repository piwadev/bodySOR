//! bodySOR Appearance Studio - Modular Antialiased UI & Input Engine.

pub mod actions;
pub mod clipboard;
pub mod item_thumbs;
pub mod share_http;
pub mod focus;
pub mod scroll;
pub mod sidebar;
pub mod pages_catalog;
pub mod pages_sliders;
pub mod pages_system;
pub mod theme;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bodysor_core::catalog::Catalog;
use bodysor_core::economy::outfit_effective_price;
use bodysor_core::nav::{ListScroll, NavDir};
use bodysor_core::preview::PreviewController;
use bodysor_core::state::{BodySorState, CharacterId};
use bodysor_core::storage::{load_state, try_auto_migrate_visesor};
use bodysor_core::ui::{CameraFocus, CameraPreset, MainTab, SortMode, StoreFilter};

use crate::paint::{Canvas, Layers};

#[cfg(windows)]
use crate::game::bodysor_bridge::{self, BridgeCmd};

use theme::*;
pub use theme::{
    AdminSubTab, DragTarget, FaceSubTab, HitAction, HitBox, ModalKind, OutfitsSubTab, SliderSubTab,
    StudioFonts,
};

pub type FilterCacheKey = (
    MainTab,
    usize,
    String,
    StoreFilter,
    SortMode,
    CharacterId,
    usize,
    usize,
);

/// Maximum time to wait for a script-thread equip/purchase command before timing out.
const PENDING_COMMIT_TIMEOUT: Duration = Duration::from_secs(6);

impl PendingCommit {
    pub fn id(&self) -> u64 {
        match self {
            Self::Item { cmd_id, .. } | Self::Outfit { cmd_id, .. } => *cmd_id,
        }
    }
    fn timeout(&self) -> Duration {
        let pieces = match self {
            Self::Item { .. } => 1,
            Self::Outfit { items, .. } => items.len().max(1),
        };
        PENDING_COMMIT_TIMEOUT.saturating_mul(pieces.min(u32::MAX as usize) as u32)
            + Duration::from_secs(2)
    }
}
/// Key-repeat initial delay & repeat interval for held navigation and Backspace.
const REPEAT_INITIAL_MS: u64 = 380;
const REPEAT_STEP_MS: u64 = 55;

#[derive(Clone, Debug)]
pub enum PendingCommit {
    Item {
        cmd_id: u64,
        item_id: u32,
        buy: bool,
        created_at: Instant,
    },
    Outfit {
        cmd_id: u64,
        outfit_id: String,
        items: Vec<u32>,
        buy: bool,
        created_at: Instant,
    },
}

pub struct BodySorStudio {
    pub catalog: Catalog,
    pub state: BodySorState,
    pub state_path: PathBuf,
    pub open: bool,
    pub tab: MainTab,
    pub category_idx: usize,
    pub category_menu_open: bool,
    pub force_next_check: Option<Instant>,
    pub force_backoff_ms: u64,
    pub force_mismatch: u8,
    pub wardrobe_sync_supported: bool,
    pub wardrobe_pool_used: u32,
    pub wardrobe_pool_most: u32,
    pub wardrobe_pending_count: usize,
    pub wardrobe_last_status: String,
    pub wardrobe_initial_queued: bool,
    pub share_lookup_code: String,
    pub share_lookup_pending: bool,
    pub share_lookup_result: Option<(String, Result<bodysor_core::share::SharePayload, String>)>,
    pub share_publish_pending: bool,
    /// (outfit_name, formatted_12char_code_or_empty, offline_bsor1_code, optional_error)
    pub last_shared_code: Option<(String, String, String, Option<String>)>,
    pub startup_note: Option<String>,
    pub category_anchor: (i32, i32, i32),
    pub item_cursor: usize,
    pub item_scroll: ListScroll,
    pub outfit_scroll: ListScroll,
    pub slider_scroll: ListScroll,
    pub saved_scroll: ListScroll,
    pub admin_scroll: ListScroll,
    pub settings_scroll: ListScroll,
    pub category_scroll: ListScroll,
    /// Viewport and hit range of the main list drawn in the current frame.
    pub painted_list_clip: Option<(i32, i32, usize, usize)>,
    pub camera_wheel_rest: i32,
    pub sidebar_anim: sidebar::SidebarAnim,
    pub sidebar_animate: bool,
    pub sidebar_rect: (i32, i32, i32, i32),
    pub sidebar_tooltip: Option<(usize, i32, i32)>,
    pub dropdown_focus: Option<usize>,
    pub scroll_focus_row: Option<(usize, usize)>,
    pub last_list_total: usize,
    pub last_list_visible: usize,
    pub filtered_cache: Option<(FilterCacheKey, Vec<u32>)>,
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
    pub cam_focus: CameraFocus,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub cam_zoom: f32,
    // Outfit thumbnails (cached in memory)
    pub thumb_cache: std::collections::HashMap<String, Option<crate::bodysor_thumbs::ThumbImage>>,
    pub pending_thumb_capture: Option<(String, Instant, bool)>,
    pub restore_preview_on_thumb: Option<String>,
    // Preview, Focus & Modals
    pub preview: PreviewController,
    pub modal: ModalKind,
    pub text_buf: String,
    pub rebinding_open_key: bool,
    pub toast: Option<(String, bool, Instant)>,
    pub pending_commits: Vec<PendingCommit>,
    pub hits: Vec<HitBox>,
    pub hovered_hit: Option<usize>,
    pub focused_hit: Option<usize>,
    pub focus_state: focus::FocusState,
    pub list_context: String,
    pub expired_commits: Vec<PendingCommit>,
    pub version: u64,
    pub last_scale: f32,
    // Live game state
    pub game_connected: bool,
    pub metaped_ready: bool,
    pub bodyshape_ready: bool,
    pub pose_morphs_ready: bool,
    pub live_worn_count: usize,
    pub last_game_character: Option<CharacterId>,
    pub pending_char_switch: Option<(CharacterId, u8)>,
    pub auto_loaded_once: bool,
    pub auto_load_retry_at: Option<Instant>,
    pub game_cash: Option<i64>,
    pub player_stats: [i32; 7],
    pub stats_natives_ok: bool,
    pub attr_natives_ok: bool,
    pub stats_synced_from_game: bool,
    pub self_test_summary: String,
    pub paint_ms_avg: f32,
    pub paint_ms_max: f32,
    // Input tracking
    pub last_mouse: (i32, i32),
    pub mouse_was_down: bool,
    pub rmb_was_down: bool,
    pub rmb_last_pos: (i32, i32),
    pub keyboard_focus_visible: bool,
    pub controller_mode: bool,
    pub pad_stick_prev: u16,
    pub item_thumbs: item_thumbs::ItemThumbCache,
    pub pressed_hit: Option<usize>,

    // Item photos (v0.07)
    /// Item currently shown on the character, and when it started being shown.
    pub photo_shown: Option<(u32, Instant)>,
    /// Last item worn or bought through the studio (shown when no preview is active).
    pub photo_worn_item: Option<u32>,
    /// Items whose photo was requested this session (captured at most once unless retaken).
    pub photo_attempted: std::collections::HashSet<u32>,
    /// Items waiting for a photo, oldest first.
    pub photo_queue: std::collections::VecDeque<u32>,
    /// Item photo currently being captured.
    pub photo_inflight: Option<(u32, Instant)>,
    pub photo_last_capture: Option<Instant>,
    pub last_scroll_input: Option<Instant>,
    /// Right-click / controller item menu: (item id, anchor x, anchor y).
    pub item_menu: Option<(u32, i32, i32)>,
    /// Items explicitly asked to be retaken, even if a photo already exists.
    pub photo_retake: std::collections::HashSet<u32>,
    pub last_panel_x1: i32,
    pub panel_bottom: i32,
    pub category_clip: Option<(i32, i32)>,
    pub open_key_was_down: bool,
    pub report_key_was_down: bool,
    pub repeat_vk: Option<u8>,
    pub repeat_next_at: Instant,
    pub last_sync: Instant,
    pub elapsed_ms: u64,
    pub last_tick: Instant,
    pub keys_prev: [bool; 256],
    pub pad_prev: u16,
    pub pad_repeat: u16,
    pub pad_repeat_at: Instant,
    pub suppress_open_until_release: bool,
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
        let unclean = crate::bodysor_breadcrumbs::begin_session();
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
            category_menu_open: false,
            force_next_check: None,
            force_backoff_ms: 1500,
            force_mismatch: 0,
            wardrobe_sync_supported: false,
            wardrobe_pool_used: 0,
            wardrobe_pool_most: 0,
            wardrobe_pending_count: 0,
            wardrobe_last_status: String::new(),
            wardrobe_initial_queued: false,
            share_lookup_code: String::new(),
            share_lookup_pending: false,
            share_lookup_result: None,
            share_publish_pending: false,
            last_shared_code: None,
            startup_note: unclean,
            category_anchor: (0, 0, 0),
            item_cursor: 0,
            item_scroll: ListScroll::default(),
            outfit_scroll: ListScroll::default(),
            slider_scroll: ListScroll::default(),
            saved_scroll: ListScroll::default(),
            admin_scroll: ListScroll::default(),
            settings_scroll: ListScroll::default(),
            category_scroll: ListScroll::default(),
            painted_list_clip: None,
            camera_wheel_rest: 0,
            sidebar_anim: sidebar::SidebarAnim::default(),
            sidebar_animate: false,
            sidebar_rect: (0, 0, 0, 0),
            sidebar_tooltip: None,
            dropdown_focus: None,
            scroll_focus_row: None,
            last_list_total: 0,
            last_list_visible: 1,
            filtered_cache: None,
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
            cam_focus: CameraFocus::Auto,
            cam_yaw: 0.0,
            cam_pitch: 0.0,
            cam_zoom: 1.0,
            thumb_cache: std::collections::HashMap::new(),
            pending_thumb_capture: None,
            restore_preview_on_thumb: None,
            preview: PreviewController::default(),
            modal: ModalKind::None,
            text_buf: String::new(),
            rebinding_open_key: false,
            toast: None,
            pending_commits: Vec::new(),
            hits: Vec::new(),
            hovered_hit: None,
            focused_hit: None,
            focus_state: focus::FocusState::default(),
            list_context: String::new(),
            expired_commits: Vec::new(),
            version: 1,
            last_scale: 1.0,
            game_connected: false,
            metaped_ready: false,
            bodyshape_ready: false,
            pose_morphs_ready: false,
            live_worn_count: 0,
            last_game_character: None,
            pending_char_switch: None,
            auto_loaded_once: false,
            auto_load_retry_at: None,
            game_cash: None,
            player_stats: [1, 1, 1, 50, 50, 50, 50],
            stats_natives_ok: false,
            attr_natives_ok: false,
            stats_synced_from_game: false,
            self_test_summary: String::new(),
            paint_ms_avg: 0.0,
            paint_ms_max: 0.0,
            last_mouse: (0, 0),
            mouse_was_down: false,
            rmb_was_down: false,
            rmb_last_pos: (0, 0),
            keyboard_focus_visible: false,
            controller_mode: false,
            pad_stick_prev: 0,
            item_thumbs: item_thumbs::ItemThumbCache::default(),
            pressed_hit: None,

            photo_shown: None,
            photo_worn_item: None,
            photo_attempted: std::collections::HashSet::new(),
            photo_queue: std::collections::VecDeque::new(),
            photo_inflight: None,
            photo_last_capture: None,
            last_scroll_input: None,
            item_menu: None,
            photo_retake: std::collections::HashSet::new(),
            last_panel_x1: 860,
            panel_bottom: 1058,
            category_clip: None,
            open_key_was_down: false,
            report_key_was_down: false,
            repeat_vk: None,
            repeat_next_at: now,
            last_sync: now,
            elapsed_ms: 0,
            last_tick: now,
            keys_prev: [false; 256],
            pad_prev: 0,
            pad_repeat: 0,
            pad_repeat_at: now,
            suppress_open_until_release: false,
        };
        s.load_sliders_from_profile();
        s
    }

    /// Returns the cached thumbnail image for a clothing bag outfit, loading from disk once.
    pub fn get_thumb(&mut self, outfit_id: &str) -> Option<crate::bodysor_thumbs::ThumbImage> {
        if !self.thumb_cache.contains_key(outfit_id) {
            let loaded = crate::bodysor_thumbs::load_thumb(outfit_id);
            self.thumb_cache.insert(outfit_id.to_string(), loaded);
        }
        self.thumb_cache.get(outfit_id).and_then(|o| o.clone())
    }

    /// Updates the camera focus point to match the currently selected catalog category.
    pub fn update_camera_focus_for_category(&mut self) {
        let cats = self.categories_for_tab();
        let focus = if self.category_idx == 0 {
            CameraFocus::Auto
        } else {
            cats.get(self.category_idx - 1)
                .and_then(|&ci| self.catalog.categories.get(ci))
                .map(|c| CameraFocus::for_category_key(&c.key))
                .unwrap_or(CameraFocus::Auto)
        };
        self.cam_focus = focus;
        self.cam_pitch = 0.0;
        self.push_camera();
    }

    /// Focus code for an item's category: 0 full, 1 head, 2 face, 3 torso, 4 hands, 5 legs, 6 feet.
    pub fn item_focus_code(&self, item_id: u32) -> u8 {
        let Some(item) = self.catalog.get(item_id) else { return 0 };
        let key = self
            .catalog
            .categories
            .iter()
            .find(|c| c.index == item.cat)
            .map(|c| c.key.as_str())
            .unwrap_or("");
        match CameraFocus::for_category_key(key) {
            CameraFocus::Head => 1,
            CameraFocus::Face => 2,
            CameraFocus::Torso => 3,
            CameraFocus::Hands => 4,
            CameraFocus::Legs => 5,
            CameraFocus::Feet => 6,
            CameraFocus::Auto | CameraFocus::FullBody => 0,
        }
    }

    /// Queues a fresh photo of one item (Retake photo). The old photo stays until the new one is saved.
    pub fn request_item_photo_retake(&mut self, item_id: u32) {
        self.photo_attempted.remove(&item_id);
        self.photo_retake.insert(item_id);
        if !self.photo_queue.contains(&item_id) {
            self.photo_queue.push_front(item_id);
        }
        self.photo_shown = Some((item_id, Instant::now() - Duration::from_millis(600)));
        self.toast("Retaking item photo when it is shown on your character...", false);
        self.version = self.version.wrapping_add(1);
    }

    /// Background item photo scheduler: debounced, at most one capture per second, skipped when unsafe.
    pub fn tick_item_photos(&mut self, now: Instant) {
        // Completed captures.
        // (done notifications are drained by the outfit thumbnail handler; see photo_done)
        if let Some((id, at)) = self.photo_inflight
            && now.duration_since(at) > Duration::from_secs(5)
        {
            // Capture never reported back; allow a later retry.
            self.photo_inflight = None;
            self.photo_attempted.remove(&id);
        }

        // Which single item is on the character right now?
        let shown: Option<u32> = if let Some(t) = self.preview.active() {
            if t.items.len() == 1 { Some(t.items[0]) } else { None }
        } else {
            self.photo_worn_item.filter(|id| self.state.active_profile().is_equipped(*id))
        };
        match (shown, self.photo_shown) {
            (Some(id), Some((cur, _))) if cur == id => {}
            (Some(id), _) => self.photo_shown = Some((id, now)),
            (None, _) => self.photo_shown = None,
        }

        if !self.state.settings.save_item_photos {
            return;
        }
        if let Some((id, since)) = self.photo_shown
            && now.duration_since(since) >= Duration::from_millis(600)
            && !self.photo_attempted.contains(&id)
            && !self.photo_queue.contains(&id)
        {
            self.item_thumbs.request_disk(id);
            // Wait until the background check knows whether a photo already exists.
            if self.item_thumbs.photo_state(id) == Some(false) || (self.photo_retake.contains(&id) && self.item_thumbs.photo_state(id).is_some()) {
                self.photo_attempted.insert(id);
                self.photo_retake.remove(&id);
                self.photo_queue.push_back(id);
            } else if self.item_thumbs.photo_state(id) == Some(true) {
                self.photo_attempted.insert(id);
            }
        }

        if self.photo_inflight.is_some() || self.photo_queue.is_empty() {
            return;
        }
        if let Some(last) = self.photo_last_capture
            && now.duration_since(last) < Duration::from_secs(1)
        {
            return;
        }
        // Skip while the user is actively scrolling, and while a modal or dropdown covers the view.
        let scrolling = self
            .last_scroll_input
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(450))
            || self.any_scroll_animating();
        if scrolling || self.modal != ModalKind::None || self.category_menu_open || self.item_menu.is_some() {
            return;
        }
        #[cfg(windows)]
        {
            let snap = bodysor_bridge::snapshot();
            if !snap.game_connected || snap.unsafe_moment || snap.clothing_busy || !snap.camera_settled {
                return;
            }
        }
        #[cfg(not(windows))]
        {
            // Previews are rendered offline; nothing to capture.
            return;
        }
        #[allow(unreachable_code)]
        {
            let Some(id) = self.photo_queue.pop_front() else { return };
            // Only photograph an item that is still the one on the character.
            if self.photo_shown.map(|(s, _)| s) != Some(id) {
                self.photo_attempted.remove(&id);
                return;
            }
            let focus = self.item_focus_code(id);
            let close_up = !matches!(self.cam_focus, CameraFocus::Auto | CameraFocus::FullBody);
            crate::knobs::ask_bodysor_item_photo(id, crate::bodysor_thumbs::item_thumb_path(id), focus, close_up);
            self.photo_inflight = Some((id, now));
            self.photo_last_capture = Some(now);
        }
    }

    pub fn tick_runtime(&mut self) {
        if let Some(note) = self.startup_note.take() {
            self.toast(note, true);
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_millis() as u64;
        self.last_tick = now;
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt);

        let act = self
            .preview
            .tick(self.state.settings.preview_while_browsing, self.elapsed_ms);
        self.apply_preview_action(act);

        // Handle pending and completed outfit thumbnail captures.
        if let Some((ref tid, fire_at, restore_after)) = self.pending_thumb_capture
            && now >= fire_at
        {
            let tid = tid.clone();
            self.pending_thumb_capture = None;
            if restore_after {
                self.restore_preview_on_thumb = Some(tid.clone());
            }
            crate::knobs::ask_bodysor_thumb(tid.clone(), crate::bodysor_thumbs::thumb_path(&tid));
        }
        let done_thumbs = crate::knobs::take_bodysor_thumb_done();
        if !done_thumbs.is_empty() {
            for tid in &done_thumbs {
                if let Some(rest) = tid.strip_prefix("item:") {
                    if let Ok(id) = rest.parse::<u32>() {
                        self.item_thumbs.invalidate_disk(id);
                        if self.photo_inflight.is_some_and(|(p, _)| p == id) {
                            self.photo_inflight = None;
                        }
                    }
                } else if let Some(rest) = tid.strip_prefix("itemfail:") {
                    if let Ok(id) = rest.parse::<u32>() {
                        if self.photo_inflight.is_some_and(|(p, _)| p == id) {
                            self.photo_inflight = None;
                        }
                    }
                }
            }
            for tid in done_thumbs {
                if tid.starts_with("item:") || tid.starts_with("itemfail:") {
                    continue;
                }
                self.thumb_cache.remove(&tid);
                if self.restore_preview_on_thumb.as_deref() == Some(tid.as_str()) {
                    self.restore_preview_on_thumb = None;
                    self.cancel_active_preview();
                }
            }
            self.version = self.version.wrapping_add(1);
        }
        if let Some((_, _, at)) = self.toast {
            if now.duration_since(at) > Duration::from_secs(4) {
                self.toast = None;
                self.version = self.version.wrapping_add(1);
            }
        }

        // Consume completed results first, including late successes, so a
        // successful purchase is always charged and persisted.
        #[cfg(windows)]
        self.drain_bridge_results();

        let mut expired = Vec::new();
        let waiting = std::mem::take(&mut self.pending_commits);
        for p in waiting {
            let at = match &p {
                PendingCommit::Item { created_at, .. }
                | PendingCommit::Outfit { created_at, .. } => *created_at,
            };
            let overdue = now.duration_since(at) >= p.timeout();
            #[cfg(windows)]
            let expire = overdue
                && !bodysor_bridge::still_working_on(p.id())
                && bodysor_bridge::expire_commit(p.id());
            #[cfg(not(windows))]
            let expire = overdue;
            if expire {
                expired.push(p);
            } else {
                self.pending_commits.push(p);
            }
        }
        if !expired.is_empty() {
            for p in &expired {
                let detail = format!("ui: clothing change id={} timed out", p.id());
                #[cfg(windows)]
                bodysor_bridge::diag_log(detail);
                #[cfg(not(windows))]
                let _ = detail;
            }
            // Retain timed-out requests so an eventual success is still recorded.
            self.expired_commits.append(&mut expired);
            self.toast(
                "The change took too long. Please wait a moment before trying again.",
                true,
            );
        }

        self.tick_item_photos(now);
        if self.item_thumbs.poll_background() {
            self.version = self.version.wrapping_add(1);
        }
        if self.tick_smooth_scroll(now) {
            self.version = self.version.wrapping_add(1);
        }
        self.sidebar_animate = true;
        if self.sidebar_anim.tick(now) {
            self.version = self.version.wrapping_add(1);
        }

        for res in share_http::drain_results() {
            match res {
                share_http::ShareHttpResult::Published { outfit_name, short_code, offline_fallback } => {
                    self.share_publish_pending = false;
                    match short_code {
                        Ok(code) => {
                            let _ = clipboard::copy_text(&code);
                            self.last_shared_code = Some((outfit_name, code.clone(), offline_fallback, None));
                            self.toast(format!("Copied share code {code} to clipboard."), false);
                        }
                        Err(why) => {
                            let _ = clipboard::copy_text(&offline_fallback);
                            self.last_shared_code = Some((outfit_name, String::new(), offline_fallback, Some(why)));
                            self.toast("Online share unavailable — copied offline code instead.", false);
                        }
                    }
                    self.version = self.version.wrapping_add(1);
                }
                share_http::ShareHttpResult::Resolved { code, outcome } => {
                    if self.share_lookup_code == code {
                        self.share_lookup_pending = false;
                        self.share_lookup_result = Some((code, outcome));
                        self.version = self.version.wrapping_add(1);
                    }
                }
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
                self.game_connected = snap.game_connected;
                self.metaped_ready = snap.metaped_ready;
                self.bodyshape_ready = snap.bodyshape_ready;
                self.pose_morphs_ready = snap.pose_morphs_ready;
                self.live_worn_count = snap.worn_hashes.len();
                self.outfit_stripped = snap.outfit_stripped;
                self.wardrobe_sync_supported = snap.wardrobe_sync_supported;
                self.wardrobe_pool_used = snap.wardrobe_pool_used;
                self.wardrobe_pool_most = snap.wardrobe_pool_most;
                self.wardrobe_pending_count = snap.wardrobe_pending_count;
                self.wardrobe_last_status = snap.wardrobe_last_status.clone();
                self.self_test_summary = snap.self_test_summary.clone();
                if let Some(cash) = snap.game_cash {
                    self.game_cash = Some(cash);
                    let live_u64 = cash.max(0) as u64;
                    if self.state.wallet_balance != live_u64 {
                        self.state.wallet_balance = live_u64;
                        self.version = self.version.wrapping_add(1);
                    }
                }
                self.stats_natives_ok = snap.player_stats.stat_natives_ok;
                self.attr_natives_ok = snap.player_stats.attr_natives_ok;
                if !self.sliders_dirty && (snap.player_stats.stat_natives_ok || snap.player_stats.attr_natives_ok) {
                    let ps = snap.player_stats;
                    let live = [
                        ps.strength.max(1),
                        ps.cardio.max(1),
                        ps.focus.max(1),
                        if ps.max_health >= 0 { ps.max_health } else { self.player_stats[3] },
                        if ps.max_stamina >= 0 { ps.max_stamina } else { self.player_stats[4] },
                        if ps.muscle >= 0 { ps.muscle } else { self.player_stats[5] },
                        if ps.weight >= 0 { ps.weight } else { self.player_stats[6] },
                    ];
                    if live != self.player_stats || !self.stats_synced_from_game {
                        self.player_stats = live;
                        self.stats_synced_from_game = true;
                        self.version = self.version.wrapping_add(1);
                    }
                }
                if let Some(retry_at) = self.auto_load_retry_at
                    && Instant::now() >= retry_at
                    && snap.game_connected
                    && snap.metaped_ready
                    && snap.character_known
                {
                    self.auto_load_retry_at = None;
                    self.auto_load_active_character();
                }
                if snap.game_connected && !self.wardrobe_initial_queued {
                    self.wardrobe_initial_queued = true;
                    self.queue_unsynced_wardrobe_items();
                }

                // Only auto-load once a known character (Jason or Lucia) is confirmed.
                // If the first snapshot had an unknown character, keep waiting until known.
                if snap.game_connected && snap.metaped_ready && snap.character_known {
                    if !self.auto_loaded_once {
                        self.auto_loaded_once = true;
                        self.last_game_character = Some(snap.active_character.clone());
                        self.pending_char_switch = None;
                        self.state.active_character = snap.active_character.clone();
                        self.auto_load_active_character();
                        self.version = self.version.wrapping_add(1);
                    } else if self.last_game_character.as_ref() != Some(&snap.active_character) {
                        // Require 2 consecutive matching snapshots (500ms) so transient ped swaps
                        // during cutscenes or loading never cause us to fight the game.
                        match &mut self.pending_char_switch {
                            Some((cand, count)) if *cand == snap.active_character => {
                                *count += 1;
                                if *count >= 2 {
                                    let next_char = cand.clone();
                                    self.pending_char_switch = None;
                                    self.last_game_character = Some(next_char.clone());
                                    self.state.active_character = next_char;
                                    self.auto_load_active_character();
                                    self.version = self.version.wrapping_add(1);
                                }
                            }
                            _ => {
                                self.pending_char_switch = Some((snap.active_character.clone(), 1));
                            }
                        }
                    } else {
                        self.pending_char_switch = None;
                    }
                } else {
                    self.pending_char_switch = None;
                }

                // Only enqueue SyncFromGame when the script-thread bridge is alive (and
                // enqueue() itself coalesces duplicates and bounds queue length).
                if bodysor_bridge::is_alive() {
                    bodysor_bridge::enqueue(BridgeCmd::SyncFromGame);
                }
                self.enforce_forced_outfit(&snap, now);
            }
        }
    }

    /// Normal end-of-tick sampling preserves the timer for held keys.
    #[cfg(windows)]
    fn record_keys(&mut self) {
        for vk in 0..256usize {
            self.keys_prev[vk] = crate::poll::down(vk as u8);
        }
    }

    /// Mode transitions suppress keys already held until they are pressed again.
    #[cfg(windows)]
    fn snapshot_keys(&mut self) {
        self.record_keys();
        self.repeat_vk = None;
        self.pad_repeat = 0;
    }

    /// Returns true on rising edge OR key-repeat for a held key.
    #[cfg(windows)]
    fn key_edge_or_repeat(&mut self, vk: u8, now: Instant) -> bool {
        let down = crate::poll::down(vk);
        let prev = self.keys_prev[vk as usize];
        if down && !prev {
            self.repeat_vk = Some(vk);
            self.repeat_next_at = now + Duration::from_millis(REPEAT_INITIAL_MS);
            return true;
        }
        if down && self.repeat_vk == Some(vk) && now >= self.repeat_next_at {
            self.repeat_next_at = now + Duration::from_millis(REPEAT_STEP_MS);
            return true;
        }
        if !down && self.repeat_vk == Some(vk) {
            self.repeat_vk = None;
        }
        false
    }

    pub fn controller_can_retake_photo(&mut self) -> bool {
        let items_page = match self.tab {
            MainTab::Wardrobe | MainTab::Store | MainTab::Hairstyles | MainTab::Makeup | MainTab::Accessories => true,
            MainTab::FaceDetails => self.face_subtab != FaceSubTab::Morphs,
            _ => false,
        };
        items_page && !self.filtered_items_cached().is_empty()
    }

    pub fn active_list_id(&self) -> Option<scroll::ListId> {
        use scroll::ListId;
        match self.tab {
            MainTab::Wardrobe
            | MainTab::Store
            | MainTab::Hairstyles
            | MainTab::Makeup
            | MainTab::Accessories => Some(ListId::Items),
            MainTab::FaceDetails => {
                if self.face_subtab == FaceSubTab::Morphs {
                    Some(ListId::Sliders)
                } else {
                    Some(ListId::Items)
                }
            }
            MainTab::Outfits => Some(ListId::Outfits),
            MainTab::Body => Some(ListId::Sliders),
            MainTab::SavedCharacters => Some(ListId::Saved),
            MainTab::Settings => Some(ListId::Settings),
            MainTab::Admin => Some(ListId::Admin),
            MainTab::Overview => None,
        }
    }

    /// Raw wheel delta is in 120ths of a notch; trackpads send fractional notches.
    pub fn scroll_list_by_wheel(&mut self, id: scroll::ListId, raw: i32) -> bool {
        let scale = self.last_scale.max(0.5);
        let sc = self.list_scroll_mut(id);
        // One notch moves two rows, limited to a comfortable distance for tall rows.
        let per_notch = (sc.row_h as f32 * 2.0).min(150.0 * scale);
        sc.wheel_px(-(raw as f32) / 120.0 * per_notch)
    }

    #[cfg(windows)]
    pub fn poll_input(&mut self, pads: &mut crate::poll::Pads) {
        use crate::knobs;
        let now = Instant::now();
        let pad_bits = pads.buttons();
        let pad_edge = pad_bits & !self.pad_prev;
        if (pad_edge & 0x0040) != 0
            && self.modal == ModalKind::None
            && !self.category_menu_open
            && self.controller_can_retake_photo()
        {
            if let Some((id, _, _)) = self.item_menu.take() {
                self.request_item_photo_retake(id);
            } else {
                let items = self.filtered_items_cached();
                // Prefer the item under controller focus.
                let focused_row = self.scroll_focus_row.map(|(r, _)| r).or_else(|| {
                    self.focused_hit.and_then(|fi| {
                        self.focus_state.rows.iter().find(|r| r.hits.contains(&fi)).map(|r| r.row)
                    })
                });
                let idx = focused_row.filter(|&r| r < items.len()).unwrap_or(self.item_cursor);
                if let Some(&id) = items.get(idx) {
                    self.item_cursor = idx;
                    self.request_item_photo_retake(id);
                }
            }
            self.version = self.version.wrapping_add(1);
        }
        self.pad_prev = pad_bits;

        // Global open/close key (default F3). Checked before the focus gate so
        // F3 always opens or closes the menu, even when the game is not in front.
        let open_vk = self.state.settings.open_key.clamp(1, 254) as u8;
        let open_down = crate::poll::down(open_vk);
        let latched_open = open_vk == 0x72 && knobs::take_ll_toggle_press();
        if !open_down {
            self.suppress_open_until_release = false;
        }
        if (latched_open || (open_down && !self.open_key_was_down))
            && !self.rebinding_open_key
            && !self.suppress_open_until_release
        {
            if self.open {
                self.execute_hit(HitAction::CloseMenu);
            } else {
                self.open = true;
                self.focus_state.reset = true;
                self.version = self.version.wrapping_add(1);
                knobs::set_bodysor_open(true);
                self.push_camera();
                self.version = self.version.wrapping_add(1);
            }
            self.open_key_was_down = open_down || latched_open;
            self.snapshot_keys();
            return;
        }
        self.open_key_was_down = open_down;

        // Point #4: Gate ALL input on game window focus.
        if !crate::poll::focused() {
            let _ = knobs::take_ll_pressed(0);
            let _ = knobs::take_ll_pressed(1);
            self.dragging_slider = None;
            self.mouse_was_down = false;
            knobs::set_typing(false);
            self.snapshot_keys();
            return;
        }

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
            knobs::set_typing(false);
            self.snapshot_keys();
            return;
        }

        // Key rebinding mode
        if self.rebinding_open_key {
            knobs::set_typing(true);
            if (pad_edge & 0x2000) != 0 {
                self.rebinding_open_key = false;
                knobs::set_typing(false);
                self.version = self.version.wrapping_add(1);
                self.snapshot_keys();
                return;
            }
            for vk in 0x08u8..=0xFEu8 {
                let d = crate::poll::down(vk);
                if d && !self.keys_prev[vk as usize] {
                    if vk != 0x1B {
                        self.state.settings.open_key = u32::from(vk);
                        self.persist();
                        self.toast(
                            format!("Menu key bound to {}", vk_label(u32::from(vk))),
                            false,
                        );
                    }
                    self.rebinding_open_key = false;
                    knobs::set_typing(false);
                    let bound = self.state.settings.open_key.clamp(1, 254) as u8;
                    self.open_key_was_down = crate::poll::down(bound);
                    self.suppress_open_until_release = self.open_key_was_down;
                    self.version = self.version.wrapping_add(1);
                    break;
                }
            }
            let bound = self.state.settings.open_key.clamp(1, 254) as u8;
            self.open_key_was_down = crate::poll::down(bound);
            self.snapshot_keys();
            return;
        }

        // Point #2 & #6 & #7: Mouse coordinates (overlay-local), clicks (knobs::ll_button),
        // hover-preview (debounced on actual movement), and dirty-only repainting.
        if let Some((sx, sy)) = crate::poll::cursor_pos() {
            let (mx, my) = if let Some(at) = knobs::menu_at() {
                (sx - at.0, sy - at.1)
            } else {
                (sx, sy)
            };
            if (mx, my) != self.last_mouse {
                self.last_mouse = (mx, my);
                if self.keyboard_focus_visible {
                    self.keyboard_focus_visible = false;
            self.controller_mode = false;
                    self.version = self.version.wrapping_add(1);
                }
                if self.dragging_slider.is_some() {
                    self.update_slider_drag(mx);
                } else {
                    let new_hov = self.hits.iter().rposition(|h| h.contains(mx, my));
                    if new_hov != self.hovered_hit {
                        self.hovered_hit = new_hov;
                        // Point #6: Hovering a catalog row triggers debounced preview when enabled.
                        if let Some(hi) = new_hov
                            && let Some(hb) = self.hits.get(hi).cloned()
                            && let HitAction::SelectItemRow(idx) = hb.action
                            && self.state.settings.preview_while_browsing
                        {
                            let items = self.filtered_items_cached();
                            if let Some(&id) = items.get(idx) {
                                self.trigger_focus_preview(id);
                            }
                        }
                        self.version = self.version.wrapping_add(1);
                    }
                }
            }
        }

        let on_title = knobs::title_under_mouse();
        let lmb_now = knobs::ll_button(0).unwrap_or_else(|| crate::poll::down(0x01));
        let lmb_latched = knobs::take_ll_pressed(0);
        let lmb = lmb_now || lmb_latched;
        if on_title && lmb && (!self.mouse_was_down || (lmb_latched && !lmb_now)) {
            self.scroll_focus_row = None;
            let (mx, my) = self.last_mouse;
            if self.item_menu.is_some()
                && !self.hits.iter().any(|h| matches!(h.action, HitAction::RetakeItemPhoto(_)) && h.contains(mx, my))
            {
                self.item_menu = None;
                self.version = self.version.wrapping_add(1);
            }
            if let Some(hi) = self.hits.iter().rposition(|h| h.contains(mx, my)) {
                let act = self.hits[hi].action.clone();
                self.pressed_hit = Some(hi);
                self.focused_hit = Some(hi);
                self.version = self.version.wrapping_add(1);
                self.execute_hit(act);
                self.snapshot_keys();
            }
        } else if !lmb && self.mouse_was_down {
            self.dragging_slider = None;
            if self.pressed_hit.take().is_some() {
                self.version = self.version.wrapping_add(1);
            }
        }
        self.mouse_was_down = lmb_now;

        // Camera look via Right Mouse Button drag (never conflicts with left-click menu UI).
        let rmb_now = knobs::ll_button(1).unwrap_or_else(|| crate::poll::down(0x02));
        let rmb_latched = knobs::take_ll_pressed(1);
        let rmb = rmb_now || rmb_latched;
        if on_title && rmb && (!self.rmb_was_down || (rmb_latched && !rmb_now)) && self.modal == ModalKind::None {
            let (mx, my) = self.last_mouse;
            if mx <= self.last_panel_x1 {
                let row = self.hits.iter().rev().find_map(|h| match h.action {
                    HitAction::SelectItemRow(idx) if h.contains(mx, my) => Some(idx),
                    _ => None,
                });
                if let Some(idx) = row {
                    let items = self.filtered_items_cached();
                    if let Some(&id) = items.get(idx) {
                        self.item_cursor = idx;
                        self.item_menu = Some((id, mx, my));
                        self.version = self.version.wrapping_add(1);
                    }
                } else if self.item_menu.take().is_some() {
                    self.version = self.version.wrapping_add(1);
                }
            }
        }
        if on_title && rmb && self.last_mouse.0 > self.last_panel_x1 {
            let (mx, my) = self.last_mouse;
            if self.rmb_was_down {
                let dx = mx - self.rmb_last_pos.0;
                let dy = my - self.rmb_last_pos.1;
                if dx != 0 || dy != 0 {
                    self.cam_yaw = (self.cam_yaw - dx as f32 * 0.35) % 360.0;
                    self.cam_pitch = (self.cam_pitch + dy as f32 * 0.22).clamp(-35.0, 35.0);
                    self.push_camera();
                }
            }
            self.rmb_last_pos = (mx, my);
        }
        self.rmb_was_down = on_title && rmb;

        // Point #3: Wheel and trackpad scrolling by pixels, routed to the active list.
        let raw_wheel = knobs::take_wheel_raw();
        if raw_wheel != 0 {
            if self.category_menu_open && self.modal == ModalKind::None {
                self.last_scroll_input = Some(Instant::now());
                self.dropdown_focus = None;
                if self.scroll_list_by_wheel(scroll::ListId::Categories, raw_wheel) {
                    self.version = self.version.wrapping_add(1);
                }
            } else if self.modal != ModalKind::None {
                // Dialogs do not pass wheel input to the list behind them.
            } else if self.last_mouse.0 > self.last_panel_x1 || self.rmb_was_down {
                self.camera_wheel_rest += raw_wheel;
                let notches = self.camera_wheel_rest / 120;
                if notches != 0 {
                    self.camera_wheel_rest -= notches * 120;
                    let step = if notches > 0 { 0.14 } else { -0.14 };
                    self.cam_zoom = (self.cam_zoom + step).clamp(0.45, 2.6);
                    self.push_camera();
                }
            } else {
                self.last_scroll_input = Some(Instant::now());
                if self.item_menu.take().is_some() {
                    self.version = self.version.wrapping_add(1);
                }
                if let Some(id) = self.active_list_id() {
                    self.scroll_focus_row = None;
                    if self.scroll_list_by_wheel(id, raw_wheel) {
                        self.version = self.version.wrapping_add(1);
                    }
                }
            }
        }

        // Point #4: Text entry for Search or text-input Modals with knobs::set_typing + Backspace repeat.
        let typing_modal = matches!(
            self.modal,
            ModalKind::NewOutfitName
                | ModalKind::RenameOutfit(_)
                | ModalKind::SaveCharName
                | ModalKind::AdminPinEntry
                | ModalKind::AdminSetPin
                | ModalKind::AdminEditPrice(_)
                | ModalKind::ImportOutfitCode
        );
        let typing_active = typing_modal || self.search_focused;
        knobs::set_typing(typing_active);

        if typing_active {
            if typing_modal && (pad_edge & 0x4000) != 0 {
                // Pad X: Paste from clipboard into text modal
                self.controller_mode = true;
                self.keyboard_focus_visible = true;
                self.execute_hit(HitAction::PasteModalText);
                self.version = self.version.wrapping_add(1);
                self.snapshot_keys();
                return;
            }
            if matches!(self.modal, ModalKind::ImportOutfitCode) && (pad_edge & 0x8000) != 0 {
                // Pad Y: Preview imported outfit on character
                self.controller_mode = true;
                self.keyboard_focus_visible = true;
                self.execute_hit(HitAction::PreviewImportedOutfit);
                self.version = self.version.wrapping_add(1);
                self.snapshot_keys();
                return;
            }
            if (pad_edge & (0x2000 | 0x1000)) != 0 {
                let cancel = (pad_edge & 0x2000) != 0;
                if typing_modal {
                    self.execute_hit(if cancel {
                        HitAction::CloseModal
                    } else {
                        HitAction::ConfirmModal
                    });
                } else {
                    if cancel && !self.search_query.is_empty() {
                        self.search_query.clear();
                        self.item_cursor = 0;
                        self.item_scroll.reset();
                    }
                    self.search_focused = false;
                    self.version = self.version.wrapping_add(1);
                }
                knobs::set_typing(false);
                self.snapshot_keys();
                return;
            }
            let shift_held = crate::poll::down(0x10);
            let ctrl_held = crate::poll::down(0x11);
            if typing_modal && ctrl_held && crate::poll::down(0x56) && !self.keys_prev[0x56] {
                if let Some(clip) = clipboard::paste_text() {
                    self.text_buf = clip;
                    self.version = self.version.wrapping_add(1);
                }
                self.snapshot_keys();
                return;
            }
            let bs_fire = self.key_edge_or_repeat(0x08, now);
            if bs_fire {
                let target = if typing_modal {
                    &mut self.text_buf
                } else {
                    &mut self.search_query
                };
                if target.pop().is_some() {
                    self.version = self.version.wrapping_add(1);
                }
            }
            for vk in 0x09u8..=0xDFu8 {
                let d = crate::poll::down(vk);
                let edge = d && !self.keys_prev[vk as usize];
                if !edge {
                    continue;
                }
                match vk {
                    0x0D => {
                        if typing_modal {
                            self.execute_hit(HitAction::ConfirmModal);
                        } else {
                            self.search_focused = false;
                            self.version = self.version.wrapping_add(1);
                        }
                        knobs::set_typing(false);
                        self.snapshot_keys();
                        return;
                    }
                    0x1B => {
                        if typing_modal {
                            self.execute_hit(HitAction::CloseModal);
                        } else {
                            self.search_focused = false;
                            self.version = self.version.wrapping_add(1);
                        }
                        knobs::set_typing(false);
                        self.snapshot_keys();
                        return;
                    }
                    0x20 => {
                        let target = if typing_modal {
                            &mut self.text_buf
                        } else {
                            &mut self.search_query
                        };
                        if target.len() < 48 {
                            target.push(' ');
                            self.version = self.version.wrapping_add(1);
                        }
                    }
                    0x30..=0x39 => {
                        let target = if typing_modal {
                            &mut self.text_buf
                        } else {
                            &mut self.search_query
                        };
                        if target.len() < 48 {
                            target.push(vk as char);
                            self.version = self.version.wrapping_add(1);
                        }
                    }
                    0x41..=0x5A => {
                        let target = if typing_modal {
                            &mut self.text_buf
                        } else {
                            &mut self.search_query
                        };
                        if target.len() < 48 {
                            let ch = if shift_held {
                                vk as char
                            } else {
                                (vk + 32) as char
                            };
                            target.push(ch);
                            self.version = self.version.wrapping_add(1);
                        }
                    }
                    0xBD => {
                        let target = if typing_modal {
                            &mut self.text_buf
                        } else {
                            &mut self.search_query
                        };
                        if target.len() < 48 {
                            target.push(if shift_held { '_' } else { '-' });
                            self.version = self.version.wrapping_add(1);
                        }
                    }
                    _ => {}
                }
            }
            self.record_keys();
            return;
        }

        // Point #5: Full Keyboard & Controller navigation (XInput + Windows.Gaming.Input / DualSense).
        // Read sticks & triggers across both XInput and WGI/DualSense.
        let sticks = pads.sticks();
        let mut stick_dir: u16 = 0;
        let mut stick_any = false;
        if let Some((lx, ly, rx, ry, lt, rt)) = sticks {
            if lx.abs() > 0.25 || ly.abs() > 0.25 || rx.abs() > 0.25 || ry.abs() > 0.25 || lt > 0.15 || rt > 0.15 {
                stick_any = true;
            }
            if ly > 0.45 { stick_dir |= 0x0001; }
            else if ly < -0.45 { stick_dir |= 0x0002; }
            if lx < -0.45 { stick_dir |= 0x0004; }
            else if lx > 0.45 { stick_dir |= 0x0008; }
            // Right-stick camera orbit
            if rx.abs() > 0.08 || ry.abs() > 0.08 {
                self.cam_yaw = (self.cam_yaw + rx * 2.8) % 360.0;
                self.cam_pitch = (self.cam_pitch + ry * 1.6).clamp(-35.0, 35.0);
                self.push_camera();
            }
            // LT / RT smooth camera zoom
            if rt > 0.20 {
                self.cam_zoom = (self.cam_zoom + rt * 0.025).clamp(0.45, 2.5);
                self.push_camera();
            } else if lt > 0.20 {
                self.cam_zoom = (self.cam_zoom - lt * 0.025).clamp(0.45, 2.5);
                self.push_camera();
            }
        }
        let stick_edge = stick_dir & !self.pad_stick_prev;
        self.pad_stick_prev = stick_dir;

        // Instant controller mode detection on ANY button or stick/trigger movement.
        if pad_bits != 0 || stick_any {
            if !self.controller_mode || !self.keyboard_focus_visible {
                self.controller_mode = true;
                self.keyboard_focus_visible = true;
                if self.focused_hit.is_none() {
                    self.focused_hit = self.default_content_focus();
                }
                self.version = self.version.wrapping_add(1);
            }
        }

        // Held D-pad or Left Stick directions repeat with the same timing as keyboard navigation.
        let dpad = (pad_bits & 0x000F) | stick_dir;
        let dir_edge = (pad_edge & 0x000F) | stick_edge;
        let mut pad_nav = pad_edge | stick_edge;
        if dir_edge != 0 {
            self.pad_repeat = dir_edge & dir_edge.wrapping_neg();
            self.pad_repeat_at = now + Duration::from_millis(REPEAT_INITIAL_MS);
        } else if self.pad_repeat != 0 {
            if dpad & self.pad_repeat == 0 {
                self.pad_repeat = 0;
            } else if now >= self.pad_repeat_at {
                pad_nav |= self.pad_repeat;
                self.pad_repeat_at = now + Duration::from_millis(REPEAT_STEP_MS);
            }
        }

        let key_edge = |vk: u8, prev: &[bool; 256]| crate::poll::down(vk) && !prev[vk as usize];
        let any_kb_nav = key_edge(0x25, &self.keys_prev)
            || key_edge(0x26, &self.keys_prev)
            || key_edge(0x27, &self.keys_prev)
            || key_edge(0x28, &self.keys_prev)
            || key_edge(0x09, &self.keys_prev)
            || key_edge(0x0D, &self.keys_prev)
            || key_edge(0x1B, &self.keys_prev)
            || key_edge(0x51, &self.keys_prev)
            || key_edge(0x45, &self.keys_prev);
        if any_kb_nav {
            self.controller_mode = false;
            self.keyboard_focus_visible = true;
        }

        // ShareOutfitResult modal controller shortcuts: X = copy 12-char, Y = copy offline
        if matches!(self.modal, ModalKind::ShareOutfitResult) {
            if (pad_edge & 0x4000) != 0 {
                self.execute_hit(HitAction::CopyShortShareCode);
                self.snapshot_keys();
                return;
            } else if (pad_edge & 0x8000) != 0 {
                self.execute_hit(HitAction::CopyOfflineShareCode);
                self.snapshot_keys();
                return;
            }
        }
        // Esc / Backspace / Pad B: close modal or close menu
        if key_edge(0x1B, &self.keys_prev)
            || key_edge(0x08, &self.keys_prev)
            || (pad_edge & 0x2000) != 0
        {
            if self.modal != ModalKind::None {
                self.execute_hit(HitAction::CloseModal);
            } else if self.item_menu.is_some() {
                self.item_menu = None;
                self.version = self.version.wrapping_add(1);
            } else if self.category_menu_open {
                self.category_menu_open = false;
                self.version = self.version.wrapping_add(1);
            } else {
                self.execute_hit(HitAction::CloseMenu);
            }
            self.snapshot_keys();
            return;
        }

        // Enter / Space / Pad A: activate focused control or confirm modal
        if key_edge(0x0D, &self.keys_prev)
            || key_edge(0x20, &self.keys_prev)
            || (pad_edge & 0x1000) != 0
        {
            if self.modal != ModalKind::None {
                self.execute_hit(HitAction::ConfirmModal);
            } else if !self.focus_is_stale()
                && self.focus_state.pending_row.is_none()
                && let Some(fi) = self.focused_hit
                && let Some(hb) = self.hits.get(fi).cloned()
            {
                if let HitAction::DragSlider { .. } = hb.action {
                    // Sliders are adjusted with Left/Right; confirming keeps the current value.
                } else {
                    self.execute_hit(hb.action);
                }
            }
            self.snapshot_keys();
            return;
        }

        // Tab switching: Q / E or Pad LB / RB (when no modal is open)
        if self.modal == ModalKind::None {
            let has_cats = matches!(
                self.tab,
                MainTab::Wardrobe | MainTab::Store | MainTab::Hairstyles | MainTab::Makeup | MainTab::Accessories
            );
            if has_cats && ((pad_edge & 0x0100) != 0 || (pad_edge & 0x0200) != 0) {
                let dir = if (pad_edge & 0x0100) != 0 { -1 } else { 1 };
                self.execute_hit(HitAction::StepCategory(dir));
                self.snapshot_keys();
                return;
            }
            let prev_tab = key_edge(0x51, &self.keys_prev) || (!has_cats && (pad_edge & 0x0100) != 0); // Q / LB
            let next_tab = key_edge(0x45, &self.keys_prev) || (!has_cats && (pad_edge & 0x0200) != 0); // E / RB
            if prev_tab {
                let pos = MainTab::ALL
                    .iter()
                    .position(|&t| t == self.tab)
                    .unwrap_or(0);
                let prev_t = MainTab::ALL[(pos + MainTab::ALL.len() - 1) % MainTab::ALL.len()];
                self.execute_hit(HitAction::SelectTab(prev_t));
                self.snapshot_keys();
                return;
            } else if next_tab {
                let pos = MainTab::ALL
                    .iter()
                    .position(|&t| t == self.tab)
                    .unwrap_or(0);
                let next_t = MainTab::ALL[(pos + 1) % MainTab::ALL.len()];
                self.execute_hit(HitAction::SelectTab(next_t));
                self.snapshot_keys();
                return;
            }

            // Camera rotate ([ / ] or Pad X / Y) and zoom (PageUp / PageDown)
            if self.key_edge_or_repeat(0xDB, now) || (pad_edge & 0x4000) != 0 {
                self.execute_hit(HitAction::CameraYaw(-15.0));
            } else if self.key_edge_or_repeat(0xDD, now) || (pad_edge & 0x8000) != 0 {
                self.execute_hit(HitAction::CameraYaw(15.0));
            } else if self.key_edge_or_repeat(0x21, now) {
                self.execute_hit(HitAction::CameraZoom(0.15));
            } else if self.key_edge_or_repeat(0x22, now) {
                self.execute_hit(HitAction::CameraZoom(-0.15));
            }
        }

        if self.focus_is_stale() {
            self.record_keys();
            return;
        }

        // Focused slider Left / Right adjustment with key repeat!
        let focused_slider = self.focused_hit.and_then(|fi| {
            self.hits.get(fi).and_then(|hb| match hb.action {
                HitAction::DragSlider { target, .. } => Some(target),
                _ => None,
            })
        });

        let up = self.key_edge_or_repeat(0x26, now) || (pad_nav & 0x0001) != 0;
        let down = self.key_edge_or_repeat(0x28, now) || (pad_nav & 0x0002) != 0;
        let left = self.key_edge_or_repeat(0x25, now) || (pad_nav & 0x0004) != 0;
        let right = self.key_edge_or_repeat(0x27, now) || (pad_nav & 0x0008) != 0;
        let tab_key = self.key_edge_or_repeat(0x09, now);

        if let Some(target) = focused_slider {
            if left {
                self.step_slider_by_delta(target, -1.0);
            } else if right {
                self.step_slider_by_delta(target, 1.0);
            } else if up {
                self.step_focus(NavDir::Up);
            } else if down {
                self.step_focus(NavDir::Down);
            } else if tab_key {
                self.step_focus(if shift { NavDir::Prev } else { NavDir::Next });
            }
        } else if up {
            self.step_focus(NavDir::Up);
        } else if down {
            self.step_focus(NavDir::Down);
        } else if left {
            self.step_focus(NavDir::Left);
        } else if right {
            self.step_focus(NavDir::Right);
        } else if tab_key {
            self.step_focus(if shift { NavDir::Prev } else { NavDir::Next });
        }

        for vk in 0..256usize {
            self.keys_prev[vk] = crate::poll::down(vk as u8);
        }
    }

    fn focus_is_stale(&self) -> bool {
        self.hits.is_empty()
            || self.focus_state.reset
            || self.focus_state.context != self.focus_context()
    }

    pub fn paint(&mut self, width: u32, height: u32, fonts: &StudioFonts) -> Layers {
        let paint_t0 = Instant::now();
        let preview_after_scroll = self.focus_state.pending_row.is_some();
        self.begin_focus_paint();
        self.hits.clear();
        self.painted_list_clip = None;
        self.last_scale = fonts.scale;
        let s = fonts.scale;
        let mut cv = Canvas::new(width, height);
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;

        // Left-anchored studio panel so the character stands unobstructed on the right.
        let margin = sc(22.0, s);
        // Responsive width: sleek 43% at 1080p/1440p/4K, capped cleanly on ultrawide.
        let max_w = sc(860.0, s).min((width as i32 - margin * 2).max(sc(660.0, s)));
        let panel_w = ((width as f32 * 0.43).round() as i32).clamp(sc(660.0, s), max_w);
        let panel_h = (height as i32 - margin * 2).max(sc(520.0, s));
        let px = margin;
        let py = margin;
        let radius = sc(16.0, s) as f32;

        // Soft outer shadow, dark panel fill, and red neon glow border (game view stays clear!).
        for (k, a) in [(12.0, 14u8), (7.0, 22), (3.0, 32)] {
            let e = sc(k, s);
            fill_round(&mut cv, px - e, py - e + sc(4.0, s), panel_w + e * 2, panel_h + e * 2, radius + e as f32, [0, 0, 0, a]);
        }
        fill_round(&mut cv, px, py, panel_w, panel_h, radius, BG_PANEL);
        draw_neon_border(&mut cv, px, py, panel_w, panel_h, radius, s, true);

        let hdr_h = sc(68.0, s);
        let pad = sc(22.0, s);

        let who = self.state.active_character.display_name();
        let bal = self.state.wallet_balance;
        let bal_txt = if self.state.settings.free_mode {
            format!("{who}   ·   Free mode")
        } else {
            format!("{who}   ·   ${}", money(bal))
        };
        let who_x = px + sidebar::width(width, height, s, panel_w) + sc(12.0, s);
        cv.text(&fonts.small, who_x, baseline_center(py, hdr_h, &fonts.small), &bal_txt, TEXT_SEC);

        // Header right: close, and the "Preview while browsing" switch.
        let close_w = sc(36.0, s);
        let close_x = px + panel_w - pad + sc(6.0, s) - close_w;
        let close_y = py + (hdr_h - close_w) / 2;
        let close_hov = mx >= close_x && mx < close_x + close_w && my >= close_y && my < close_y + close_w;
        if close_hov {
            fill_round(&mut cv, close_x, close_y, close_w, close_w, sc(10.0, s) as f32, BG_HOVER);
        }
        draw_glyph(&mut cv, Glyph::Close, (close_x + close_w / 2) as f32, (close_y + close_w / 2) as f32, sc(14.0, s) as f32, if close_hov { TEXT_PRI } else { TEXT_SEC });
        self.hits.push(HitBox { x0: close_x, y0: close_y, x1: close_x + close_w, y1: close_y + close_w, action: HitAction::CloseMenu });

        let pwb_on = self.state.settings.preview_while_browsing;
        let sw_w = sc(36.0, s);
        let sw_h = sc(20.0, s);
        let lbl = "Preview while browsing";
        let lbl_w = fonts.small.measure(lbl) as i32;
        let sw_x = close_x - sc(14.0, s) - sw_w;
        let sw_y = py + (hdr_h - sw_h) / 2;
        let lbl_x = sw_x - sc(10.0, s) - lbl_w;
        let pwb_hov = mx >= lbl_x - sc(6.0, s) && mx < sw_x + sw_w + sc(4.0, s) && my >= close_y && my < close_y + close_w;
        cv.text(&fonts.small, lbl_x, baseline_center(py, hdr_h, &fonts.small), lbl, if pwb_hov || pwb_on { TEXT_PRI } else { TEXT_SEC });
        draw_switch(&mut cv, pwb_on, sw_x, sw_y, sw_w, sw_h);
        self.hits.push(HitBox { x0: lbl_x - sc(6.0, s), y0: close_y, x1: sw_x + sw_w + sc(4.0, s), y1: close_y + close_w, action: HitAction::TogglePreviewWhileBrowsing });

        let header_line_x = px + sidebar::width(width, height, s, panel_w) + sc(12.0, s);
        fill_rect(&mut cv, header_line_x, py + hdr_h, px + panel_w - pad - header_line_x, 1, HAIRLINE);

        // Standalone navigation panel with the brand at the top.
        let body_y = py + hdr_h + 1;
        let body_h = (py + panel_h - body_y - sc(12.0, s)).max(sc(200.0, s));
        let rail_w = sidebar::width(width, height, s, panel_w);
        self.paint_sidebar(&mut cv, width, height, px, py, panel_w, panel_h, fonts);

        // Main page content area
        let cx = px + rail_w + sc(12.0, s);
        let cy = body_y + sc(20.0, s);
        let cw = (px + panel_w - cx - sc(24.0, s)).max(sc(200.0, s));
        let ch = (body_h - sc(if self.controller_mode { 92.0 } else { 28.0 }, s)).max(sc(160.0, s));

        self.panel_bottom = py + panel_h;
        self.last_panel_x1 = px + panel_w;
        self.focus_state.content_start = self.hits.len();
        match self.tab {
            MainTab::Overview => self.paint_overview(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Wardrobe
            | MainTab::Store
            | MainTab::Hairstyles
            | MainTab::Makeup
            | MainTab::Accessories => {
                self.paint_catalog_page(&mut cv, cx, cy, cw, ch, fonts);
            }
            MainTab::Outfits => self.paint_outfits(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Body => self.paint_body_page(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::FaceDetails => self.paint_face_page(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::SavedCharacters => self.paint_saved_characters(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Settings => self.paint_settings(&mut cv, cx, cy, cw, ch, fonts),
            MainTab::Admin => self.paint_admin(&mut cv, cx, cy, cw, ch, fonts),
        }

        self.end_list_rows();
        self.focus_state.content_end = self.hits.len();
        self.paint_sidebar_tooltip(&mut cv, fonts);

        if self.category_menu_open {
            self.paint_category_menu(&mut cv, fonts);
        }
        if let Some((id, ax, ay)) = self.item_menu {
            let s = fonts.scale;
            let mw = sc(170.0, s);
            let mh = sc(44.0, s);
            let x = ax.min(self.last_panel_x1 - mw - sc(8.0, s)).max(sc(8.0, s));
            let y = ay.min(height as i32 - mh - sc(8.0, s)).max(sc(8.0, s));
            draw_neon_border(&mut cv, x, y, mw, mh, sc(10.0, s) as f32, s, false);
            fill_round(&mut cv, x, y, mw, mh, sc(10.0, s) as f32, BG_CARD);
            stroke_round(&mut cv, x, y, mw, mh, sc(10.0, s) as f32, 1.0, RED);
            let (mx, my) = self.last_mouse;
            let hov = mx >= x && mx < x + mw && my >= y && my < y + mh;
            if hov {
                fill_round(&mut cv, x + sc(4.0, s), y + sc(4.0, s), mw - sc(8.0, s), mh - sc(8.0, s), sc(8.0, s) as f32, BG_HOVER);
            }
            cv.text(&fonts.body, x + sc(16.0, s), baseline_center(y, mh, &fonts.body), "Retake photo", TEXT_PRI);
            self.hits.push(HitBox { x0: x, y0: y, x1: x + mw, y1: y + mh, action: HitAction::RetakeItemPhoto(id) });
        }

        // Floating camera bar over the lower character area.
        {
            let bh = sc(44.0, s);
            let presets = [
                (CameraPreset::FullBody, "Full"),
                (CameraPreset::Front, "Front"),
                (CameraPreset::Side, "Side"),
                (CameraPreset::Back, "Back"),
                (CameraPreset::FaceCloseUp, "Face"),
            ];
            let mut pw = Vec::new();
            for (_, lbl) in presets {
                pw.push(fonts.small.measure(lbl) as i32 + sc(24.0, s));
            }
            let ib = sc(36.0, s);
            let inner_pad = sc(6.0, s);
            let bar_w: i32 = pw.iter().sum::<i32>() + ib * 4 + sc(28.0, s) + inner_pad * 2;
            let area_x0 = px + panel_w;
            let bx = area_x0 + ((width as i32 - area_x0) - bar_w) / 2;
            let by = height as i32 - margin - bh;
            let bx = bx.max(area_x0 + sc(12.0, s));
            for (k, a) in [(6.0, 14u8), (3.0, 22)] {
                let e = sc(k, s);
                fill_round(&mut cv, bx - e, by - e + sc(3.0, s), bar_w + e * 2, bh + e * 2, bh as f32 / 2.0 + e as f32, [0, 0, 0, a]);
            }
            fill_round(&mut cv, bx, by, bar_w, bh, bh as f32 / 2.0, [16, 16, 18, 236]);
            stroke_round(&mut cv, bx, by, bar_w, bh, bh as f32 / 2.0, 1.0, [255, 255, 255, 20]);
            let mut ix = bx + inner_pad;
            let iy = by + (bh - ib) / 2;
            let icon_btn = |cv: &mut Canvas, hits: &mut Vec<HitBox>, ix: i32, g: Glyph, action: HitAction| {
                let hov = mx >= ix && mx < ix + ib && my >= iy && my < iy + ib;
                if hov {
                    fill_round(cv, ix, iy, ib, ib, ib as f32 / 2.0, BG_HOVER);
                }
                draw_glyph(cv, g, (ix + ib / 2) as f32, (iy + ib / 2) as f32, sc(16.0, s) as f32, if hov { TEXT_PRI } else { TEXT_SEC });
                hits.push(HitBox { x0: ix, y0: iy, x1: ix + ib, y1: iy + ib, action });
            };
            icon_btn(&mut cv, &mut self.hits, ix, Glyph::RotateLeft, HitAction::CameraYaw(-25.0));
            ix += ib;
            icon_btn(&mut cv, &mut self.hits, ix, Glyph::RotateRight, HitAction::CameraYaw(25.0));
            ix += ib + sc(6.0, s);
            fill_rect(&mut cv, ix, by + sc(13.0, s), 1, bh - sc(26.0, s), [255, 255, 255, 28]);
            ix += sc(8.0, s);
            for (k, (preset, lbl)) in presets.iter().enumerate() {
                let w_p = pw[k];
                let active = self.cam_preset == *preset;
                let hov = mx >= ix && mx < ix + w_p && my >= iy && my < iy + ib;
                if active {
                    fill_round(&mut cv, ix, iy, w_p, ib, ib as f32 / 2.0, RED);
                } else if hov {
                    fill_round(&mut cv, ix, iy, w_p, ib, ib as f32 / 2.0, [255, 255, 255, 14]);
                }
                let tw = fonts.small.measure(lbl) as i32;
                cv.text(&fonts.small, ix + (w_p - tw) / 2, baseline_center(iy, ib, &fonts.small), lbl, if active { TEXT_PRI } else { TEXT_SEC });
                self.hits.push(HitBox { x0: ix, y0: iy, x1: ix + w_p, y1: iy + ib, action: HitAction::SelectCameraPreset(*preset) });
                ix += w_p;
            }
            ix += sc(6.0, s);
            fill_rect(&mut cv, ix, by + sc(13.0, s), 1, bh - sc(26.0, s), [255, 255, 255, 28]);
            ix += sc(8.0, s);
            icon_btn(&mut cv, &mut self.hits, ix, Glyph::Minus, HitAction::CameraZoom(-0.15));
            ix += ib;
            icon_btn(&mut cv, &mut self.hits, ix, Glyph::Plus, HitAction::CameraZoom(0.15));
        }


        // Controller button hints bar (shown immediately when controller input is active)
        if self.controller_mode {
            let line_h = sc(28.0, s);
            let bar_x = px + rail_w + sc(12.0, s);
            let bar_w = px + panel_w - sc(24.0, s) - bar_x;
            let has_cats = matches!(
                self.tab,
                MainTab::Wardrobe | MainTab::Store | MainTab::Hairstyles | MainTab::Makeup | MainTab::Accessories
            );
            let on_slider = self.focused_hit.and_then(|fi| self.hits.get(fi)).is_some_and(|h| matches!(h.action, HitAction::DragSlider { .. }));
            let can_retake = self.controller_can_retake_photo();
            let hints: Vec<(&str, &str)> = match self.modal {
                ModalKind::ImportOutfitCode => vec![
                    ("A", "Import"), ("B", "Cancel"), ("X", "Paste"), ("Y", "Preview"),
                ],
                ModalKind::ShareOutfitResult => vec![
                    ("X", "Copy 12-char"), ("Y", "Copy offline"), ("A", "Done"), ("B", "Close"),
                ],
                ModalKind::None if self.item_menu.is_some() => vec![
                    ("LS click", "Retake photo"), ("B", "Close"),
                ],
                ModalKind::None if on_slider => vec![
                    ("LS / D-Pad", "Adjust"), ("B", "Close"), ("RS", "Camera"), ("LT/RT", "Zoom"),
                ],
                ModalKind::None if can_retake && !self.category_menu_open => {
                    let mut h = vec![("A", "Select"), ("B", "Back")];
                    if has_cats { h.push(("LB/RB", "Category")); }
                    h.push(("LS click", "Retake photo"));
                    h.extend([("LS", "Move"), ("RS", "Camera"), ("LT/RT", "Zoom")]);
                    h
                }
                ModalKind::None if has_cats => vec![
                    ("A", "Select"), ("B", "Back"), ("LB/RB", "Category"), ("LS", "Move"), ("RS", "Camera"), ("LT/RT", "Zoom"),
                ],
                ModalKind::None => vec![
                    ("A", "Select"), ("B", "Back"), ("LB/RB", "Tab"), ("LS", "Move"), ("RS", "Camera"), ("LT/RT", "Zoom"),
                ],
                _ => vec![
                    ("A", "Confirm"), ("B", "Cancel"), ("X", "Paste"),
                ],
            };
            // Wrap hints within the content column so the sidebar stays separate.
            let mut placed: Vec<(&str, &str, i32, i32)> = Vec::new();
            let mut hx = bar_x + sc(10.0, s);
            let mut line = 0;
            for (key_lbl, desc_lbl) in hints {
                let kw = fonts.small.measure(key_lbl) as i32 + sc(12.0, s);
                let dw = fonts.small.measure(desc_lbl) as i32;
                if hx + kw + sc(5.0, s) + dw > bar_x + bar_w - sc(10.0, s)
                    && hx > bar_x + sc(10.0, s)
                {
                    line += 1;
                    hx = bar_x + sc(10.0, s);
                }
                placed.push((key_lbl, desc_lbl, hx, line));
                hx += kw + sc(5.0, s) + dw + sc(14.0, s);
            }
            // Balance two lines so the last line doesn't hold only a couple of hints.
            if line == 1 {
                let widths: Vec<i32> = placed.iter()
                    .map(|&(k, d, _, _)| fonts.small.measure(k) + sc(12.0, s) + sc(5.0, s) + fonts.small.measure(d))
                    .collect();
                let gap = sc(14.0, s);
                let total: i32 = widths.iter().sum::<i32>() + gap * (widths.len().saturating_sub(1) as i32);
                let mut best = 1;
                let mut best_diff = i32::MAX;
                let mut acc = 0;
                for split in 1..widths.len() {
                    acc += widths[split - 1] + if split > 1 { gap } else { 0 };
                    let rest = total - acc - gap;
                    if (acc - rest).abs() < best_diff {
                        best_diff = (acc - rest).abs();
                        best = split;
                    }
                }
                let mut xh = bar_x + sc(10.0, s);
                for (i, p) in placed.iter_mut().enumerate() {
                    if i == best {
                        xh = bar_x + sc(10.0, s);
                    }
                    p.2 = xh;
                    p.3 = if i < best { 0 } else { 1 };
                    xh += widths[i] + gap;
                }
            }
            let bar_h = line_h * (line + 1) + sc(4.0, s);
            let bar_y = py + panel_h - bar_h - sc(12.0, s);
            fill_round(&mut cv, bar_x, bar_y, bar_w, bar_h, sc(10.0, s) as f32, BG_SURFACE);
            stroke_round(&mut cv, bar_x, bar_y, bar_w, bar_h, sc(10.0, s) as f32, 1.0, HAIRLINE);
            let badge_h = sc(20.0, s);
            for (key_lbl, desc_lbl, hx, line) in placed {
                let ly = bar_y + sc(2.0, s) + line * line_h;
                let badge_y = ly + (line_h - badge_h) / 2;
                let base = sidebar::text_baseline(ly, line_h, &fonts.small);
                let kw = fonts.small.measure(key_lbl) as i32 + sc(12.0, s);
                fill_round(&mut cv, hx, badge_y, kw, badge_h, sc(5.0, s) as f32, BG_ELEVATED);
                stroke_round(&mut cv, hx, badge_y, kw, badge_h, sc(5.0, s) as f32, 1.0, [255, 255, 255, 36]);
                cv.text(&fonts.small, hx + sc(6.0, s), base, key_lbl, TEXT_PRI);
                cv.text(&fonts.small, hx + kw + sc(5.0, s), base, desc_lbl, TEXT_SEC);
            }
        }
        // Toast banner
        if let Some((ref msg, is_err, _)) = self.toast {
            let toast_left = px + rail_w + sc(12.0, s);
            let toast_area = px + panel_w - sc(24.0, s) - toast_left;
            let tw = (fonts.body.measure(msg) as i32 + sc(28.0, s)).min(toast_area);
            let th = sc(36.0, s);
            let tx = toast_left + (toast_area - tw) / 2;
            let ty = py + panel_h - th - sc(if self.controller_mode { 84.0 } else { 20.0 }, s);
            fill_round(
                &mut cv,
                tx,
                ty,
                tw,
                th,
                (th as f32) / 2.0,
                if is_err { RED_DIM } else { BG_ELEVATED },
            );
            stroke_round(
                &mut cv,
                tx,
                ty,
                tw,
                th,
                (th as f32) / 2.0,
                1.0,
                if is_err { [220, 70, 80, 140] } else { [255, 255, 255, 22] },
            );
            draw_text_clipped(
                &mut cv,
                &fonts.body,
                tx + sc(14.0, s),
                baseline_center(ty, th, &fonts.body),
                tw - sc(24.0, s),
                msg,
                TEXT_PRI,
            );
        }

        // Modal dialog overlay
        self.focus_state.modal_start = self.hits.len();
        if self.modal != ModalKind::None {
            self.paint_modal(&mut cv, px, py, panel_w, panel_h, fonts);
        }
        self.end_focus_paint(&mut cv);
        if preview_after_scroll && self.modal == ModalKind::None {
            self.resolve_pending_list_preview();
        }

        let paint_ms = paint_t0.elapsed().as_secs_f32() * 1000.0;
        self.paint_ms_avg = if self.paint_ms_avg <= 0.0 {
            paint_ms
        } else {
            self.paint_ms_avg * 0.85 + paint_ms * 0.15
        };
        if paint_ms > self.paint_ms_max {
            self.paint_ms_max = paint_ms;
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

    fn paint_modal(
        &mut self,
        cv: &mut Canvas,
        px: i32,
        py: i32,
        pw: i32,
        ph: i32,
        fonts: &StudioFonts,
    ) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        fill_round(cv, px, py, pw, ph, sc(16.0, s) as f32, MODAL_SCRIM);
        // Dim only the sidebar extensions above and below the main panel.
        let (sx0, sy0, sx1, sy1) = self.sidebar_rect;
        for yy in (sy0..py).chain((py + ph)..sy1) {
            for xx in sx0..sx1 {
                if xx < 0 || yy < 0 || xx >= cv.w || yy >= cv.h {
                    continue;
                }
                let at = ((yy * cv.w + xx) * 4) as usize;
                let alpha = cv.px[at + 3] as u32;
                if alpha > 0 {
                    // Preserve the sidebar's antialiased outer silhouette.
                    for (k, c) in [6u32, 6, 8].iter().enumerate() {
                        let m = 176 * alpha / 255;
                        cv.px[at + k] = ((c * m + cv.px[at + k] as u32 * (255 - m)) / 255) as u8;
                    }
                }
            }
        }
        let is_import = matches!(self.modal, ModalKind::ImportOutfitCode);
        let is_share = matches!(self.modal, ModalKind::ShareOutfitResult);
        let mw = sc(if is_import || is_share { 460.0 } else { 390.0 }, s).min(pw - sc(32.0, s));
        let mh = sc(if is_import { 320.0 } else if is_share { 280.0 } else { 216.0 }, s);
        let x = px + (pw - mw) / 2;
        let y = py + (ph - mh) / 2;
        fill_round(cv, x, y, mw, mh, sc(16.0, s) as f32, BG_PANEL);
        draw_neon_border(cv, x, y, mw, mh, sc(16.0, s) as f32, s, false);

        let (title, desc, has_input, confirm_lbl) = match &self.modal {
            ModalKind::ConfirmPurchaseItem(id) => {
                let name = self
                    .catalog
                    .get(*id)
                    .map_or("Item".to_string(), |i| i.display_name());
                let price = self.catalog.get(*id).map_or(0, |i| i.base_price);
                (
                    "Confirm purchase".to_string(),
                    format!(
                        "Buy '{name}' for ${}? (Balance: ${})",
                        money(price),
                        money(self.state.wallet_balance)
                    ),
                    false,
                    "Confirm buy",
                )
            }
            ModalKind::ConfirmPurchaseOutfit(oid) => {
                let name = self
                    .catalog
                    .outfit_by_id(oid)
                    .map_or("Outfit".to_string(), |o| o.name.clone());
                let price = outfit_effective_price(&self.state, &self.catalog, oid);
                (
                    "Confirm outfit purchase".to_string(),
                    format!(
                        "Buy '{name}' for ${}? (Balance: ${})",
                        money(price),
                        money(self.state.wallet_balance)
                    ),
                    false,
                    "Confirm buy",
                )
            }
            ModalKind::ConfirmBuyAll(scope) => {
                let (ids, cost) = self.buy_all_quote(*scope);
                let what = match scope {
                    0 => "in this category",
                    1 => "in this section",
                    _ => "in the whole catalog",
                };
                (
                    "Buy everything?".to_string(),
                    format!(
                        "Unlock {} pieces {what} for ${}? Your balance is ${}. Nothing is worn until you choose it.",
                        ids.len(),
                        money(cost),
                        money(self.state.wallet_balance)
                    ),
                    false,
                    "Buy all",
                )
            }
            ModalKind::NewOutfitName => (
                "Save to clothing bag".to_string(),
                "Enter a name for your custom outfit:".to_string(),
                true,
                "Save",
            ),
            ModalKind::RenameOutfit(_) => (
                "Rename custom outfit".to_string(),
                "Enter a new name:".to_string(),
                true,
                "Rename",
            ),
            ModalKind::SaveCharName => (
                "Save current look".to_string(),
                "Enter a name for this saved look:".to_string(),
                true,
                "Save",
            ),
            ModalKind::AdminPinEntry => (
                "Unlock management".to_string(),
                "Enter your local Management PIN:".to_string(),
                true,
                "Unlock",
            ),
            ModalKind::AdminSetPin => (
                "Set management PIN".to_string(),
                "Enter 4-16 characters, or leave blank to use no PIN:".to_string(),
                true,
                "Save PIN",
            ),
            ModalKind::AdminEditPrice(_) => (
                "Edit item price".to_string(),
                "Enter new store price in dollars:".to_string(),
                true,
                "Update",
            ),
            ModalKind::ImportOutfitCode => (
                "Import outfit code".to_string(),
                "Paste a 12-character share code or a BSOR1- offline code:".to_string(),
                true,
                "Import",
            ),
            ModalKind::ShareOutfitResult => (
                "Share outfit code".to_string(),
                if self.share_publish_pending {
                    "Creating a 12-character share code...".to_string()
                } else if let Some((ref name, ref short, _, _)) = self.last_shared_code {
                    if !short.is_empty() {
                        format!("Share code for \"{name}\" (copied, valid 180 days):")
                    } else {
                        format!("Offline code for \"{name}\" (copied to clipboard):")
                    }
                } else {
                    "Outfit share code:".to_string()
                },
                false,
                "Done",
            ),
            ModalKind::None => return,
        };

        let pad = sc(16.0, s);
        draw_text_clipped(cv, &fonts.heading, x + pad, y + sc(32.0, s), mw - pad * 2, &title, TEXT_PRI);
        let desc_w = mw - pad * 2;
        let mut line = String::new();
        let mut lines: Vec<String> = Vec::new();
        for word in desc.split_whitespace() {
            let trial = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if fonts.small.measure(&trial) as i32 > desc_w && !line.is_empty() {
                lines.push(line);
                line = word.to_string();
            } else {
                line = trial;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        for (i, ln) in lines.iter().take(3).enumerate() {
            cv.text(&fonts.small, x + pad, y + sc(56.0, s) + i as i32 * sc(18.0, s), ln, TEXT_SEC);
        }

        if has_input {
            let iy = y + sc(72.0, s) + (lines.len().saturating_sub(1).min(2) as i32) * sc(18.0, s);
            let ih = sc(32.0, s);
            let paste_w = if is_import { sc(68.0, s) } else { 0 };
            let iw = mw - pad * 2 - if is_import { paste_w + sc(8.0, s) } else { 0 };
            fill_round(cv, x + pad, iy, iw, ih, sc(8.0, s) as f32, BG_SURFACE);
            stroke_round(cv, x + pad, iy, iw, ih, sc(8.0, s) as f32, 1.0, [255, 255, 255, 28]);
            let disp = if matches!(
                self.modal,
                ModalKind::AdminPinEntry | ModalKind::AdminSetPin
            ) {
                "*".repeat(self.text_buf.len())
            } else {
                self.text_buf.clone()
            };
            draw_text_clipped(cv, &fonts.body, x + pad + sc(10.0, s), baseline_center(iy, ih, &fonts.body), iw - sc(20.0, s), &format!("{disp}_"), TEXT_PRI);
            if is_import {
                let px_btn = x + pad + iw + sc(8.0, s);
                draw_quiet_button(
                    cv, &mut self.hits, &fonts.small,
                    px_btn, iy, paste_w, ih, "Paste",
                    mx >= px_btn && mx < px_btn + paste_w && my >= iy && my < iy + ih,
                    TEXT_PRI, HitAction::PasteModalText,
                );
                // Live decoded preview box (owned vs missing pieces before applying)
                let box_y = iy + ih + sc(12.0, s);
                let box_h = sc(94.0, s);
                fill_round(cv, x + pad, box_y, mw - pad * 2, box_h, sc(10.0, s) as f32, BG_SURFACE);
                stroke_round(cv, x + pad, box_y, mw - pad * 2, box_h, sc(10.0, s) as f32, 1.0, HAIRLINE);
                // Trigger non-blocking background lookup when a valid 12-char code is entered
                let trimmed = self.text_buf.trim().to_string();
                let resolved_payload: Result<Option<bodysor_core::share::SharePayload>, String> = if trimmed.is_empty() {
                    Ok(None)
                } else if trimmed.starts_with(bodysor_core::share::OFFLINE_PREFIX) || trimmed.starts_with("bsor1-") {
                    bodysor_core::share::decode_offline_code(&trimmed).map(Some).map_err(|e| e.user_message())
                } else if let Some(norm) = bodysor_core::share::normalize_short_code(&trimmed) {
                    if self.share_lookup_code != norm {
                        self.share_lookup_code = norm.clone();
                        self.share_lookup_pending = true;
                        self.share_lookup_result = None;
                        let url = if self.state.settings.share_backend_url.trim().is_empty() {
                            bodysor_core::share::DEFAULT_SHARE_BACKEND_URL.to_string()
                        } else {
                            self.state.settings.share_backend_url.clone()
                        };
                        share_http::resolve_async(url, norm);
                    }
                    if self.share_lookup_pending {
                        Ok(None)
                    } else if let Some((ref c, ref r)) = self.share_lookup_result && c == &self.share_lookup_code {
                        r.clone().map(Some)
                    } else {
                        Ok(None)
                    }
                } else {
                    Err("Enter a 12-character code (XXXX-XXXX-XXXX) or a BSOR1- offline code.".to_string())
                };
                match resolved_payload {
                    Ok(Some(payload)) => {
                        let total = payload.items.len();
                        let owned_n = payload.items.iter().filter(|id| self.state.owned_items.contains(id)).count();
                        let missing_n = total.saturating_sub(owned_n);
                        let missing_cost: u64 = payload.items.iter().filter(|id| !self.state.owned_items.contains(id)).filter_map(|id| self.catalog.get(*id)).map(|i| u64::from(i.base_price)).sum();
                        let head = format!("{}  ·  {}", payload.name, payload.character.display_name());
                        draw_text_clipped(cv, &fonts.heading, x + pad + sc(12.0, s), box_y + sc(24.0, s), mw - pad * 2 - sc(24.0, s), &head, TEXT_PRI);
                        let status = if missing_n == 0 {
                            format!("All {total} pieces owned — ready to preview or import.")
                        } else {
                            format!("{owned_n}/{total} pieces owned  ·  {missing_n} missing (${missing_cost})")
                        };
                        let col = if missing_n == 0 { GREEN } else { AMBER };
                        draw_text_clipped(cv, &fonts.small, x + pad + sc(12.0, s), box_y + sc(46.0, s), mw - pad * 2 - sc(24.0, s), &status, col);
                        // mini_thumb_strip: show up to 6 piece thumbnails inside the import preview box
                        let mut mtx = x + pad + sc(12.0, s);
                        let mty = box_y + sc(58.0, s);
                        let msz = sc(24.0, s);
                        for &pid in payload.items.iter().take(6) {
                            if let Some(pitem) = self.catalog.get(pid).cloned() {
                                let pcat = self.catalog.categories.iter().find(|c| c.index == pitem.cat);
                                let plbl = pcat.map_or("", |c| c.label_for(payload.character.gender()));
                                let psec = pcat.map_or(bodysor_core::catalog::SectionKind::Clothing, |c| c.section);
                                item_thumbs::draw_item_thumb(cv, &mut self.item_thumbs, &pitem, plbl, psec, mtx, mty, msz, sc(5.0, s) as f32);
                                stroke_round(cv, mtx, mty, msz, msz, sc(5.0, s) as f32, 1.0, [255, 255, 255, 22]);
                                mtx += msz + sc(6.0, s);
                            }
                        }
                    }
                    Ok(None) => {
                        let msg = if self.share_lookup_pending {
                            format!("Looking up {}...", bodysor_core::share::format_short_code(&self.share_lookup_code))
                        } else {
                            "Paste a 12-character code or BSOR1- code to preview before importing.".to_string()
                        };
                        draw_text_clipped(cv, &fonts.small, x + pad + sc(12.0, s), box_y + sc(46.0, s), mw - pad * 2 - sc(24.0, s), &msg, TEXT_SEC);
                    }
                    Err(msg) => {
                        draw_text_clipped(cv, &fonts.small, x + pad + sc(12.0, s), box_y + sc(46.0, s), mw - pad * 2 - sc(24.0, s), &msg, AMBER);
                    }
                }
            }
        }

        if is_share {
            let box_y = y + sc(100.0, s);
            let box_h = sc(104.0, s);
            fill_round(cv, x + pad, box_y, mw - pad * 2, box_h, sc(10.0, s) as f32, BG_SURFACE);
            stroke_round(cv, x + pad, box_y, mw - pad * 2, box_h, sc(10.0, s) as f32, 1.0, HAIRLINE);
            if self.share_publish_pending {
                draw_text_clipped(cv, &fonts.heading, x + pad + sc(14.0, s), box_y + sc(36.0, s), mw - pad * 2 - sc(28.0, s), "Contacting share service...", TEXT_PRI);
                draw_text_clipped(cv, &fonts.small, x + pad + sc(14.0, s), box_y + sc(60.0, s), mw - pad * 2 - sc(28.0, s), "Falls back automatically to an offline BSOR1- code if unreachable.", TEXT_MUTED);
            } else if let Some((_, ref short, ref offline, ref err)) = self.last_shared_code {
                if !short.is_empty() {
                    draw_text_clipped(cv, &fonts.title, x + pad + sc(14.0, s), box_y + sc(36.0, s), mw - pad * 2 - sc(28.0, s), short, TEXT_PRI);
                    draw_text_clipped(cv, &fonts.small, x + pad + sc(14.0, s), box_y + sc(64.0, s), mw - pad * 2 - sc(28.0, s), "Share this 12-character code with anyone using bodySOR.", GREEN);
                    draw_text_clipped(cv, &fonts.small, x + pad + sc(14.0, s), box_y + sc(86.0, s), mw - pad * 2 - sc(28.0, s), &format!("Offline fallback ({} characters) also available below.", offline.len()), TEXT_MUTED);
                } else {
                    draw_text_clipped(cv, &fonts.body, x + pad + sc(14.0, s), box_y + sc(32.0, s), mw - pad * 2 - sc(28.0, s), offline, TEXT_PRI);
                    let note = err.as_deref().unwrap_or("Online share unavailable — offline code copied.");
                    draw_text_clipped(cv, &fonts.small, x + pad + sc(14.0, s), box_y + sc(60.0, s), mw - pad * 2 - sc(28.0, s), note, AMBER);
                    draw_text_clipped(cv, &fonts.small, x + pad + sc(14.0, s), box_y + sc(84.0, s), mw - pad * 2 - sc(28.0, s), "Anyone can paste this BSOR1- code in Import without an internet connection.", TEXT_MUTED);
                }
            }
        }
        let bw = sc(110.0, s);
        let bh = sc(30.0, s);
        let by = y + mh - pad - bh;
        let cx = x + mw - pad - bw;
        let cancel_x = cx - bw - sc(8.0, s);
        if is_share {
            let mut sx = x + pad;
            if let Some((_, ref short, _, _)) = self.last_shared_code && !short.is_empty() {
                let cw = sc(104.0, s);
                draw_quiet_button(
                    cv, &mut self.hits, &fonts.small, sx, by, cw, bh, "Copy 12-char",
                    mx >= sx && mx < sx + cw && my >= by && my < by + bh,
                    TEXT_PRI, HitAction::CopyShortShareCode,
                );
                sx += cw + sc(8.0, s);
            }
            let ow = sc(108.0, s);
            draw_quiet_button(
                cv, &mut self.hits, &fonts.small, sx, by, ow, bh, "Copy offline",
                mx >= sx && mx < sx + ow && my >= by && my < by + bh,
                TEXT_SEC, HitAction::CopyOfflineShareCode,
            );
        }
        if is_import {
            let pv_w = sc(96.0, s);
            let pv_x = x + pad;
            draw_quiet_button(
                cv, &mut self.hits, &fonts.small,
                pv_x, by, pv_w, bh, "Preview",
                mx >= pv_x && mx < pv_x + pv_w && my >= by && my < by + bh,
                TEXT_PRI, HitAction::PreviewImportedOutfit,
            );
        }
        if !is_share {
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                cancel_x,
                by,
                bw,
                bh,
                "Cancel",
                false,
                mx >= cancel_x && mx < cancel_x + bw && my >= by && my < by + bh,
                HitAction::CloseModal,
            );
        }
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            cx,
            by,
            bw,
            bh,
            confirm_lbl,
            true,
            mx >= cx && mx < cx + bw && my >= by && my < by + bh,
            HitAction::ConfirmModal,
        );
    }
}
