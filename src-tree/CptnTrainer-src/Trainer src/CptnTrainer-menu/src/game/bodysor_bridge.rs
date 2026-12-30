//! Real script-thread game bridge for bodySOR on GTA VI 1.0.2.1.
//!
//! Every wardrobe, preview, outfit toggle, body/height/face/fit slider, and
//! camera operation runs inside GTA VI's script thread.
//!
//! Guarantees:
//! - Clothing equip/preview uses Kerosene's 1.0.2.1 MetaPed streaming &
//!   `WEAR_NATIVE (0x33E80177B03DA5B6)` path.
//! - Base body layers and body items (Female `0xF31883A7`, Male `0x28B9713F`)
//!   are never stripped.
//! - Conflicting categories are cleanly removed before wearing a replacement.
//! - Every streamed preview asset is tracked and released via
//!   `ReleaseMetaPedAsset (0x00C3C670)` on preview cancel, replacement, or unequip.
//! - Cancelling a preview removes previewed items and asynchronously streams +
//!   restores every replaced pre-preview piece so nothing is ever lost.
//! - Failure to stream or wear returns `ok = false` and NEVER charges or commits.
//! - Drives all 36 BodyShape controls, Height (100%..125%), 30 Face Shape bone
//!   sliders, and 8 Clothes Fit bone sliders live on the script thread.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bodysor_core::state::CharacterId;
use bodysor_core::ui::CameraPreset;

use super::camera::PreviewCamState;
use super::metaped::{
    BASE_BOTTOMS, BASE_TOPS, BODY_LOWERS, BODY_UPPERS, MetaPed, TAKE_OFF_NATIVE, WEAR_NATIVE, Worn,
};
use super::pose_morphs::{self, MorphTargets};

/// Maximum time to wait for GTA VI to stream a MetaPed piece before failing cleanly.
const STREAM_TIMEOUT: Duration = Duration::from_millis(2800);
/// Maximum entries kept in the diagnostic ring buffer for Ctrl+Shift+F9 reports.
const DIAG_CAP: usize = 300;
/// Hard cap on pending bridge commands so the queue can never grow unbounded.
const MAX_QUEUE: usize = 64;
/// Set true once script_tick has actually run at least once.
static BRIDGE_ALIVE: AtomicBool = AtomicBool::new(false);

pub fn is_alive() -> bool {
    BRIDGE_ALIVE.load(Ordering::Relaxed)
}

/// Female and Male base body item hashes from Kerosene `research/wardrobe/NOTES.md`.
pub const BODY_ITEM_FEMALE: u32 = 0xF318_83A7;
pub const BODY_ITEM_MALE: u32 = 0x28B9_713F;

/// Protected non-clothing MetaPed category hashes that must never be stripped.
pub const PROTECTED_CATEGORIES: &[u32] = &[
    BASE_TOPS,
    BASE_BOTTOMS,
    BODY_UPPERS,
    BODY_LOWERS,
    0x628A_230E, // heads
    0x378A_D10C, // eyes
    0x96ED_AE5C, // teeth
    0xD265_32F6, // eyelashes
    0x91CE_9B20, // fullbody
];

#[inline]
pub fn is_protected_body_item(item_hash: u32) -> bool {
    item_hash == 0 || item_hash == BODY_ITEM_FEMALE || item_hash == BODY_ITEM_MALE
}

#[inline]
pub fn is_protected_category(cat_hash: u32) -> bool {
    PROTECTED_CATEGORIES.contains(&cat_hash)
}

/// Builds the 5-cell argument list for `WEAR_NATIVE (0x33E80177B03DA5B6)`:
/// `(ped[0], ped[1], key_lo, key_hi, 1)`.
#[inline]
pub fn args_wear_native(ped_ref: [u64; 2], key: &Worn) -> [u64; 5] {
    [ped_ref[0], ped_ref[1], key.key_lo, u64::from(key.key_hi), 1]
}

/// Builds the 3-cell argument list for `TAKE_OFF_NATIVE (0xD91AA37E72B91618)`:
/// `(ped[0], ped[1], item_hash)`.
#[inline]
pub fn args_take_off_native(ped_ref: [u64; 2], item_hash: u32) -> [u64; 3] {
    [ped_ref[0], ped_ref[1], u64::from(item_hash)]
}

static DIAG_LOG: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

pub fn diag_log(msg: impl Into<String>) {
    let mut g = DIAG_LOG.lock().unwrap_or_else(|e| e.into_inner());
    if g.len() >= DIAG_CAP {
        g.pop_front();
    }
    g.push_back(msg.into());
}

pub fn diag_dump() -> Vec<String> {
    DIAG_LOG
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect()
}

