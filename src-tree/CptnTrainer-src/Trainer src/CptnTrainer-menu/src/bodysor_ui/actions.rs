//! Interactive action handlers, live game bridge dispatch, purchase confirmation,
//! preview-while-browsing lifecycle, slider save/cancel, and debug report export.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use bodysor_core::admin;
use bodysor_core::catalog::ItemOverride;
use bodysor_core::economy::{outfit_effective_price, purchase_item, purchase_outfit};
use bodysor_core::preview::{PreviewAction, PreviewTarget};
use bodysor_core::sliders::{
    BODY_CONTROLS, BODY_PRESETS, FACE_CONTROLS, FIT_CONTROLS, HEIGHT_MAX_PCT, HEIGHT_MIN_PCT,
};
use bodysor_core::storage::{save_state, try_auto_migrate_visesor};
use bodysor_core::ui::MainTab;

#[cfg(windows)]
use crate::game::bodysor_bridge::{self, BridgeCmd, BridgeResultKind};

use super::theme::*;
use super::{BodySorStudio, PendingCommit};

#[cfg(windows)]
fn stat_kind_for_idx(idx: usize) -> Option<bodysor_bridge::PlayerStatKind> {
    bodysor_bridge::PlayerStatKind::ALL.get(idx).copied()
}

fn stat_key_for_idx(idx: usize) -> &'static str {
    match idx {
        0 => "strength",
        1 => "cardio",
        2 => "focus",
        3 => "max_health",
        4 => "max_stamina",
        5 => "muscle",
        6 => "weight",
        _ => "unknown",
    }
}