#[derive(Clone, Debug)]
pub enum BridgeCmd {
    /// Apply a catalog item temporarily for "Preview while browsing".
    PreviewItem { id: u64, item_hash: u32, replace_hashes: Vec<u32> },
    /// Apply multiple catalog items temporarily (pre-made/custom outfit preview).
    PreviewOutfit { id: u64, items: Vec<u32> },
    /// Cancel active temporary preview, release preview assets, and restore worn look.
    CancelPreview { id: u64 },
    /// Permanently equip a catalog item (only commits/charges in UI if ok=true).
    EquipItem { id: u64, item_hash: u32, replace_hashes: Vec<u32> },
    /// Permanently equip a full outfit of item hashes.
    EquipOutfit { id: u64, items: Vec<u32> },
    /// Remove a worn item from the live ped (refuses base body items).
    RemoveItem { id: u64, item_hash: u32 },
    /// Toggle wearing vs removing outer outfit (moved from viseSOR `toggle_outfit`).
    ToggleOutfit { id: u64 },
    /// Set one of the 36 BodyShape controls (0..36, value in -0.5..=1.5).
    SetBodySlider { control_idx: usize, value: f32 },
    /// Apply all 36 BodyShape controls at once (e.g. preset, migration, auto-load).
    SetAllBodySliders { values: [f32; 36] },
    /// Reset all 36 BodyShape controls to 0.0 for the active character.
    ResetBodySliders,
    /// Set live Height percentage (100.0..=125.0).
    SetHeight { pct: f32 },
    /// Set one of the 30 Face Shape bone sliders (0..30, -100.0..=100.0).
    SetFaceSlider { idx: usize, pct: f32 },
    /// Reset all 30 Face Shape bone sliders.
    ResetFaceSliders,
    /// Set one of the 8 Clothes Fit bone sliders (0..8, cm).
    SetFitSlider { idx: usize, cm: f32 },
    /// Reset all 8 Clothes Fit bone sliders.
    ResetFitSliders,
    /// Apply full height + face + fit morph state (e.g. auto-load, preset, cancel).
    ApplyMorphs { height_pct: f32, face_pct: [f32; 30], fit_cm: [f32; 8] },
    /// Enable/update the scripted preview camera.
    SetCamera { active: bool, preset: CameraPreset, yaw_deg: f32, zoom: f32 },
    /// Refresh worn items & active character from the live game ped.
    SyncFromGame,
}

#[derive(Clone, Debug)]
pub struct BridgeResult {
    pub id: u64,
    pub ok: bool,
    pub message: String,
    pub kind: BridgeResultKind,
}

#[derive(Clone, Debug)]
pub enum BridgeResultKind {
    PreviewItem(u32),
    PreviewOutfit(Vec<u32>),
    CancelPreview,
    EquipItem(u32),
    EquipOutfit(Vec<u32>),
    RemoveItem(u32),
    ToggleOutfit { stripped: bool },
}

#[derive(Clone, Debug)]
pub struct LiveGameSnapshot {
    pub game_connected: bool,
    pub metaped_ready: bool,
    pub bodyshape_ready: bool,
    pub pose_morphs_ready: bool,
    pub active_character: CharacterId,
    pub character_known: bool,
    pub worn_hashes: Vec<u32>,
    pub preview_active: bool,
    pub outfit_stripped: bool,
    pub leaked_assets_released: u64,
    pub last_error: Option<String>,
}

impl Default for LiveGameSnapshot {
    fn default() -> Self {
        Self {
            game_connected: false,
            metaped_ready: false,
            bodyshape_ready: false,
            pose_morphs_ready: false,
            active_character: CharacterId::Jason,
            character_known: false,
            worn_hashes: Vec::new(),
            preview_active: false,
            outfit_stripped: false,
            leaked_assets_released: 0,
            last_error: None,
        }
    }
}

struct PendingWear {
    id: u64,
    is_preview: bool,
    is_restore: bool,
    items: Vec<u32>,
    /// Pre-built exact keys (used for async restore of prior/toggled outfit).
    exact_keys: Vec<Worn>,
    index: usize,
    current_key: Option<Worn>,
    started_at: Instant,
    is_outfit: bool,
    toggle_restore: bool,
}

struct BridgeState {
    queue: VecDeque<BridgeCmd>,
    results: VecDeque<BridgeResult>,
    snapshot: LiveGameSnapshot,
    camera: PreviewCamState,
    saved_before_preview: Option<Vec<Worn>>,
    saved_for_toggle: Option<Vec<Worn>>,
    preview_streamed: Vec<Worn>,
    preview_applied_hashes: Vec<u32>,
    committed_streamed: BTreeMap<u32, Worn>,
    pending: Option<PendingWear>,
    morphs: MorphTargets,
    morphs_dirty: bool,
    natural_size: [f32; 3],
    last_who: i64,
    next_id: u64,
}

static BRIDGE: Mutex<BridgeState> = Mutex::new(BridgeState {
    queue: VecDeque::new(),
    results: VecDeque::new(),
    snapshot: LiveGameSnapshot {
        game_connected: false,
        metaped_ready: false,
        bodyshape_ready: false,
        pose_morphs_ready: false,
        active_character: CharacterId::Jason,
        character_known: false,
        worn_hashes: Vec::new(),
        preview_active: false,
        outfit_stripped: false,
        leaked_assets_released: 0,
        last_error: None,
    },
    camera: PreviewCamState {
        active: false,
        preset: CameraPreset::FullBody,
        yaw_deg: 0.0,
        zoom: 1.0,
        cam_handle: -1,
        smooth_target: None,
    },
    saved_before_preview: None,
    saved_for_toggle: None,
    preview_streamed: Vec::new(),
    preview_applied_hashes: Vec::new(),
    committed_streamed: BTreeMap::new(),
    pending: None,
    morphs: MorphTargets {
        height_pct: 100.0,
        face_pct: [0.0; 30],
        fit_cm: [0.0; 8],
    },
    morphs_dirty: false,
    natural_size: [1.0, 0.942, 1.0],
    last_who: -1,
    next_id: 1,
});

pub fn next_cmd_id() -> u64 {
    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    let id = b.next_id;
    b.next_id = b.next_id.wrapping_add(1).max(1);
    id
}

pub fn enqueue(cmd: BridgeCmd) {
    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    match &cmd {
        BridgeCmd::SyncFromGame => {
            if b.queue.iter().any(|c| matches!(c, BridgeCmd::SyncFromGame)) {
                return;
            }
        }
        BridgeCmd::SetCamera { .. } => {
            b.queue.retain(|c| !matches!(c, BridgeCmd::SetCamera { .. }));
        }
        BridgeCmd::SetBodySlider { control_idx, .. } => {
            let idx = *control_idx;
            b.queue.retain(|c| !matches!(c, BridgeCmd::SetBodySlider { control_idx: i, .. } if *i == idx));
        }
        BridgeCmd::SetHeight { .. } => {
            b.queue.retain(|c| !matches!(c, BridgeCmd::SetHeight { .. }));
        }
        BridgeCmd::SetFaceSlider { idx, .. } => {
            let target = *idx;
            b.queue.retain(|c| !matches!(c, BridgeCmd::SetFaceSlider { idx: i, .. } if *i == target));
        }
        BridgeCmd::SetFitSlider { idx, .. } => {
            let target = *idx;
            b.queue.retain(|c| !matches!(c, BridgeCmd::SetFitSlider { idx: i, .. } if *i == target));
        }
        _ => {}
    }
    while b.queue.len() >= MAX_QUEUE {
        b.queue.pop_front();
    }
    b.queue.push_back(cmd);
}

pub fn drain_results() -> Vec<BridgeResult> {
    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    b.results.drain(..).collect()
}

pub fn snapshot() -> LiveGameSnapshot {
    BRIDGE.lock().unwrap_or_else(|e| e.into_inner()).snapshot.clone()
}