fn stat_range_for_idx(idx: usize, is_lucia: bool) -> (i32, i32) {
    match idx {
        0 => (1, if is_lucia { 5 } else { 4 }),
        1 | 2 => (1, 4),
        _ => (0, 100),
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl BodySorStudio {
    fn default_outfit_name(&self) -> String {
        let list = &self.state.active_profile().custom_outfits;
        let mut n = list.len() + 1;
        while list.iter().any(|o| o.name == format!("Outfit {n}")) {
            n += 1;
        }
        format!("Outfit {n}")
    }

    fn default_look_name(&self) -> String {
        let list = &self.state.active_profile().saved_appearances;
        let mut n = list.len() + 1;
        while list.iter().any(|o| o.name == format!("Look {n}")) {
            n += 1;
        }
        format!("Look {n}")
    }

    pub fn toast(&mut self, msg: impl Into<String>, is_err: bool) {
        let mut msg = msg.into();
        if msg.contains("0x") || msg.to_ascii_lowercase().contains("bridge") {
            #[cfg(windows)]
            bodysor_bridge::diag_log(format!("ui notice: {msg}"));
            msg = if is_err {
                "That change couldn't be applied. Please try again.".into()
            } else {
                "Change saved.".into()
            };
        }
        self.toast = Some((msg, is_err, Instant::now()));
        self.version = self.version.wrapping_add(1);
    }

    pub fn detail_toast(&mut self, detail: &str, friendly: &str, is_err: bool) {
        #[cfg(windows)]
        bodysor_bridge::diag_log(detail.to_string());
        #[cfg(not(windows))]
        let _ = detail;
        self.toast(friendly, is_err);
    }


    /// Items and total price for a buy-all scope: 0 = current category, 1 = this tab, 2 = everything.
    pub fn buy_all_quote(&self, scope: u8) -> (Vec<u32>, u64) {
        let g = self.state.active_character.gender();
        let cats = self.categories_for_tab();
        let selected = if self.category_idx == 0 {
            None
        } else {
            cats.get(self.category_idx - 1)
                .and_then(|&ci| self.catalog.categories.get(ci))
                .map(|c| c.index)
        };
        let tab_cats: Vec<u16> = cats
            .iter()
            .filter_map(|&ci| self.catalog.categories.get(ci).map(|c| c.index))
            .collect();
        let mut ids = Vec::new();
        let mut cost = 0u64;
        for it in &self.catalog.items {
            if !it.enabled || !it.gender.matches(g) || self.state.owned_items.contains(&it.id) {
                continue;
            }
            let include = match scope {
                0 => {
                    if let Some(c) = selected {
                        it.cat == c
                    } else {
                        tab_cats.contains(&it.cat)
                    }
                }
                1 => tab_cats.contains(&it.cat),
                _ => true,
            };
            if include {
                ids.push(it.id);
                if !self.state.settings.free_mode {
                    cost += it.base_price as u64;
                }
            }
        }
        (ids, cost)
    }

    fn buy_all_now(&mut self, scope: u8) {
        let (ids, cost) = self.buy_all_quote(scope);
        if ids.is_empty() {
            self.toast("You already own all of these.", false);
            return;
        }
        if self.state.wallet_balance < cost {
            self.toast(
                format!("Not enough balance. This costs ${cost}, and you have ${}.", self.state.wallet_balance),
                true,
            );
            return;
        }
        self.state.wallet_balance -= cost;
        let n = ids.len();
        for id in ids {
            self.state.owned_items.insert(id);
            if !self.state.acquired_order.contains(&id) {
                self.state.acquired_order.push(id);
            }
        }
        self.persist();
        self.queue_unsynced_wardrobe_items();
        self.toast(format!("Unlocked {n} pieces for ${cost}."), false);
    }

    /// Queues any owned clothing items not yet confirmed in GTA VI's in-game wardrobe.
    pub fn queue_unsynced_wardrobe_items(&mut self) {
        #[cfg(windows)]
        {
            let pending: Vec<u32> = self
                .state
                .owned_items
                .iter()
                .copied()
                .filter(|id| {
                    !self.state.synced_wardrobe_items.contains(id)
                        && !self.state.failed_wardrobe_items.contains_key(id)
                })
                .collect();
            if !pending.is_empty() {
                bodysor_bridge::enqueue(BridgeCmd::QueueWardrobeSync { items: pending });
            }
        }
    }


    /// When outfit lock is on, put the saved worn pieces back if the game changed them.
    /// Waits for two matching mismatches, backs off after each re-apply, and skips
    /// previews, pending changes, vehicles, swimming, combat and cutscenes.
    #[cfg(windows)]
    pub fn enforce_forced_outfit(&mut self, snap: &bodysor_bridge::LiveGameSnapshot, now: Instant) {
        if !self.state.settings.force_outfit || !snap.game_connected || !snap.metaped_ready || !snap.character_known {
            self.force_mismatch = 0;
            return;
        }
        if snap.preview_active || snap.outfit_stripped || snap.unsafe_moment || !self.pending_commits.is_empty() {
            self.force_mismatch = 0;
            return;
        }
        if let Some(next) = self.force_next_check
            && now < next
        {
            return;
        }
        let want = self.state.active_profile().all_worn_items();
        if want.is_empty() {
            return;
        }
        let missing = want.iter().any(|id| !snap.worn_hashes.contains(id));
        if !missing {
            self.force_mismatch = 0;
            self.force_backoff_ms = 1500;
            self.force_next_check = Some(now + std::time::Duration::from_millis(1000));
            return;
        }
        self.force_mismatch = self.force_mismatch.saturating_add(1);
        if self.force_mismatch < 2 {
            self.force_next_check = Some(now + std::time::Duration::from_millis(500));
            return;
        }
        self.force_mismatch = 0;
        let id = bodysor_bridge::next_cmd_id();
        bodysor_bridge::enqueue(BridgeCmd::AutoLoadOutfit { id, items: want });
        bodysor_bridge::diag_log(format!("outfit lock: re-applied saved outfit, next wait {} ms", self.force_backoff_ms));
        self.force_next_check = Some(now + std::time::Duration::from_millis(self.force_backoff_ms));
        self.force_backoff_ms = (self.force_backoff_ms * 2).min(30_000);
    }

    #[cfg(not(windows))]
    pub fn enforce_forced_outfit(&mut self, _snap: &(), _now: Instant) {}

    pub fn persist(&mut self) {
        if let Err(e) = save_state(&self.state, &self.state_path) {
            self.detail_toast(
                &format!("save failed: {e:?}"),
                "Couldn't save your changes to this computer.",
                true,
            );
        }
    }

    /// Computes currently worn hashes in the same non-layered category that must be replaced.
    pub fn replace_hashes_for_item(&self, item_id: u32) -> Vec<u32> {
        let Some(it) = self.catalog.get(item_id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(&prev) = self.state.active_profile().equipped.get(&it.cat) {
            if prev != item_id {
                out.push(prev);
            }
        }
        out
    }

    pub fn load_sliders_from_profile(&mut self) {
        let prof = self.state.active_profile();
        for (i, c) in BODY_CONTROLS.iter().enumerate() {
            self.body_sliders_pct[i] = *prof.body_sliders.get(c.key).unwrap_or(&0.0);
        }
        self.height_pct = prof.height_pct.clamp(HEIGHT_MIN_PCT, HEIGHT_MAX_PCT);
        for (i, c) in FACE_CONTROLS.iter().enumerate() {
            self.face_sliders_pct[i] = *prof.face_sliders.get(c.key).unwrap_or(&0.0);
        }
        for (i, c) in FIT_CONTROLS.iter().enumerate() {
            self.fit_sliders_cm[i] = *prof.fit_sliders.get(c.key).unwrap_or(&0.0);
        }
        self.sliders_dirty = false;
    }

    /// Pushes current slider buffers live to the game ped.
    pub fn push_all_sliders_live(&self) {
        #[cfg(windows)]
        {
            let mut body_raw = [0.0f32; 36];
            for i in 0..36 {
                body_raw[i] = (self.body_sliders_pct[i] / 100.0).clamp(-0.5, 1.5);
            }
            bodysor_bridge::enqueue(BridgeCmd::SetAllBodySliders { values: body_raw });
            bodysor_bridge::enqueue(BridgeCmd::ApplyMorphs {
                height_pct: self.height_pct,
                face_pct: self.face_sliders_pct,
                fit_cm: self.fit_sliders_cm,
            });
            let prof = self.state.active_profile();
            for idx in 0..7usize {
                if let Some(&saved) = prof.player_stats.get(stat_key_for_idx(idx))
                    && let Some(kind) = stat_kind_for_idx(idx)
                {
                    bodysor_bridge::enqueue(BridgeCmd::SetPlayerStat { stat: kind, value: saved });
                }
            }
        }
    }

    /// Applies the active character's full saved appearance (worn items + sliders) live.
    pub fn auto_load_active_character(&mut self) {
        self.load_sliders_from_profile();
        self.push_all_sliders_live();
        #[cfg(windows)]
        {
            let worn = self.state.active_profile().all_worn_items();
            if !worn.is_empty() {
                let id = bodysor_bridge::next_cmd_id();
                bodysor_bridge::enqueue(BridgeCmd::AutoLoadOutfit { id, items: worn });
            }
        }
    }

    pub fn push_camera(&self) {
        #[cfg(windows)]
        {
            let active = self.open && self.game_connected;
            bodysor_bridge::enqueue(BridgeCmd::SetCamera {
                active,
                preset: self.cam_preset,
                focus: self.cam_focus,
                yaw_deg: self.cam_yaw,
                pitch_deg: self.cam_pitch,
                zoom: self.cam_zoom,
            });
        }
    }

    /// Applies an immediate manual preview when the user explicitly clicks a row
    /// while "Preview while browsing" is turned off.
    pub fn preview_item_manual(&mut self, item_id: u32) {
        let lbl = self
            .catalog
            .get(item_id)
            .map_or("Item", |i| i.name.as_str())
            .to_string();
        let target = PreviewTarget {
            items: vec![item_id],
            label: lbl,
        };
        let act = self.preview.apply_manual(target);
        self.apply_preview_action(act);
    }

    /// Steps a slider by a signed unit delta (-1.0 or +1.0) for keyboard/controller Left/Right.
    pub fn step_slider_by_delta(&mut self, target: DragTarget, dir: f32) {
        self.sliders_dirty = true;
        match target {
            DragTarget::Body(idx) => {
                let lo = self.state.admin.slider_limits.body_min_pct;
                let hi = self.state.admin.slider_limits.body_max_pct;
                let pct = (self.body_sliders_pct[idx] + dir * 5.0)
                    .clamp(lo, hi)
                    .round();
                self.body_sliders_pct[idx] = pct;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetBodySlider {
                    control_idx: idx,
                    value: (pct / 100.0).clamp(-0.5, 1.5),
                });
            }
            DragTarget::Height => {
                let hi = self.state.admin.slider_limits.height_max_pct;
                let pct = (self.height_pct + dir * 1.0).clamp(100.0, hi).round();
                self.height_pct = pct;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetHeight { pct });
            }
            DragTarget::Fit(idx) => {
                let c = &FIT_CONTROLS[idx];
                let step = (c.max_cm - c.min_cm) / 20.0;
                let cm = ((self.fit_sliders_cm[idx] + dir * step).clamp(c.min_cm, c.max_cm) * 10.0)
                    .round()
                    / 10.0;
                self.fit_sliders_cm[idx] = cm;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetFitSlider { idx, cm });
            }
            DragTarget::Face(idx) => {
                let lo = self.state.admin.slider_limits.face_min_pct;
                let hi = self.state.admin.slider_limits.face_max_pct;
                let pct = (self.face_sliders_pct[idx] + dir * 5.0)
                    .clamp(lo, hi)
                    .round();
                self.face_sliders_pct[idx] = pct;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetFaceSlider { idx, pct });
            }
            DragTarget::Stat(idx) if idx < 7 => {
                let is_lucia = matches!(self.state.active_character, bodysor_core::state::CharacterId::Lucia);
                let (lo, hi) = stat_range_for_idx(idx, is_lucia);
                let step = if idx < 3 { 1 } else { 5 };
                let val = (self.player_stats[idx] + (dir as i32) * step).clamp(lo, hi);
                self.player_stats[idx] = val;
                #[cfg(windows)]
                if let Some(kind) = stat_kind_for_idx(idx) {
                    bodysor_bridge::enqueue(BridgeCmd::SetPlayerStat { stat: kind, value: val });
                }
            }
            DragTarget::Stat(_) => {}
        }
        self.version = self.version.wrapping_add(1);
    }

    pub fn trigger_focus_preview(&mut self, item_id: u32) {
        let lbl = self
            .catalog
            .get(item_id)
            .map_or("Item", |i| i.name.as_str())
            .to_string();
        let act = self.preview.on_focus(
            self.state.settings.preview_while_browsing,
            PreviewTarget {
                items: vec![item_id],
                label: lbl,
            },
            self.elapsed_ms,
        );
        self.apply_preview_action(act);
    }

    pub fn apply_preview_action(&mut self, act: PreviewAction) {
        if !self.pending_commits.is_empty() && !matches!(act, PreviewAction::None) {
            // Don't queue a preview over clothes while a purchase is in progress.
            if matches!(act, PreviewAction::ApplyTemporary(_)) {
                self.preview.commit();
            }
            return;
        }
        match act {
            PreviewAction::ApplyTemporary(target) =>
            {
                #[cfg(windows)]
                if !target.items.is_empty() {
                    let id = bodysor_bridge::next_cmd_id();
                    if target.items.len() == 1 {
                        let h = target.items[0];
                        let replace_hashes = self.replace_hashes_for_item(h);
                        bodysor_bridge::enqueue(BridgeCmd::PreviewItem {
                            id,
                            item_hash: h,
                            replace_hashes,
                        });
                    } else {
                        bodysor_bridge::enqueue(BridgeCmd::PreviewOutfit {
                            id,
                            items: target.items,
                        });
                    }
                }
            }
            PreviewAction::RestoreWorn => {
                #[cfg(windows)]
                {
                    let id = bodysor_bridge::next_cmd_id();
                    bodysor_bridge::enqueue(BridgeCmd::CancelPreview { id });
                }
            }
            PreviewAction::None => {}
        }
    }

    pub fn cancel_active_preview(&mut self) {
        let act = self.preview.cancel();
        self.apply_preview_action(act);
    }

    pub fn update_slider_drag(&mut self, mx: i32) {
        let Some((target, x0, x1)) = self.dragging_slider else {
            return;
        };
        let t = ((mx - x0) as f32 / (x1 - x0).max(1) as f32).clamp(0.0, 1.0);
        self.sliders_dirty = true;
        match target {
            DragTarget::Body(idx) => {
                let lo = self.state.admin.slider_limits.body_min_pct;
                let hi = self.state.admin.slider_limits.body_max_pct;
                let pct = (lo + t * (hi - lo)).round();
                self.body_sliders_pct[idx] = pct;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetBodySlider {
                    control_idx: idx,
                    value: (pct / 100.0).clamp(-0.5, 1.5),
                });
            }
            DragTarget::Height => {
                let hi = self
                    .state
                    .admin
                    .slider_limits
                    .height_max_pct
                    .min(HEIGHT_MAX_PCT);
                let pct = (HEIGHT_MIN_PCT + t * (hi - HEIGHT_MIN_PCT)).round();
                self.height_pct = pct;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetHeight { pct });
            }
            DragTarget::Fit(idx) => {
                let c = &FIT_CONTROLS[idx];
                let cm = ((c.min_cm + t * (c.max_cm - c.min_cm)) * 2.0).round() / 2.0;
                self.fit_sliders_cm[idx] = cm;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetFitSlider { idx, cm });
            }
            DragTarget::Face(idx) => {
                let lo = self.state.admin.slider_limits.face_min_pct;
                let hi = self.state.admin.slider_limits.face_max_pct;
                let pct = (lo + t * (hi - lo)).round();
                self.face_sliders_pct[idx] = pct;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::SetFaceSlider { idx, pct });
            }
            DragTarget::Stat(idx) if idx < 7 => {
                let is_lucia = matches!(self.state.active_character, bodysor_core::state::CharacterId::Lucia);
                let (lo, hi) = stat_range_for_idx(idx, is_lucia);
                let val = (lo as f32 + t * (hi - lo) as f32).round() as i32;
                let val = val.clamp(lo, hi);
                if val != self.player_stats[idx] {
                    self.player_stats[idx] = val;
                    #[cfg(windows)]
                    if let Some(kind) = stat_kind_for_idx(idx) {
                        bodysor_bridge::enqueue(BridgeCmd::SetPlayerStat { stat: kind, value: val });
                    }
                }
            }
            DragTarget::Stat(_) => {}
        }
        self.version = self.version.wrapping_add(1);
    }

    pub fn save_debug_report(&mut self) {
        #[cfg(windows)]
        let diag_lines = bodysor_bridge::diag_dump();
        #[cfg(not(windows))]
        let diag_lines: Vec<String> = Vec::new();

        let snap = crate::debug_report::BodySorReportSnapshot {
            active_tab: self.tab.label().to_string(),
            character: self.state.active_character.display_name().to_string(),
            preview_while_browsing: self.state.settings.preview_while_browsing,
            free_mode: self.state.settings.free_mode,
            camera_summary: format!(
                "preset={:?} yaw={:.1} zoom={:.2}",
                self.cam_preset, self.cam_yaw, self.cam_zoom
            ),
            runtime_summary: format!(
                "connected={} metaped={} bodyshape={} pose_morphs={} worn={} dress_anim={} paint_ms(avg={:.2} max={:.2}) self_test=[{}] wardrobe_sync(supported={} synced={} pending={} failed={} pool={}/{}) share_backend={}",
                self.game_connected,
                self.metaped_ready,
                self.bodyshape_ready,
                self.pose_morphs_ready,
                self.live_worn_count,
                self.state.settings.dress_animation,
                self.paint_ms_avg,
                self.paint_ms_max,
                self.self_test_summary,
                self.wardrobe_sync_supported,
                self.state.synced_wardrobe_items.len(),
                self.wardrobe_pending_count,
                self.state.failed_wardrobe_items.len(),
                self.wardrobe_pool_used,
                self.wardrobe_pool_most,
                if self.state.settings.share_backend_url.trim().is_empty() { "offline-fallback" } else { "configured" }
            ),
            diag_lines,
            scale: self.last_scale,
        };
        match crate::debug_report::save_bodysor_report(&snap) {
            Ok(path) => self.toast(
                format!(
                    "Debug report saved: {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
                false,
            ),
            Err(e) => self.detail_toast(
                &format!("report failed: {e}"),
                "Couldn't save the troubleshooting report.",
                true,
            ),
        }
    }

    pub fn execute_hit(&mut self, action: HitAction) {
        if matches!(action, HitAction::FocusOnly) {
            return;
        }
        let previous_context = self.focus_context();
        self.execute_hit_inner(action);
        if self.focus_context() != previous_context {
            self.focus_state.reset = true;
            self.focus_state.pending_row = None;
        }
    }

    fn execute_hit_inner(&mut self, action: HitAction) {
        self.search_focused = false;
        match action {
            HitAction::FocusOnly => {}
            HitAction::SelectTab(t) => {
                self.category_menu_open = false;
                if self.tab != t {
                    self.cancel_active_preview();
                    self.tab = t;
                    self.category_idx = 0;
                    self.item_cursor = 0;
                    self.item_scroll.reset();
                    self.outfit_scroll.reset();
                    self.slider_scroll.reset();
                    self.saved_scroll.reset();
                    self.admin_scroll.reset();
                    self.settings_scroll.reset();
                    self.scroll_focus_row = None;
                    self.focused_hit = None;
                    self.cam_focus = bodysor_core::ui::CameraFocus::Auto;
                    self.cam_pitch = 0.0;
                    if t == MainTab::FaceDetails || t == MainTab::Makeup || t == MainTab::Hairstyles
                    {
                        self.cam_preset = bodysor_core::ui::CameraPreset::FaceCloseUp;
                        self.push_camera();
                    } else if t == MainTab::Body
                        || t == MainTab::Outfits
                        || t == MainTab::Wardrobe
                        || t == MainTab::Store
                        || t == MainTab::Accessories
                    {
                        self.cam_preset = bodysor_core::ui::CameraPreset::FullBody;
                        self.push_camera();
                    }
                }
            }
            HitAction::BuyAllPrompt(scope) => {
                let (ids, cost) = self.buy_all_quote(scope);
                if ids.is_empty() {
                    self.toast("You already own all of these.", false);
                } else {
                    self.modal = ModalKind::ConfirmBuyAll(scope);
                    let _ = cost;
                }
            }
            HitAction::ToggleSaveItemPhotos => {
                self.state.settings.save_item_photos = !self.state.settings.save_item_photos;
                self.persist();
                self.toast(
                    if self.state.settings.save_item_photos {
                        "Item photos will be saved while browsing"
                    } else {
                        "Saving item photos is off"
                    },
                    false,
                );
            }
            HitAction::ClearItemPhotos => {
                let n = crate::bodysor_thumbs::clear_item_photos();
                self.item_thumbs.invalidate_all_disk();
                self.photo_attempted.clear();
                self.photo_queue.clear();
                self.toast(format!("Cleared {n} item photos"), false);
                self.version = self.version.wrapping_add(1);
            }
            HitAction::OpenItemMenu(id) => {
                let (mx, my) = self.last_mouse;
                self.item_menu = Some((id, mx, my));
                self.version = self.version.wrapping_add(1);
            }
            HitAction::CloseItemMenu => {
                self.item_menu = None;
                self.version = self.version.wrapping_add(1);
            }
            HitAction::RetakeItemPhoto(id) => {
                self.item_menu = None;
                self.request_item_photo_retake(id);
            }
            HitAction::ToggleDressAnimation => {
                self.state.settings.dress_animation = !self.state.settings.dress_animation;
                self.persist();
                self.toast(
                    if self.state.settings.dress_animation {
                        "Outfit change animation enabled (auto-skips when unsafe)."
                    } else {
                        "Outfit change animation disabled (instant swap)."
                    },
                    false,
                );
            }
            HitAction::RetryWardrobeSync => {
                self.state.failed_wardrobe_items.clear();
                self.persist();
                self.queue_unsynced_wardrobe_items();
                self.toast("Queued owned clothing for in-game wardrobe sync.", false);
            }
            HitAction::OpenImportOutfitModal => {
                self.text_buf.clear();
                self.share_lookup_code.clear();
                self.share_lookup_pending = false;
                self.share_lookup_result = None;
                self.modal = ModalKind::ImportOutfitCode;
            }
            HitAction::CopyShortShareCode => {
                if let Some((_, ref short, _, _)) = self.last_shared_code && !short.is_empty() {
                    let _ = super::clipboard::copy_text(short);
                    self.toast(format!("Copied {short} to clipboard."), false);
                }
            }
            HitAction::CopyOfflineShareCode => {
                if let Some((_, _, ref offline, _)) = self.last_shared_code && !offline.is_empty() {
                    let _ = super::clipboard::copy_text(offline);
                    self.toast("Copied offline BSOR1- code to clipboard.", false);
                }
            }
            HitAction::PasteModalText => {
                if let Some(clip) = super::clipboard::paste_text() {
                    self.text_buf = clip;
                } else {
                    self.toast("Clipboard is empty.", true);
                }
            }
            HitAction::PreviewImportedOutfit => {
                let resolved: Result<bodysor_core::share::SharePayload, String> = {
                    let trimmed = self.text_buf.trim();
                    if trimmed.starts_with(bodysor_core::share::OFFLINE_PREFIX) || trimmed.starts_with("bsor1-") {
                        bodysor_core::share::decode_offline_code(trimmed).map_err(|e| e.user_message())
                    } else if let Some(norm) = bodysor_core::share::normalize_short_code(trimmed) {
                        if let Some((ref c, ref r)) = self.share_lookup_result && c == &norm {
                            r.clone()
                        } else if self.share_lookup_pending {
                            Err("Still looking up that code...".into())
                        } else {
                            Err("Wait for the code lookup to finish first.".into())
                        }
                    } else {
                        Err("Paste a valid 12-character or BSOR1- code first.".into())
                    }
                };
                match resolved {
                    Ok(payload) => {
                        let items = payload.items.clone();
                        let label = payload.name.clone();
                        let act = self.preview.apply_manual(PreviewTarget {
                            items,
                            label: label.clone(),
                        });
                        self.apply_preview_action(act);
                        self.toast(format!("Previewing \"{label}\" on your character."), false);
                    }
                    Err(e) => self.toast(e, true),
                }
            }
            HitAction::ShareCustomOutfit(cid) => {
                if let Some(o) = self.state.active_profile().custom_outfits.iter().find(|o| o.id == cid).cloned() {
                    let payload = bodysor_core::share::SharePayload {
                        character: self.state.active_character.clone(),
                        name: o.name.clone(),
                        items: o.items.clone(),
                    };
                    match bodysor_core::share::encode_offline_code(&payload) {
                        Ok(offline) => {
                            let base_url = if self.state.settings.share_backend_url.trim().is_empty() {
                                bodysor_core::share::DEFAULT_SHARE_BACKEND_URL.to_string()
                            } else {
                                self.state.settings.share_backend_url.clone()
                            };
                            self.share_publish_pending = true;
                            self.last_shared_code = Some((o.name.clone(), String::new(), offline.clone(), None));
                            self.modal = ModalKind::ShareOutfitResult;
                            super::share_http::publish_async(base_url, payload, offline);
                        }
                        Err(e) => self.toast(e.user_message(), true),
                    }
                }
            }
            HitAction::ToggleForceOutfit => {
                self.state.settings.force_outfit = !self.state.settings.force_outfit;
                self.force_next_check = None;
                self.force_backoff_ms = 1500;
                self.persist();
                self.toast(
                    if self.state.settings.force_outfit {
                        "Outfit locked. It will be put back on if the game changes it."
                    } else {
                        "Outfit unlocked."
                    },
                    false,
                );
            }
            HitAction::TogglePreviewWhileBrowsing => {
                self.state.settings.preview_while_browsing =
                    !self.state.settings.preview_while_browsing;
                if !self.state.settings.preview_while_browsing {
                    self.cancel_active_preview();
                }
                self.persist();
            }
            HitAction::ToggleCategoryMenu => {
                self.category_menu_open = !self.category_menu_open;
                self.dropdown_focus = None;
                if self.category_menu_open {
                    self.category_scroll.reset();
                }
            }
            HitAction::CloseCategoryMenu => {
                self.category_menu_open = false;
            }
            HitAction::StepCategory(dir) => {
                let total = self.categories_for_tab().len() + 1;
                if total > 0 {
                    let cur = self.category_idx.min(total - 1) as i32;
                    self.category_idx = (cur + dir).rem_euclid(total as i32) as usize;
                    self.item_cursor = 0;
                    self.item_scroll.reset();
                }
                self.category_menu_open = false;
                self.update_camera_focus_for_category();
            }
            HitAction::SelectCategory(ci) => {
                self.category_menu_open = false;
                self.category_idx = ci;
                self.item_cursor = 0;
                self.item_scroll.reset();
                self.update_camera_focus_for_category();
            }
            HitAction::SelectItemRow(idx) => {
                let items = self.filtered_items_cached();
                if let Some(&id) = items.get(idx) {
                    let already_previewing = self.preview.is_previewing_item(id);
                    let was_selected = self.item_cursor == idx;
                    self.item_cursor = idx;
                    if already_previewing
                        || (was_selected && !self.state.settings.preview_while_browsing)
                    {
                        // One click wears/buys when already previewing (including hover preview),
                        // or second click on a selected row when preview-while-browsing is off.
                        self.execute_hit(HitAction::PrimaryItemAction(id));
                    } else if self.state.settings.preview_while_browsing {
                        self.trigger_focus_preview(id);
                    } else {
                        // Preview-while-browsing is off: first click selects & manually previews the item.
                        self.preview_item_manual(id);
                    }
                }
            }
            HitAction::PrimaryItemAction(item_id) => {
                let owned = self.state.owned_items.contains(&item_id);
                if !owned && !self.state.settings.free_mode {
                    self.modal = ModalKind::ConfirmPurchaseItem(item_id);
                } else {
                    self.commit_item_now(item_id, false);
                }
            }
            HitAction::RemoveItemAction(item_id) => {
                let _ = self.state.unequip_item(&self.catalog, item_id);
                #[cfg(windows)]
                {
                    let id = bodysor_bridge::next_cmd_id();
                    bodysor_bridge::enqueue(BridgeCmd::RemoveItem {
                        id,
                        item_hash: item_id,
                    });
                }
                self.persist();
                self.toast("Item unequipped", false);
            }
            HitAction::CycleFilter => {
                self.filter = self.filter.next();
                self.item_cursor = 0;
                self.item_scroll.reset();
            }
            HitAction::CycleSort => {
                self.sort = self.sort.next();
                self.item_cursor = 0;
                self.item_scroll.reset();
            }
            HitAction::FocusSearch => {
                self.search_focused = true;
            }
            HitAction::ClearSearch => {
                self.search_query.clear();
                self.item_cursor = 0;
                self.item_scroll.reset();
            }
            HitAction::SelectSliderSubTab(st) => {
                self.slider_subtab = st;
                self.slider_scroll.reset();
                self.focused_hit = None;
            }
            HitAction::SelectBodyGroup(gi) => {
                self.body_group = gi;
                self.slider_scroll.reset();
            }
            HitAction::SelectFaceSubTab(st) => {
                self.face_subtab = st;
                self.category_idx = 0;
                self.item_cursor = 0;
                self.item_scroll.reset();
            }
            HitAction::SelectFaceSection(si) => {
                self.face_section = si;
                self.slider_scroll.reset();
            }
            HitAction::DragSlider { target, x0, x1 } => {
                self.dragging_slider = Some((target, x0, x1));
                self.update_slider_drag(self.last_mouse.0);
            }
            HitAction::ResetSingleSlider(target) => {
                self.sliders_dirty = true;
                match target {
                    DragTarget::Body(i) => {
                        self.body_sliders_pct[i] = 0.0;
                        #[cfg(windows)]
                        bodysor_bridge::enqueue(BridgeCmd::SetBodySlider {
                            control_idx: i,
                            value: 0.0,
                        });
                    }
                    DragTarget::Height => {
                        self.height_pct = 100.0;
                        #[cfg(windows)]
                        bodysor_bridge::enqueue(BridgeCmd::SetHeight { pct: 100.0 });
                    }
                    DragTarget::Fit(i) => {
                        self.fit_sliders_cm[i] = 0.0;
                        #[cfg(windows)]
                        bodysor_bridge::enqueue(BridgeCmd::SetFitSlider { idx: i, cm: 0.0 });
                    }
                    DragTarget::Face(i) => {
                        self.face_sliders_pct[i] = 0.0;
                        #[cfg(windows)]
                        bodysor_bridge::enqueue(BridgeCmd::SetFaceSlider { idx: i, pct: 0.0 });
                    }
                    DragTarget::Stat(i) if i < 7 => {
                        let def = if i < 3 { 1 } else { 50 };
                        self.player_stats[i] = def;
                        #[cfg(windows)]
                        if let Some(kind) = stat_kind_for_idx(i) {
                            bodysor_bridge::enqueue(BridgeCmd::SetPlayerStat { stat: kind, value: def });
                        }
                    }
                    DragTarget::Stat(_) => {}
                }
            }
            HitAction::SaveSliders => {
                for (i, c) in BODY_CONTROLS.iter().enumerate() {
                    self.state.set_body_slider(c.key, self.body_sliders_pct[i]);
                }
                self.state.set_height_pct(self.height_pct);
                for (i, c) in FACE_CONTROLS.iter().enumerate() {
                    self.state.set_face_slider(c.key, self.face_sliders_pct[i]);
                }
                for (i, c) in FIT_CONTROLS.iter().enumerate() {
                    self.state.set_fit_slider(c.key, self.fit_sliders_cm[i]);
                }
                for idx in 0..7usize {
                    let val = self.player_stats[idx];
                    self.state.active_profile_mut().player_stats.insert(stat_key_for_idx(idx).to_string(), val);
                }
                self.sliders_dirty = false;
                self.persist();
                self.toast("Saved body, height, fit, face & stat sliders", false);
            }
            HitAction::CancelSliders => {
                self.load_sliders_from_profile();
                self.push_all_sliders_live();
                self.toast("Reverted unsaved slider changes", false);
            }
            HitAction::ResetAllBodySliders => {
                self.body_sliders_pct = [0.0; 36];
                self.sliders_dirty = true;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::ResetBodySliders);
                self.toast("Body sliders reset (click Save to keep)", false);
            }
            HitAction::ResetAllFaceSliders => {
                self.face_sliders_pct = [0.0; 30];
                self.sliders_dirty = true;
                #[cfg(windows)]
                bodysor_bridge::enqueue(BridgeCmd::ResetFaceSliders);
                self.toast("Face sliders reset (click Save to keep)", false);
            }
            HitAction::ResetHeightAndFit => {
                self.height_pct = 100.0;
                self.fit_sliders_cm = [0.0; 8];
                self.sliders_dirty = true;
                #[cfg(windows)]
                {
                    bodysor_bridge::enqueue(BridgeCmd::SetHeight { pct: 100.0 });
                    bodysor_bridge::enqueue(BridgeCmd::ResetFitSliders);
                }
                self.toast("Height & fit reset (click Save to keep)", false);
            }
            HitAction::ApplyBodyPreset(pi) => {
                if let Some(preset) = BODY_PRESETS.get(pi) {
                    self.body_sliders_pct = [0.0; 36];
                    for &(key, pct) in preset.values {
                        if let Some(pos) = BODY_CONTROLS.iter().position(|c| c.key == key) {
                            self.body_sliders_pct[pos] = pct;
                        }
                    }
                    self.sliders_dirty = true;
                    self.push_all_sliders_live();
                    self.toast(format!("Applied preset: {}", preset.name), false);
                }
            }
            HitAction::SelectOutfitsSubTab(st) => {
                self.outfits_subtab = st;
                self.outfit_scroll.reset();
                self.focused_hit = None;
            }
            HitAction::SelectOutfitRow(idx) => {
                self.outfit_cursor = idx;
                let g = self.state.active_character.gender();
                let outfits: Vec<_> = self
                    .catalog
                    .premade_outfits
                    .iter()
                    .filter(|o| o.enabled && o.gender.matches(g))
                    .cloned()
                    .collect();
                if let Some(o) = outfits.get(idx) {
                    let act = self.preview.on_focus(
                        self.state.settings.preview_while_browsing,
                        PreviewTarget {
                            items: o.items.clone(),
                            label: o.name.clone(),
                        },
                        self.elapsed_ms,
                    );
                    self.apply_preview_action(act);
                }
            }
            HitAction::PrimaryPremadeOutfit(oid) => {
                let owned = self.state.owned_outfits.contains(&oid);
                let eff = outfit_effective_price(&self.state, &self.catalog, &oid);
                if !owned && eff > 0 && !self.state.settings.free_mode {
                    self.modal = ModalKind::ConfirmPurchaseOutfit(oid);
                } else {
                    self.commit_outfit_now(oid, !owned);
                }
            }
            HitAction::CreateCustomOutfitPrompt => {
                self.text_buf = self.default_outfit_name();
                self.modal = ModalKind::NewOutfitName;
            }
            HitAction::EquipCustomOutfit(cid) => {
                let items = self
                    .state
                    .active_profile()
                    .custom_outfits
                    .iter()
                    .find(|o| o.id == cid)
                    .map(|o| o.items.clone());
                if let Some(items) = items {
                    for &it in &items {
                        let _ = self.state.equip_item(&self.catalog, it);
                    }
                    #[cfg(windows)]
                    {
                        let id = bodysor_bridge::next_cmd_id();
                        bodysor_bridge::enqueue(BridgeCmd::EquipOutfit { id, items, animate: self.state.settings.dress_animation });
                    }
                    self.persist();
                    self.toast("Equipped custom outfit", false);
                }
            }
            HitAction::PreviewCustomOutfit(cid) => {
                let outfit = self
                    .state
                    .active_profile()
                    .custom_outfits
                    .iter()
                    .find(|o| o.id == cid)
                    .cloned();
                if let Some(o) = outfit {
                    let same = self
                        .preview
                        .active_target()
                        .is_some_and(|t| t.label == o.name && t.items == o.items);
                    if same {
                        self.cancel_active_preview();
                        self.toast("Preview ended", false);
                    } else {
                        let act = self.preview.apply_manual(PreviewTarget {
                            items: o.items,
                            label: o.name.clone(),
                        });
                        self.apply_preview_action(act);
                        self.toast(format!("Previewing {}", o.name), false);
                    }
                }
            }
            HitAction::RefreshCustomOutfitThumb(cid) => {
                let outfit = self
                    .state
                    .active_profile()
                    .custom_outfits
                    .iter()
                    .find(|o| o.id == cid)
                    .cloned();
                if let Some(o) = outfit {
                    self.cam_focus = bodysor_core::ui::CameraFocus::FullBody;
                    self.cam_preset = bodysor_core::ui::CameraPreset::FullBody;
                    self.cam_yaw = 0.0;
                    self.cam_pitch = 0.0;
                    self.push_camera();
                    let already_worn = self.state.active_profile().all_worn_items() == o.items;
                    let restore_after = if !already_worn && !o.items.is_empty() {
                        let act = self.preview.apply_manual(PreviewTarget {
                            items: o.items,
                            label: o.name,
                        });
                        self.apply_preview_action(act);
                        true
                    } else {
                        false
                    };
                    let delay = if restore_after { 450 } else { 150 };
                    self.pending_thumb_capture = Some((
                        cid,
                        Instant::now() + std::time::Duration::from_millis(delay),
                        restore_after,
                    ));
                    self.toast("Retaking outfit thumbnail...", false);
                }
            }
            HitAction::UpdateCustomOutfit(cid) => {
                if self.state.update_custom_outfit(&cid) {
                    self.persist();
                    self.pending_thumb_capture = Some((
                        cid,
                        Instant::now() + std::time::Duration::from_millis(160),
                        false,
                    ));
                    self.toast("Updated outfit and retaking thumbnail", false);
                }
            }
            HitAction::DuplicateCustomOutfit(cid) => {
                if self.state.active_profile().custom_outfits.len() >= 50 {
                    self.toast("Your clothing bag is full (50 outfits). Delete one to duplicate another.", true);
                } else if let Some(new_id) = self
                    .state
                    .duplicate_custom_outfit(&cid, now_unix())
                {
                    crate::bodysor_thumbs::copy_thumb(&cid, &new_id);
                    self.persist();
                    self.toast("Duplicated custom outfit", false);
                }
            }
            HitAction::RenameCustomOutfitPrompt(cid) => {
                self.text_buf = self
                    .state
                    .active_profile()
                    .custom_outfits
                    .iter()
                    .find(|o| o.id == cid)
                    .map_or_else(String::new, |o| o.name.clone());
                self.modal = ModalKind::RenameOutfit(cid);
            }
            HitAction::DeleteCustomOutfit(cid) => {
                if self.state.delete_custom_outfit(&cid) {
                    crate::bodysor_thumbs::delete_thumb(&cid);
                    self.thumb_cache.remove(&cid);
                    self.persist();
                    self.toast("Deleted custom outfit", false);
                }
            }
            HitAction::ToggleOutfitStripped => {
                #[cfg(windows)]
                {
                    let id = bodysor_bridge::next_cmd_id();
                    bodysor_bridge::enqueue(BridgeCmd::ToggleOutfit { id });
                }
                #[cfg(not(windows))]
                {
                    self.outfit_stripped = !self.outfit_stripped;
                }
            }
            HitAction::SelectCameraPreset(p) => {
                self.cam_focus = bodysor_core::ui::CameraFocus::Auto;
                self.cam_preset = p;
                self.cam_yaw = 0.0;
                self.cam_pitch = 0.0;
                self.push_camera();
            }
            HitAction::CameraYaw(d) => {
                self.cam_yaw = (self.cam_yaw + d) % 360.0;
                self.push_camera();
            }
            HitAction::CameraZoom(d) => {
                self.cam_zoom = (self.cam_zoom + d).clamp(0.45, 2.6);
                self.push_camera();
            }
            HitAction::SaveCharPrompt => {
                self.text_buf = self.default_look_name();
                self.modal = ModalKind::SaveCharName;
            }
            HitAction::LoadSavedChar(sid) => {
                if self.state.load_appearance(&sid) {
                    self.auto_load_active_character();
                    self.persist();
                    self.toast("Loaded saved appearance", false);
                }
            }
            HitAction::DeleteSavedChar(sid) => {
                if self.state.delete_appearance(&sid) {
                    self.persist();
                    self.toast("Deleted saved appearance", false);
                }
            }
            HitAction::SwitchCharacter(who) => {
                self.cancel_active_preview();
                self.state.active_character = who;
                self.category_idx = 0;
                self.item_cursor = 0;
                self.item_scroll.reset();
                self.auto_load_active_character();
                self.persist();
            }
            HitAction::ToggleFreeMode => {
                self.state.settings.free_mode = !self.state.settings.free_mode;
                self.persist();
            }
            HitAction::StartRebindOpenKey => {
                self.rebinding_open_key = true;
            }
            HitAction::ManualSave => {
                self.persist();
                self.toast("Saved bodySOR state & backup", false);
            }
            HitAction::RunViseSorMigration => {
                self.state.migrated_from_visesor = false;
                if let Some(rep) = try_auto_migrate_visesor(&mut self.state) {
                    self.auto_load_active_character();
                    self.persist();
                    self.toast(
                        format!(
                            "Imported {} Jason & {} Lucia controls from viseSOR",
                            rep.jason_controls, rep.lucia_controls
                        ),
                        false,
                    );
                } else {
                    self.toast("No viseSOR body shape settings file found to import", true);
                }
            }
            HitAction::SaveDebugReport => {
                self.save_debug_report();
            }
            HitAction::SelectAdminSubTab(st) => {
                self.admin_subtab = st;
                self.admin_scroll.reset();
                self.focused_hit = None;
            }
            HitAction::ToggleAdminLock => {
                let ts = now_unix();
                if self.state.admin.unlocked {
                    admin::lock(&mut self.state, ts);
                    self.toast("Management panel locked", false);
                } else {
                    admin::unlock(&mut self.state, ts);
                    self.toast("Management panel unlocked", false);
                }
                self.persist();
            }
            HitAction::OpenAdminPinPrompt => {
                self.text_buf.clear();
                self.modal = ModalKind::AdminPinEntry;
            }
            HitAction::OpenAdminSetPinPrompt => {
                self.text_buf.clear();
                self.modal = ModalKind::AdminSetPin;
            }
            HitAction::AdminToggleItemEnabled(id) => {
                let cur = self.catalog.get(id).map_or(true, |i| i.enabled);
                let ov = ItemOverride {
                    enabled: Some(!cur),
                    ..Default::default()
                };
                if admin::edit_item(&mut self.state, &mut self.catalog, id, ov, now_unix()).is_ok()
                {
                    self.persist();
                }
            }
            HitAction::AdminToggleItemFeatured(id) => {
                let cur = self.catalog.get(id).map_or(false, |i| i.featured);
                let ov = ItemOverride {
                    featured: Some(!cur),
                    ..Default::default()
                };
                if admin::edit_item(&mut self.state, &mut self.catalog, id, ov, now_unix()).is_ok()
                {
                    self.persist();
                }
            }
            HitAction::AdminEditItemPricePrompt(id) => {
                self.text_buf = self
                    .catalog
                    .get(id)
                    .map_or_else(String::new, |i| i.base_price.to_string());
                self.modal = ModalKind::AdminEditPrice(id);
            }
            HitAction::AdminGrantItem(id) => {
                if admin::grant_item(&mut self.state, id, now_unix()).is_ok() {
                    self.persist();
                    self.toast("Granted item to wardrobe", false);
                }
            }
            HitAction::AdminRevokeItem(id) => {
                if admin::revoke_item(&mut self.state, id, now_unix()).is_ok() {
                    self.persist();
                    self.toast("Revoked item from wardrobe", false);
                }
            }
            HitAction::AdminGrantOutfit(oid) => {
                if admin::grant_outfit(&mut self.state, &self.catalog, &oid, now_unix()).is_ok() {
                    self.persist();
                    self.toast("Granted pre-made outfit", false);
                }
            }
            HitAction::AdminResetCharacter => {
                let who = self.state.active_character.clone();
                if admin::reset_character(&mut self.state, &who, now_unix()).is_ok() {
                    self.auto_load_active_character();
                    self.persist();
                    self.toast("Reset active character appearance & sliders", false);
                }
            }
            HitAction::AdminAdjustLimit { field, delta } => {
                let mut lim = self.state.admin.slider_limits.clone();
                match field {
                    0 => lim.body_min_pct = (lim.body_min_pct + delta).clamp(-100.0, 0.0),
                    1 => lim.body_max_pct = (lim.body_max_pct + delta).clamp(50.0, 150.0),
                    2 => lim.height_max_pct = (lim.height_max_pct + delta).clamp(105.0, 125.0),
                    3 => lim.face_min_pct = (lim.face_min_pct + delta).clamp(-100.0, 0.0),
                    _ => lim.face_max_pct = (lim.face_max_pct + delta).clamp(25.0, 100.0),
                }
                if admin::set_slider_limits(&mut self.state, lim, now_unix()).is_ok() {
                    self.persist();
                }
            }
            HitAction::ConfirmModal => {
                self.submit_modal();
            }
            HitAction::CloseModal => {
                self.modal = ModalKind::None;
            }
            HitAction::CloseMenu => {
                self.cancel_active_preview();
                self.open = false;
                #[cfg(windows)]
                crate::knobs::set_typing(false);
                crate::knobs::set_bodysor_open(false);
                self.push_camera();
            }
        }
        self.version = self.version.wrapping_add(1);
    }

    fn commit_item_now(&mut self, item_id: u32, buy: bool) {
        self.photo_worn_item = Some(item_id);
        let _ = self.preview.cancel();
        #[cfg(windows)]
        if self.game_connected && self.metaped_ready {
            let cmd_id = bodysor_bridge::next_cmd_id();
            let replace_hashes = self.replace_hashes_for_item(item_id);
            self.pending_commits.push(PendingCommit::Item {
                cmd_id,
                item_id,
                buy,
                created_at: Instant::now(),
            });
            let name = self.catalog.get(item_id).map(|i| i.name.clone()).unwrap_or_default();
            crate::bodysor_breadcrumbs::step(format!("about to wear {name} (id {item_id}, 0x{item_id:08X}) buy={buy}"));
            bodysor_bridge::enqueue(BridgeCmd::EquipItem {
                id: cmd_id,
                item_hash: item_id,
                replace_hashes,
            });
            return;
        }
        // Offline / preview mode fallback
        if buy {
            if let Err(e) = purchase_item(&mut self.state, &self.catalog, item_id) {
                self.detail_toast(
                    &format!("Purchase failed: {e:?}"),
                    "Purchase failed. Check your balance and try again.",
                    true,
                );
                return;
            }
        } else if self.state.settings.free_mode {
            self.state.owned_items.insert(item_id);
        }
        let _ = self.state.equip_item(&self.catalog, item_id);
        self.persist();
        self.toast(
            if buy {
                "Purchased & equipped item"
            } else {
                "Item equipped"
            },
            false,
        );
    }

    fn commit_outfit_now(&mut self, outfit_id: String, buy: bool) {
        let _ = self.preview.cancel();
        let Some(o) = self.catalog.outfit_by_id(&outfit_id).cloned() else {
            return;
        };
        #[cfg(windows)]
        if self.game_connected && self.metaped_ready {
            let cmd_id = bodysor_bridge::next_cmd_id();
            self.pending_commits.push(PendingCommit::Outfit {
                cmd_id,
                outfit_id,
                items: o.items.clone(),
                buy,
                created_at: Instant::now(),
            });
            bodysor_bridge::enqueue(BridgeCmd::EquipOutfit {
                id: cmd_id,
                items: o.items,
                animate: self.state.settings.dress_animation,
            });
            return;
        }
        if buy {
            if let Err(e) = purchase_outfit(&mut self.state, &self.catalog, &outfit_id) {
                self.detail_toast(
                    &format!("Purchase failed: {e:?}"),
                    "Purchase failed. Check your balance and try again.",
                    true,
                );
                return;
            }
        }
        for &it in &o.items {
            self.state.owned_items.insert(it);
            let _ = self.state.equip_item(&self.catalog, it);
        }
        self.persist();
        self.toast(
            if buy {
                "Purchased & equipped outfit"
            } else {
                "Equipped outfit"
            },
            false,
        );
    }

    fn submit_modal(&mut self) {
        let modal = std::mem::replace(&mut self.modal, ModalKind::None);
        let txt = self.text_buf.trim().to_string();
        match modal {
            ModalKind::ConfirmPurchaseItem(id) => self.commit_item_now(id, true),
            ModalKind::ConfirmPurchaseOutfit(oid) => self.commit_outfit_now(oid, true),
            ModalKind::ConfirmBuyAll(scope) => {
                self.buy_all_now(scope);
            }
            ModalKind::NewOutfitName => {
                let name = if txt.is_empty() {
                    self.default_outfit_name()
                } else {
                    txt
                };
                if self.state.active_profile().custom_outfits.len() >= 50 {
                    self.toast("Your clothing bag is full (50 outfits). Delete one to save another.", true);
                    return;
                }
                let worn = self.state.active_profile().all_worn_items();
                self.state.create_custom_outfit(name, worn, now_unix());
                if let Some(new_id) = self.state.active_profile().custom_outfits.last().map(|o| o.id.clone()) {
                    self.pending_thumb_capture = Some((
                        new_id,
                        Instant::now() + std::time::Duration::from_millis(180),
                        false,
                    ));
                }
                self.persist();
                self.toast("Saved outfit to clothing bag", false);
            }
            ModalKind::RenameOutfit(cid) => {
                if !txt.is_empty() && self.state.rename_custom_outfit(&cid, txt) {
                    self.persist();
                    self.toast("Renamed custom outfit", false);
                }
            }
            ModalKind::SaveCharName => {
                let name = if txt.is_empty() {
                    self.default_look_name()
                } else {
                    txt
                };
                self.state.save_appearance(name, now_unix());
                self.persist();
                self.toast("Saved character appearance snapshot", false);
            }
            ModalKind::AdminPinEntry => {
                match admin::unlock_with_pin(&mut self.state, &txt, now_unix()) {
                    Ok(()) => {
                        self.persist();
                        self.toast("Management unlocked", false);
                    }
                    Err(_) => {
                        self.persist();
                        self.toast("Incorrect PIN", true);
                    }
                }
            }
            ModalKind::AdminSetPin => match admin::set_pin(&mut self.state, &txt, now_unix()) {
                Ok(()) => {
                    self.persist();
                    self.toast(
                        if txt.is_empty() {
                            "Cleared PIN (local toggle active)"
                        } else {
                            "Updated Management PIN"
                        },
                        false,
                    );
                }
                Err(_) => self.toast("PIN must be 4-16 characters (or blank to clear)", true),
            },
            ModalKind::AdminEditPrice(id) => {
                if let Ok(price) = txt.parse::<u32>() {
                    let ov = ItemOverride {
                        price: Some(price),
                        ..Default::default()
                    };
                    if admin::edit_item(&mut self.state, &mut self.catalog, id, ov, now_unix())
                        .is_ok()
                    {
                        self.persist();
                        self.toast(format!("Updated item price to ${price}"), false);
                    }
                } else {
                    self.toast("Enter a valid whole number price", true);
                }
            }
            ModalKind::ShareOutfitResult => {}
            ModalKind::ImportOutfitCode => {
                let resolved: Result<bodysor_core::share::SharePayload, String> = {
                    let trimmed = txt.trim();
                    if trimmed.starts_with(bodysor_core::share::OFFLINE_PREFIX) || trimmed.starts_with("bsor1-") {
                        bodysor_core::share::decode_offline_code(trimmed).map_err(|e| e.user_message())
                    } else if let Some(norm) = bodysor_core::share::normalize_short_code(trimmed) {
                        if let Some((ref c, ref r)) = self.share_lookup_result && c == &norm {
                            r.clone()
                        } else if self.share_lookup_pending {
                            Err("Still looking up that 12-character code...".into())
                        } else {
                            Err("Wait for the code lookup to finish first.".into())
                        }
                    } else {
                        Err("Enter a 12-character code or a BSOR1- offline code.".into())
                    }
                };
                match resolved {
                    Ok(payload) => {
                        if self.state.active_profile().custom_outfits.len() >= 50 {
                            self.toast("Your clothing bag is full (50 outfits). Delete one first.", true);
                            return;
                        }
                        let owned_n = payload.items.iter().filter(|id| self.state.owned_items.contains(id)).count();
                        let missing_n = payload.items.len().saturating_sub(owned_n);
                        let name = payload.name.clone();
                        self.state.create_custom_outfit(payload.name, payload.items, now_unix());
                        self.cancel_active_preview();
                        self.persist();
                        if missing_n == 0 {
                            self.toast(format!("Imported \"{name}\" into your clothing bag."), false);
                        } else {
                            self.toast(format!("Imported \"{name}\" ({owned_n} owned, {missing_n} missing)."), false);
                        }
                    }
                    Err(e) => {
                        self.modal = ModalKind::ImportOutfitCode;
                        self.toast(e, true);
                    }
                }
            }
            ModalKind::None => {}
        }
    }

    #[cfg(windows)]
    pub fn drain_bridge_results(&mut self) {
        for res in bodysor_bridge::drain_results() {
            if let Some(i) = self.expired_commits.iter().position(|p| p.id() == res.id) {
                let late = self.expired_commits.remove(i);
                bodysor_bridge::diag_log(format!(
                    "ui: late result for clothing change id={} ok={}",
                    res.id, res.ok
                ));
                self.pending_commits.push(late);
            }
            if let BridgeResultKind::WardrobeSyncBatch { added, no_slot } = res.kind {
                for id in added {
                    self.state.synced_wardrobe_items.insert(id);
                    self.state.failed_wardrobe_items.remove(&id);
                }
                for id in no_slot {
                    self.state.failed_wardrobe_items.insert(id, "no in-game wardrobe slot".into());
                }
                self.persist();
                continue;
            }
            if let BridgeResultKind::ToggleOutfit { stripped } = res.kind {
                self.outfit_stripped = stripped;
                if res.ok {
                    self.toast(
                        if stripped {
                            "Outfit hidden"
                        } else {
                            "Outfit restored"
                        },
                        false,
                    );
                } else {
                    self.detail_toast(
                        &format!("outfit toggle id={} failed: {}", res.id, res.message),
                        "Couldn't change your outfit. Please try again.",
                        true,
                    );
                }
                continue;
            }
            if let Some(pos) = self.pending_commits.iter().position(|p| match p {
                PendingCommit::Item { cmd_id, .. } | PendingCommit::Outfit { cmd_id, .. } => {
                    *cmd_id == res.id
                }
            }) {
                let commit = self.pending_commits.remove(pos);
                if !res.ok {
                    let (item_id, step, name) = match &commit {
                        PendingCommit::Item { item_id, .. } => {
                            let name = self.catalog.get(*item_id).map(|i| i.name.clone()).unwrap_or_else(|| "item".into());
                            (*item_id, "wear or buy item", name)
                        }
                        PendingCommit::Outfit { outfit_id, items, .. } => {
                            let name = self.catalog.outfit_by_id(outfit_id).map(|o| o.name.clone()).unwrap_or_else(|| outfit_id.clone());
                            (items.first().copied().unwrap_or(0), "wear outfit", name)
                        }
                    };
                    crate::bodysor_breadcrumbs::clothing_failure(&name, item_id, step, &res.message);
                    self.detail_toast(
                        &format!("commit id={} failed: {}", res.id, res.message),
                        "Couldn't apply that change. You weren't charged.",
                        true,
                    );
                    continue;
                }
                match commit {
                    PendingCommit::Item { item_id, buy, .. } => {
                        if buy {
                            let before_bal = self.state.wallet_balance;
                            if let Err(e) = purchase_item(&mut self.state, &self.catalog, item_id) {
                                self.detail_toast(
                                    &format!("Purchase error: {e:?}"),
                                    "The item was applied, but the purchase couldn't be recorded.",
                                    true,
                                );
                                continue;
                            }
                            let spent = before_bal.saturating_sub(self.state.wallet_balance);
                            if spent > 0 && !self.state.settings.free_mode {
                                bodysor_bridge::enqueue(BridgeCmd::SpendGameCash { amount: spent as i64 });
                            }
                        } else if self.state.settings.free_mode {
                            self.state.owned_items.insert(item_id);
                        }
                        let _ = self.state.equip_item(&self.catalog, item_id);
                        self.persist();
                        if buy || self.state.settings.free_mode {
                            self.queue_unsynced_wardrobe_items();
                        }
                        self.toast(
                            if buy {
                                "Purchased & equipped"
                            } else {
                                "Equipped"
                            },
                            false,
                        );
                    }
                    PendingCommit::Outfit {
                        outfit_id,
                        items,
                        buy,
                        ..
                    } => {
                        if buy {
                            let before_bal = self.state.wallet_balance;
                            if let Err(e) =
                                purchase_outfit(&mut self.state, &self.catalog, &outfit_id)
                            {
                                self.detail_toast(
                                    &format!("Purchase error: {e:?}"),
                                    "The item was applied, but the purchase couldn't be recorded.",
                                    true,
                                );
                                continue;
                            }
                            let spent = before_bal.saturating_sub(self.state.wallet_balance);
                            if spent > 0 && !self.state.settings.free_mode {
                                bodysor_bridge::enqueue(BridgeCmd::SpendGameCash { amount: spent as i64 });
                            }
                        }
                        for it in items {
                            self.state.owned_items.insert(it);
                            let _ = self.state.equip_item(&self.catalog, it);
                        }
                        self.persist();
                        if buy || self.state.settings.free_mode {
                            self.queue_unsynced_wardrobe_items();
                        }
                        self.toast(
                            if buy {
                                "Purchased & equipped outfit"
                            } else {
                                "Equipped outfit"
                            },
                            false,
                        );
                    }
                }
            } else if !res.ok {
                let friendly = match res.kind {
                    BridgeResultKind::PreviewItem(_) | BridgeResultKind::PreviewOutfit(_) => {
                        "Couldn't preview this item. Try another one."
                    }
                    BridgeResultKind::RemoveItem(_) => "Couldn't remove this item.",
                    BridgeResultKind::CancelPreview => "Couldn't fully restore your previous look.",
                    _ => "Couldn't apply all of these clothes. Please try again.",
                };
                self.detail_toast(
                    &format!("clothing action id={} failed: {}", res.id, res.message),
                    friendly,
                    true,
                );
            }
        }
    }
}