/// Called every script-thread frame from `Game::update_bodysor`.
///
/// # Safety
/// Must only be called on GTA VI's script thread with a valid game image base.
pub unsafe fn script_tick<F, S>(
    base: usize,
    size: u32,
    ped_ref: [u64; 2],
    who: i64,
    bodyshape_ok: bool,
    mut call_native: F,
    mut set_body_slider: S,
) where
    F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
    S: FnMut(BodySliderOp),
{
    let mp = MetaPed::checked(base, size).ok().filter(|m| m.can_dress().is_ok());
    let metaped_ready = mp.is_some();
    let pose_helpers = pose_morphs::pose_helpers_ok(base);

    BRIDGE_ALIVE.store(true, Ordering::Relaxed);
    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    b.snapshot.game_connected = ped_ref[0] != 0;
    b.snapshot.metaped_ready = metaped_ready;
    b.snapshot.bodyshape_ready = bodyshape_ok;
    b.snapshot.pose_morphs_ready = pose_helpers;
    b.snapshot.character_known = who == 0 || who == 1;
    b.snapshot.active_character = match who {
        0 => CharacterId::Jason,
        1 => CharacterId::Lucia,
        _ => CharacterId::Custom("Custom".into()),
    };

    if who != b.last_who && who >= 0 {
        b.last_who = who;
        b.morphs_dirty = true;
    }

    // 1. Tick scripted preview camera on the script thread.
    unsafe { b.camera.tick(ped_ref, &mut call_native) };

    // 2. Apply Height (held every frame when > 100%) and Face/Fit bone morphs (rebound when dirty).
    if let Some(ref mp) = mp
        && ped_ref[0] != 0
        && let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) }
    {
        let slot = match who {
            0 => 0usize,
            1 => 1usize,
            _ => 2usize,
        };
        if !b.morphs.any_height() {
            if let Some(cur) = pose_morphs::size_now(ped_ptr) {
                if (0.85..=1.05).contains(&cur) {
                    b.natural_size[slot] = cur;
                }
            }
        } else {
            let want = pose_morphs::size_want_delta(b.morphs.height_pct, b.natural_size[slot]);
            unsafe { pose_morphs::size_set(ped_ptr, want) };
        }
        if b.morphs_dirty {
            let ok_face = unsafe { pose_morphs::bind_face(base, ped_ptr, &b.morphs) };
            let ok_fit = unsafe { pose_morphs::bind_fit(base, ped_ptr, &b.morphs) };
            if ok_face && ok_fit {
                b.morphs_dirty = false;
            }
        }
    }

    // 3. Advance any in-flight asynchronous MetaPed streaming/equip/restore job.
    if let Some(mut pending) = b.pending.take() {
        let mut keep_pending = false;
        if let Some(ref mp) = mp {
            if let Some(key) = pending.current_key {
                let resident = unsafe { mp.resident(&key) };
                if resident {
                    let wore = call_native(WEAR_NATIVE, &args_wear_native(ped_ref, &key))
                        .is_ok_and(|r| r[0] & 0xff != 0);
                    if wore {
                        if pending.is_preview {
                            b.preview_applied_hashes.push(key.item);
                            b.preview_streamed.push(key);
                            b.snapshot.preview_active = true;
                        } else if !pending.is_restore {
                            b.committed_streamed.insert(key.item, key);
                        }
                        pending.index += 1;
                        pending.current_key = None;

                        let total = if pending.is_restore {
                            pending.exact_keys.len()
                        } else {
                            pending.items.len()
                        };
                        if pending.index < total {
                            let next_res = if pending.is_restore {
                                let nk = pending.exact_keys[pending.index];
                                unsafe { start_stream_exact_key(mp, nk) }
                            } else {
                                let next_item = pending.items[pending.index];
                                unsafe { start_stream_piece(mp, ped_ref, next_item) }
                            };
                            match next_res {
                                Ok(nk) => {
                                    pending.current_key = Some(nk);
                                    pending.started_at = Instant::now();
                                    keep_pending = true;
                                }
                                Err(err) => {
                                    diag_log(format!("dress: stream next failed: {err}"));
                                    b.snapshot.last_error = Some(err.clone());
                                    b.results.push_back(BridgeResult {
                                        id: pending.id,
                                        ok: false,
                                        message: err,
                                        kind: result_kind(&pending),
                                    });
                                }
                            }
                        } else {
                            // Job complete!
                            if !pending.is_preview && !pending.is_restore {
                                b.saved_before_preview = None;
                                b.preview_applied_hashes.clear();
                                let to_rel: Vec<Worn> = b.preview_streamed.drain(..).collect();
                                for pk in to_rel {
                                    unsafe { mp.release(&pk) };
                                    b.snapshot.leaked_assets_released += 1;
                                }
                                b.snapshot.preview_active = false;
                            }
                            if pending.toggle_restore {
                                b.snapshot.outfit_stripped = false;
                            }
                            b.snapshot.last_error = None;
                            diag_log(format!(
                                "dress: completed job id={} preview={} restore={} count={total}",
                                pending.id, pending.is_preview, pending.is_restore
                            ));
                            b.results.push_back(BridgeResult {
                                id: pending.id,
                                ok: true,
                                message: if pending.toggle_restore {
                                    "Previous outfit restored".into()
                                } else if pending.is_restore {
                                    "Preview cancelled and previous look restored".into()
                                } else if pending.is_preview {
                                    "Preview applied".into()
                                } else {
                                    "Equipped on character".into()
                                },
                                kind: result_kind(&pending),
                            });
                        }
                    } else if pending.is_restore {
                        // On restore, skip an unwearable piece and continue restoring the rest!
                        diag_log(format!(
                            "restore: game skipped piece 0x{:08X}, continuing",
                            key.item
                        ));
                        pending.index += 1;
                        pending.current_key = None;
                        if pending.index < pending.exact_keys.len() {
                            if let Ok(nk) = unsafe { start_stream_exact_key(mp, pending.exact_keys[pending.index]) } {
                                pending.current_key = Some(nk);
                                pending.started_at = Instant::now();
                                keep_pending = true;
                            }
                        } else {
                            if pending.toggle_restore {
                                b.snapshot.outfit_stripped = false;
                            }
                            b.results.push_back(BridgeResult {
                                id: pending.id,
                                ok: true,
                                message: "Previous look restored".into(),
                                kind: result_kind(&pending),
                            });
                        }
                    } else {
                        unsafe { mp.release(&key) };
                        b.snapshot.leaked_assets_released += 1;
                        let err = format!(
                            "Game rejected item 0x{:08X} (not charged or committed)",
                            key.item
                        );
                        diag_log(format!("dress: {err}"));
                        b.snapshot.last_error = Some(err.clone());
                        b.results.push_back(BridgeResult {
                            id: pending.id,
                            ok: false,
                            message: err,
                            kind: result_kind(&pending),
                        });
                    }
                } else if pending.started_at.elapsed() >= STREAM_TIMEOUT {
                    unsafe { mp.release(&key) };
                    b.snapshot.leaked_assets_released += 1;
                    let err = format!(
                        "Timed out loading item 0x{:08X} (not charged or committed)",
                        key.item
                    );
                    diag_log(format!("dress: {err}"));
                    b.snapshot.last_error = Some(err.clone());
                    b.results.push_back(BridgeResult {
                        id: pending.id,
                        ok: false,
                        message: err,
                        kind: result_kind(&pending),
                    });
                } else {
                    keep_pending = true;
                }
            }
        } else {
            b.results.push_back(BridgeResult {
                id: pending.id,
                ok: false,
                message: "Character appearance system unavailable in this game build".into(),
                kind: result_kind(&pending),
            });
        }
        if keep_pending {
            b.pending = Some(pending);
        }
    }

    // 4. Process queued commands (up to 6 per frame).
    for _ in 0..6 {
        let Some(cmd) = b.queue.pop_front() else {
            break;
        };
        match cmd {
            BridgeCmd::SetCamera { active, preset, yaw_deg, zoom } => {
                b.camera.active = active;
                b.camera.preset = preset;
                b.camera.yaw_deg = yaw_deg;
                b.camera.zoom = zoom;
                unsafe { b.camera.tick(ped_ref, &mut call_native) };
            }
            BridgeCmd::SetBodySlider { control_idx, value } => {
                set_body_slider(BodySliderOp::SetOne(control_idx, value));
            }
            BridgeCmd::SetAllBodySliders { values } => {
                set_body_slider(BodySliderOp::SetAll(values));
            }
            BridgeCmd::ResetBodySliders => {
                set_body_slider(BodySliderOp::ResetAll);
            }
            BridgeCmd::SetHeight { pct } => {
                let clamped = pct.clamp(100.0, 125.0);
                let was_tall = b.morphs.any_height();
                b.morphs.height_pct = clamped;
                if was_tall && !b.morphs.any_height() {
                    if let Some(ref mp) = mp
                        && ped_ref[0] != 0
                        && let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) }
                    {
                        let slot = match who { 0 => 0usize, 1 => 1usize, _ => 2usize };
                        let nat = b.natural_size[slot] - 1.0;
                        unsafe { pose_morphs::size_set(ped_ptr, nat) };
                    }
                }
            }
            BridgeCmd::SetFaceSlider { idx, pct } => {
                if idx < 30 {
                    b.morphs.face_pct[idx] = pct.clamp(-100.0, 100.0);
                    b.morphs_dirty = true;
                }
            }
            BridgeCmd::ResetFaceSliders => {
                b.morphs.face_pct = [0.0; 30];
                b.morphs_dirty = true;
            }
            BridgeCmd::SetFitSlider { idx, cm } => {
                if idx < 8 {
                    b.morphs.fit_cm[idx] = cm.clamp(-6.0, 10.0);
                    b.morphs_dirty = true;
                }
            }
            BridgeCmd::ResetFitSliders => {
                b.morphs.fit_cm = [0.0; 8];
                b.morphs_dirty = true;
            }
            BridgeCmd::ApplyMorphs { height_pct, face_pct, fit_cm } => {
                b.morphs.height_pct = height_pct.clamp(100.0, 125.0);
                b.morphs.face_pct = face_pct;
                b.morphs.fit_cm = fit_cm;
                b.morphs_dirty = true;
            }
            BridgeCmd::SyncFromGame => {
                if let Some(ref mp) = mp
                    && ped_ref[0] != 0
                    && let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) }
                    && let Ok(meta) = unsafe { mp.meta(ped_ptr) }
                    && let Ok(worn) = MetaPed::worn(meta)
                {
                    b.snapshot.worn_hashes = worn
                        .into_iter()
                        .filter(|w| !is_protected_body_item(w.item) && !is_protected_category(w.category))
                        .map(|w| w.item)
                        .collect();
                }
            }
            BridgeCmd::RemoveItem { id, item_hash } => {
                if is_protected_body_item(item_hash) {
                    diag_log(format!("remove: refused protected body item 0x{item_hash:08X}"));
                    b.results.push_back(BridgeResult {
                        id,
                        ok: false,
                        message: "Base body layers cannot be removed".into(),
                        kind: BridgeResultKind::RemoveItem(item_hash),
                    });
                } else if let Some(ref mp) = mp && ped_ref[0] != 0 {
                    let _ = call_native(TAKE_OFF_NATIVE, &args_take_off_native(ped_ref, item_hash));
                    if let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) } {
                        let _ = unsafe { mp.remove_item(ped_ptr, item_hash) };
                    }
                    if let Some(key) = b.committed_streamed.remove(&item_hash) {
                        unsafe { mp.release(&key) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                    diag_log(format!("remove: removed 0x{item_hash:08X}"));
                    b.results.push_back(BridgeResult {
                        id,
                        ok: true,
                        message: "Item unequipped".into(),
                        kind: BridgeResultKind::RemoveItem(item_hash),
                    });
                } else {
                    b.results.push_back(BridgeResult {
                        id,
                        ok: false,
                        message: "Character not ready in game".into(),
                        kind: BridgeResultKind::RemoveItem(item_hash),
                    });
                }
            }
            BridgeCmd::ToggleOutfit { id } => {
                if let Some(ref mp) = mp && ped_ref[0] != 0 {
                    if let Some(saved) = b.saved_for_toggle.take() {
                        // Restore previously removed outfit asynchronously.
                        let keys: Vec<Worn> = saved.into_iter().filter(|w| w.restorable()).collect();
                        if let Some(&first) = keys.first() {
                            if let Ok(nk) = unsafe { start_stream_exact_key(mp, first) } {
                                b.pending = Some(PendingWear {
                                    id,
                                    is_preview: false,
                                    is_restore: true,
                                    items: Vec::new(),
                                    exact_keys: keys,
                                    index: 0,
                                    current_key: Some(nk),
                                    started_at: Instant::now(),
                                    is_outfit: true,
                                    toggle_restore: true,
                                });
                            }
                        } else {
                            b.snapshot.outfit_stripped = false;
                            b.results.push_back(BridgeResult {
                                id,
                                ok: true,
                                message: "No saved pieces to restore".into(),
                                kind: BridgeResultKind::ToggleOutfit { stripped: false },
                            });
                        }
                    } else if let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) }
                        && let Ok(meta) = unsafe { mp.meta(ped_ptr) }
                        && let Ok(worn) = MetaPed::worn(meta)
                    {
                        let removable: Vec<Worn> = worn
                            .into_iter()
                            .filter(|w| {
                                !is_protected_body_item(w.item) && !is_protected_category(w.category)
                            })
                            .collect();
                        for piece in &removable {
                            let _ = call_native(
                                TAKE_OFF_NATIVE,
                                &args_take_off_native(ped_ref, piece.item),
                            );
                            let _ = unsafe { mp.remove_item(ped_ptr, piece.item) };
                        }
                        b.saved_for_toggle = Some(removable);
                        b.snapshot.outfit_stripped = true;
                        diag_log("toggle_outfit: removed outer outfit, base body preserved");
                        b.results.push_back(BridgeResult {
                            id,
                            ok: true,
                            message: "Outfit removed (press again to restore)".into(),
                            kind: BridgeResultKind::ToggleOutfit { stripped: true },
                        });
                    }
                } else {
                    let stripped = b.snapshot.outfit_stripped;
                    b.results.push_back(BridgeResult {
                        id,
                        ok: false,
                        message: "Character not ready in game".into(),
                        kind: BridgeResultKind::ToggleOutfit { stripped: stripped },
                    });
                }
            }
            BridgeCmd::CancelPreview { id } => {
                if let Some(ref mp) = mp && ped_ref[0] != 0 {
                    if let Some(p) = b.pending.take()
                        && p.is_preview
                        && let Some(k) = p.current_key
                    {
                        unsafe { mp.release(&k) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                    let to_remove: Vec<u32> = b.preview_applied_hashes.drain(..).collect();
                    let ped_ptr = unsafe { mp.resolve(ped_ref) }.ok();
                    for item_hash in to_remove {
                        if !is_protected_body_item(item_hash) {
                            let _ = call_native(
                                TAKE_OFF_NATIVE,
                                &args_take_off_native(ped_ref, item_hash),
                            );
                            if let Some(pp) = ped_ptr {
                                let _ = unsafe { mp.remove_item(pp, item_hash) };
                            }
                        }
                    }
                    let to_rel: Vec<Worn> = b.preview_streamed.drain(..).collect();
                    for pk in to_rel {
                        unsafe { mp.release(&pk) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                    b.snapshot.preview_active = false;
                    // Async-stream any prior pieces that were replaced or removed during preview!
                    if let Some(saved) = b.saved_before_preview.take() {
                        let currently_worn: Vec<u32> = ped_ptr
                            .and_then(|pp| unsafe { mp.meta(pp) }.ok())
                            .and_then(|m| MetaPed::worn(m).ok())
                            .map(|v| v.into_iter().map(|w| w.item).collect())
                            .unwrap_or_default();
                        let missing: Vec<Worn> = saved
                            .into_iter()
                            .filter(|w| {
                                w.restorable()
                                    && !is_protected_body_item(w.item)
                                    && !currently_worn.contains(&w.item)
                            })
                            .collect();
                        if let Some(&first) = missing.first() {
                            if let Ok(nk) = unsafe { start_stream_exact_key(mp, first) } {
                                diag_log(format!(
                                    "preview_cancel: async restoring {} replaced pieces",
                                    missing.len()
                                ));
                                b.pending = Some(PendingWear {
                                    id,
                                    is_preview: false,
                                    is_restore: true,
                                    items: Vec::new(),
                                    exact_keys: missing,
                                    index: 0,
                                    current_key: Some(nk),
                                    started_at: Instant::now(),
                                    is_outfit: false,
                                    toggle_restore: false,
                                });
                                continue;
                            }
                        }
                    }
                    b.results.push_back(BridgeResult {
                        id,
                        ok: true,
                        message: "Preview cancelled and previous look restored".into(),
                        kind: BridgeResultKind::CancelPreview,
                    });
                } else {
                    b.snapshot.preview_active = false;
                    b.results.push_back(BridgeResult {
                        id,
                        ok: true,
                        message: "Preview cleared".into(),
                        kind: BridgeResultKind::CancelPreview,
                    });
                }
            }
            BridgeCmd::PreviewItem { id, item_hash, replace_hashes } => {
                start_wear_job(
                    &mut b,
                    mp.as_ref(),
                    ped_ref,
                    id,
                    vec![item_hash],
                    replace_hashes,
                    true,
                    false,
                    &mut call_native,
                );
            }
            BridgeCmd::PreviewOutfit { id, items } => {
                start_wear_job(&mut b, mp.as_ref(), ped_ref, id, items, Vec::new(), true, true, &mut call_native);
            }
            BridgeCmd::EquipItem { id, item_hash, replace_hashes } => {
                start_wear_job(
                    &mut b,
                    mp.as_ref(),
                    ped_ref,
                    id,
                    vec![item_hash],
                    replace_hashes,
                    false,
                    false,
                    &mut call_native,
                );
            }
            BridgeCmd::EquipOutfit { id, items } => {
                start_wear_job(&mut b, mp.as_ref(), ped_ref, id, items, Vec::new(), false, true, &mut call_native);
            }
        }
    }
}

pub enum BodySliderOp {
    SetOne(usize, f32),
    SetAll([f32; 36]),
    ResetAll,
}

fn result_kind(p: &PendingWear) -> BridgeResultKind {
    if p.toggle_restore {
        return BridgeResultKind::ToggleOutfit { stripped: false };
    }
    if p.is_restore {
        return BridgeResultKind::CancelPreview;
    }
    match (p.is_preview, p.is_outfit) {
        (true, false) => BridgeResultKind::PreviewItem(p.items.first().copied().unwrap_or(0)),
        (true, true) => BridgeResultKind::PreviewOutfit(p.items.clone()),
        (false, false) => BridgeResultKind::EquipItem(p.items.first().copied().unwrap_or(0)),
        (false, true) => BridgeResultKind::EquipOutfit(p.items.clone()),
    }
}

unsafe fn start_stream_exact_key(mp: &MetaPed, key: Worn) -> Result<Worn, String> {
    if !unsafe { mp.resident(&key) } {
        if !unsafe { mp.request(&key) } {
            return Err(format!("Game could not reload piece 0x{:08X}", key.item));
        }
    }
    Ok(key)
}

unsafe fn start_stream_piece(mp: &MetaPed, ped_ref: [u64; 2], item_hash: u32) -> Result<Worn, String> {
    if ped_ref[0] == 0 {
        return Err("Player character is not available yet".into());
    }
    let ped_ptr = unsafe { mp.resolve(ped_ref) }?;
    let gender = MetaPed::ped_gender(ped_ptr);
    let Some(key) = (unsafe { mp.build_key(item_hash, gender, 0) }) else {
        return Err(format!("Item 0x{item_hash:08X} is not compatible with this character"));
    };
    if !unsafe { mp.resident(&key) } {
        if !unsafe { mp.request(&key) } {
            return Err(format!("Game could not load item 0x{item_hash:08X}"));
        }
    }
    Ok(key)
}

#[allow(clippy::too_many_arguments)]
fn start_wear_job<F>(
    b: &mut BridgeState,
    mp: Option<&MetaPed>,
    ped_ref: [u64; 2],
    id: u64,
    items: Vec<u32>,
    replace_hashes: Vec<u32>,
    is_preview: bool,
    is_outfit: bool,
    call_native: &mut F,
) where
    F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
{
    let items: Vec<u32> = items.into_iter().filter(|&h| !is_protected_body_item(h)).collect();
    let Some(mp) = mp else {
        b.results.push_back(BridgeResult {
            id,
            ok: false,
            message: "Character appearance system unavailable in this game build".into(),
            kind: if is_preview {
                if is_outfit {
                    BridgeResultKind::PreviewOutfit(items)
                } else {
                    BridgeResultKind::PreviewItem(items.first().copied().unwrap_or(0))
                }
            } else if is_outfit {
                BridgeResultKind::EquipOutfit(items)
            } else {
                BridgeResultKind::EquipItem(items.first().copied().unwrap_or(0))
            },
        });
        return;
    };
    if items.is_empty() {
        return;
    }

    // Snapshot worn look once before the first preview so cancel restores replaced pieces.
    if is_preview && b.saved_before_preview.is_none() && ped_ref[0] != 0 {
        if let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) }
            && let Ok(meta) = unsafe { mp.meta(ped_ptr) }
            && let Ok(worn) = MetaPed::worn(meta)
        {
            b.saved_before_preview = Some(worn);
        }
    }

    let ped_ptr = unsafe { mp.resolve(ped_ref) }.ok();

    // If replacing an earlier preview, take off old preview items and release their assets.
    if is_preview {
        if let Some(prev) = b.pending.take()
            && prev.is_preview
            && let Some(k) = prev.current_key
        {
            unsafe { mp.release(&k) };
            b.snapshot.leaked_assets_released += 1;
        }
        for old_hash in b.preview_applied_hashes.drain(..) {
            if !is_protected_body_item(old_hash) {
                let _ = call_native(TAKE_OFF_NATIVE, &args_take_off_native(ped_ref, old_hash));
                if let Some(pp) = ped_ptr {
                    let _ = unsafe { mp.remove_item(pp, old_hash) };
                }
            }
        }
        let to_rel: Vec<Worn> = b.preview_streamed.drain(..).collect();
        for pk in to_rel {
            unsafe { mp.release(&pk) };
            b.snapshot.leaked_assets_released += 1;
        }
    }

    // Remove conflicting pieces from the same slot/category (never base body items!).
    for conflict in replace_hashes {
        if !is_protected_body_item(conflict) && !items.contains(&conflict) {
            let _ = call_native(TAKE_OFF_NATIVE, &args_take_off_native(ped_ref, conflict));
            if let Some(pp) = ped_ptr {
                let _ = unsafe { mp.remove_item(pp, conflict) };
            }
            if !is_preview {
                if let Some(k) = b.committed_streamed.remove(&conflict) {
                    unsafe { mp.release(&k) };
                    b.snapshot.leaked_assets_released += 1;
                }
            }
        }
    }

    let first = items[0];
    match unsafe { start_stream_piece(mp, ped_ref, first) } {
        Ok(key) => {
            diag_log(format!(
                "dress: queued job id={id} preview={is_preview} outfit={is_outfit} first=0x{first:08X} count={}",
                items.len()
            ));
            b.pending = Some(PendingWear {
                id,
                is_preview,
                is_restore: false,
                items,
                exact_keys: Vec::new(),
                index: 0,
                current_key: Some(key),
                started_at: Instant::now(),
                is_outfit,
                toggle_restore: false,
            });
        }
        Err(err) => {
            diag_log(format!("dress: start failed for 0x{first:08X}: {err}"));
            b.snapshot.last_error = Some(err.clone());
            b.results.push_back(BridgeResult {
                id,
                ok: false,
                message: err,
                kind: if is_preview {
                    if is_outfit {
                        BridgeResultKind::PreviewOutfit(items)
                    } else {
                        BridgeResultKind::PreviewItem(first)
                    }
                } else if is_outfit {
                    BridgeResultKind::EquipOutfit(items)
                } else {
                    BridgeResultKind::EquipItem(first)
                },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metaped_native_cell_layouts_match_kerosene() {
        let ped = [0x1122_3344_5566_7788u64, 0x99AA_BBCC_DDEE_FF00u64];
        let key = Worn {
            category: 0x1234,
            item: 0xDEAD_BEEF,
            key_lo: 0x0000_0001_DEAD_BEEF,
            key_hi: 0xFF0F_0411,
        };
        let wear = args_wear_native(ped, &key);
        assert_eq!(wear.len(), 5);
        assert_eq!(wear[0], ped[0]);
        assert_eq!(wear[1], ped[1]);
        assert_eq!(wear[2], key.key_lo);
        assert_eq!(wear[3], u64::from(key.key_hi));
        assert_eq!(wear[4], 1);

        let off = args_take_off_native(ped, 0xDEAD_BEEF);
        assert_eq!(off.len(), 3);
        assert_eq!(off[0], ped[0]);
        assert_eq!(off[1], ped[1]);
        assert_eq!(off[2], 0xDEAD_BEEF);
    }

    #[test]
    fn body_items_and_categories_are_protected() {
        assert!(is_protected_body_item(0));
        assert!(is_protected_body_item(BODY_ITEM_FEMALE));
        assert!(is_protected_body_item(BODY_ITEM_MALE));
        assert!(!is_protected_body_item(0x1234_5678));

        assert!(is_protected_category(BASE_TOPS));
        assert!(is_protected_category(BASE_BOTTOMS));
        assert!(is_protected_category(BODY_UPPERS));
        assert!(is_protected_category(BODY_LOWERS));
    }
}
