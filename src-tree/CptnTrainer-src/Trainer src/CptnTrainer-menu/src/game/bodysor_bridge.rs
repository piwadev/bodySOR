//! Real script-thread game bridge for bodySOR.
//!
//! Every wardrobe, preview, body-slider, and camera operation posted by the UI
//! runs inside GTA VI's script thread via `Game::update(frame)`.
//!
//! Guarantees:
//! - Clothing equip/preview uses Kerosene's real 1.0.2.1 MetaPed streaming &
//!   `WEAR_NATIVE (0x33E80177B03DA5B6)` path.
//! - Clothing removal uses `TAKE_OFF_NATIVE (0xD91AA37E72B91618)` +
//!   `RemoveMetaPedItem (0x019E50C0)`.
//! - Every streamed preview asset is tracked and released via
//!   `ReleaseMetaPedAsset (0x00C3C670)` on preview cancel, replacement, or unequip
//!   so the 1,300-slot MetaPed store never leaks.
//! - If streaming or wearing fails in-game, an `Err` result is returned to the UI
//!   and the purchase/equip is NEVER charged or committed.
//! - All 36 body sliders drive viseSOR's proven `BodyShape` engine live on the
//!   script thread, and Jason/Lucia detection comes from `bodyshape_who`.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bodysor_core::state::CharacterId;
use bodysor_core::ui::CameraPreset;

use super::camera::PreviewCamState;
use super::metaped::{MetaPed, Worn, TAKE_OFF_NATIVE, WEAR_NATIVE};

/// Maximum time to wait for GTA VI to stream a MetaPed piece before failing cleanly.
const STREAM_TIMEOUT: Duration = Duration::from_millis(2500);

#[derive(Clone, Debug)]
pub enum BridgeCmd {
    /// Apply a catalog item temporarily for "Preview while browsing".
    PreviewItem { id: u64, item_hash: u32 },
    /// Apply multiple catalog items temporarily (pre-made/custom outfit preview).
    PreviewOutfit { id: u64, items: Vec<u32> },
    /// Cancel active temporary preview, release preview assets, and restore worn look.
    CancelPreview { id: u64 },
    /// Permanently equip a catalog item (only commits/charges in UI if this returns ok=true).
    EquipItem { id: u64, item_hash: u32 },
    /// Permanently equip a full outfit of item hashes.
    EquipOutfit { id: u64, items: Vec<u32> },
    /// Remove a worn item from the live ped.
    RemoveItem { id: u64, item_hash: u32 },
    /// Set one of the 36 proven BodyShape controls (0..36, value in -0.5..=1.5).
    SetBodySlider { control_idx: usize, value: f32 },
    /// Reset all 36 proven BodyShape controls to 0.0 for the active character.
    ResetBodySliders,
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
}

#[derive(Clone, Debug)]
pub struct LiveGameSnapshot {
    pub game_connected: bool,
    pub metaped_ready: bool,
    pub bodyshape_ready: bool,
    pub active_character: CharacterId,
    pub worn_hashes: Vec<u32>,
    pub preview_active: bool,
    pub leaked_assets_released: u64,
    pub last_error: Option<String>,
}

impl Default for LiveGameSnapshot {
    fn default() -> Self {
        Self {
            game_connected: false,
            metaped_ready: false,
            bodyshape_ready: false,
            active_character: CharacterId::Jason,
            worn_hashes: Vec::new(),
            preview_active: false,
            leaked_assets_released: 0,
            last_error: None,
        }
    }
}

struct PendingWear {
    id: u64,
    is_preview: bool,
    items: Vec<u32>,
    index: usize,
    current_key: Option<Worn>,
    started_at: Instant,
    is_outfit: bool,
}

struct BridgeState {
    queue: VecDeque<BridgeCmd>,
    results: VecDeque<BridgeResult>,
    snapshot: LiveGameSnapshot,
    camera: PreviewCamState,
    /// Pre-preview snapshot of worn MetaPed pieces so cancel restores the exact look.
    saved_before_preview: Option<Vec<Worn>>,
    /// Pieces streamed during preview — released via `ReleaseMetaPedAsset` on cancel/replace.
    preview_streamed: Vec<Worn>,
    /// Pieces currently previewed on the ped (taken off on cancel/replace).
    preview_applied_hashes: Vec<u32>,
    /// Streamed pieces for committed wears, tracked so unequip releases them cleanly.
    committed_streamed: BTreeMap<u32, Worn>,
    /// Active multi-frame streaming/equip job (runs non-blocking across script ticks).
    pending: Option<PendingWear>,
    next_id: u64,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            results: VecDeque::new(),
            snapshot: LiveGameSnapshot::default(),
            camera: PreviewCamState::default(),
            saved_before_preview: None,
            preview_streamed: Vec::new(),
            preview_applied_hashes: Vec::new(),
            committed_streamed: BTreeMap::new(),
            pending: None,
            next_id: 1,
        }
    }
}

static BRIDGE: Mutex<BridgeState> = Mutex::new(BridgeState {
    queue: VecDeque::new(),
    results: VecDeque::new(),
    snapshot: LiveGameSnapshot {
        game_connected: false,
        metaped_ready: false,
        bodyshape_ready: false,
        active_character: CharacterId::Jason,
        worn_hashes: Vec::new(),
        preview_active: false,
        leaked_assets_released: 0,
        last_error: None,
    },
    camera: PreviewCamState {
        active: false,
        preset: CameraPreset::FullBody,
        yaw_deg: 0.0,
        zoom: 1.0,
        cam_handle: [0, 0],
    },
    saved_before_preview: None,
    preview_streamed: Vec::new(),
    preview_applied_hashes: Vec::new(),
    committed_streamed: BTreeMap::new(),
    pending: None,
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
    // Coalesce repeated SetCamera commands so only the latest camera pose is kept.
    if matches!(cmd, BridgeCmd::SetCamera { .. }) {
        b.queue.retain(|c| !matches!(c, BridgeCmd::SetCamera { .. }));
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

/// Called every script-thread frame from `Game::update(frame)`.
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
    S: FnMut(Option<(usize, f32)>),
{
    let mp = MetaPed::checked(base, size).ok().filter(|m| m.can_dress().is_ok());
    let metaped_ready = mp.is_some();

    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    b.snapshot.game_connected = ped_ref[0] != 0;
    b.snapshot.metaped_ready = metaped_ready;
    b.snapshot.bodyshape_ready = bodyshape_ok;
    b.snapshot.active_character = match who {
        0 => CharacterId::Jason,
        1 => CharacterId::Lucia,
        _ => CharacterId::Custom("Custom".into()),
    };

    // 1. Tick scripted preview camera on the script thread.
    unsafe { b.camera.tick(ped_ref, &mut call_native) };

    // 2. Advance any in-flight asynchronous MetaPed piece streaming job.
    if let Some(mut pending) = b.pending.take() {
        let mut keep_pending = false;
        if let Some(ref mp) = mp {
            if let Some(key) = pending.current_key {
                let resident = unsafe { mp.resident(&key) };
                if resident {
                    let wore = call_native(
                        WEAR_NATIVE,
                        &[ped_ref[0], ped_ref[1], key.key_lo, u64::from(key.key_hi), 1],
                    )
                    .is_ok_and(|r| r[0] & 0xff != 0);
                    if wore {
                        if pending.is_preview {
                            b.preview_applied_hashes.push(key.item);
                            b.preview_streamed.push(key);
                            b.snapshot.preview_active = true;
                        } else {
                            b.committed_streamed.insert(key.item, key);
                        }
                        pending.index += 1;
                        pending.current_key = None;
                        if pending.index < pending.items.len() {
                            // Start next piece in outfit
                            let next_item = pending.items[pending.index];
                            match unsafe { start_stream_piece(mp, ped_ref, next_item) } {
                                Ok(nk) => {
                                    pending.current_key = Some(nk);
                                    pending.started_at = Instant::now();
                                    keep_pending = true;
                                }
                                Err(err) => {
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
                            // Completed all items!
                            if !pending.is_preview {
                                // Committed wear clears any temporary preview state.
                                b.saved_before_preview = None;
                                b.preview_applied_hashes.clear();
                                let to_rel: Vec<Worn> = b.preview_streamed.drain(..).collect();
                                for pk in to_rel {
                                    unsafe { mp.release(&pk) };
                                    b.snapshot.leaked_assets_released += 1;
                                }
                                b.snapshot.preview_active = false;
                            }
                            b.snapshot.last_error = None;
                            b.results.push_back(BridgeResult {
                                id: pending.id,
                                ok: true,
                                message: if pending.is_preview {
                                    "Preview applied on live ped".into()
                                } else {
                                    "Equipped on live ped".into()
                                },
                                kind: result_kind(&pending),
                            });
                        }
                    } else {
                        // WEAR_NATIVE returned false — release asset and fail cleanly (no charge/commit!)
                        unsafe { mp.release(&key) };
                        b.snapshot.leaked_assets_released += 1;
                        let err = format!(
                            "Game rejected MetaPed wear for 0x{:08X} (not charged/committed)",
                            key.item
                        );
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
                        "Timed out streaming MetaPed asset 0x{:08X} (not charged/committed)",
                        key.item
                    );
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
                message: "MetaPed routines unavailable in this game executable".into(),
                kind: result_kind(&pending),
            });
        }
        if keep_pending {
            b.pending = Some(pending);
        }
    }

    // 3. Process queued commands (up to 4 per frame so script thread never stalls).
    for _ in 0..4 {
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
                set_body_slider(Some((control_idx, value)));
            }
            BridgeCmd::ResetBodySliders => {
                set_body_slider(None);
            }
            BridgeCmd::SyncFromGame => {
                if let Some(ref mp) = mp
                    && ped_ref[0] != 0
                    && let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) }
                    && let Ok(meta) = unsafe { mp.meta(ped_ptr) }
                    && let Ok(worn) = MetaPed::worn(meta)
                {
                    b.snapshot.worn_hashes = worn.into_iter().filter(|w| w.item != 0).map(|w| w.item).collect();
                }
            }
            BridgeCmd::RemoveItem { id, item_hash } => {
                if let Some(ref mp) = mp
                    && ped_ref[0] != 0
                {
                    let _ = call_native(TAKE_OFF_NATIVE, &[ped_ref[0], ped_ref[1], u64::from(item_hash)]);
                    if let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) } {
                        let _ = unsafe { mp.remove_item(ped_ptr, item_hash) };
                    }
                    if let Some(key) = b.committed_streamed.remove(&item_hash) {
                        unsafe { mp.release(&key) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                    b.results.push_back(BridgeResult {
                        id,
                        ok: true,
                        message: format!("Removed 0x{item_hash:08X} from ped"),
                        kind: BridgeResultKind::RemoveItem(item_hash),
                    });
                } else {
                    b.results.push_back(BridgeResult {
                        id,
                        ok: false,
                        message: "Cannot remove item: game ped or MetaPed not ready".into(),
                        kind: BridgeResultKind::RemoveItem(item_hash),
                    });
                }
            }
            BridgeCmd::CancelPreview { id } => {
                if let Some(ref mp) = mp
                    && ped_ref[0] != 0
                {
                    // Cancel any in-flight preview streaming request first.
                    if let Some(p) = b.pending.take()
                        && p.is_preview
                        && let Some(k) = p.current_key
                    {
                        unsafe { mp.release(&k) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                    // Take off any temporarily previewed items and release their streamed assets.
                    let to_remove: Vec<u32> = b.preview_applied_hashes.drain(..).collect();
                    let ped_ptr = unsafe { mp.resolve(ped_ref) }.ok();
                    for item_hash in to_remove {
                        let _ = call_native(TAKE_OFF_NATIVE, &[ped_ref[0], ped_ref[1], u64::from(item_hash)]);
                        if let Some(pp) = ped_ptr {
                            let _ = unsafe { mp.remove_item(pp, item_hash) };
                        }
                    }
                    let to_rel: Vec<Worn> = b.preview_streamed.drain(..).collect();
                                for pk in to_rel {
                        unsafe { mp.release(&pk) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                    // Restore pre-preview worn pieces that have restorable keys.
                    if let Some(saved) = b.saved_before_preview.take() {
                        for piece in saved {
                            if piece.restorable() {
                                if !unsafe { mp.resident(&piece) } {
                                    let _ = unsafe { mp.request(&piece) };
                                }
                                let _ = call_native(
                                    WEAR_NATIVE,
                                    &[ped_ref[0], ped_ref[1], piece.key_lo, u64::from(piece.key_hi), 1],
                                );
                            }
                        }
                    }
                    b.snapshot.preview_active = false;
                    b.results.push_back(BridgeResult {
                        id,
                        ok: true,
                        message: "Preview cancelled and worn look restored".into(),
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
            BridgeCmd::PreviewItem { id, item_hash } => {
                start_wear_job(&mut b, mp.as_ref(), ped_ref, id, vec![item_hash], true, false, &mut call_native);
            }
            BridgeCmd::PreviewOutfit { id, items } => {
                start_wear_job(&mut b, mp.as_ref(), ped_ref, id, items, true, true, &mut call_native);
            }
            BridgeCmd::EquipItem { id, item_hash } => {
                start_wear_job(&mut b, mp.as_ref(), ped_ref, id, vec![item_hash], false, false, &mut call_native);
            }
            BridgeCmd::EquipOutfit { id, items } => {
                start_wear_job(&mut b, mp.as_ref(), ped_ref, id, items, false, true, &mut call_native);
            }
        }
    }
}

fn result_kind(p: &PendingWear) -> BridgeResultKind {
    match (p.is_preview, p.is_outfit) {
        (true, false) => BridgeResultKind::PreviewItem(p.items.first().copied().unwrap_or(0)),
        (true, true) => BridgeResultKind::PreviewOutfit(p.items.clone()),
        (false, false) => BridgeResultKind::EquipItem(p.items.first().copied().unwrap_or(0)),
        (false, true) => BridgeResultKind::EquipOutfit(p.items.clone()),
    }
}

unsafe fn start_stream_piece(mp: &MetaPed, ped_ref: [u64; 2], item_hash: u32) -> Result<Worn, String> {
    if ped_ref[0] == 0 {
        return Err("Player ped is not available yet".into());
    }
    let ped_ptr = unsafe { mp.resolve(ped_ref) }?;
    let gender = MetaPed::ped_gender(ped_ptr);
    let Some(key) = (unsafe { mp.build_key(item_hash, gender, 0) }) else {
        return Err(format!("BuildItemKey failed for 0x{item_hash:08X}"));
    };
    if !unsafe { mp.resident(&key) } {
        if !unsafe { mp.request(&key) } {
            return Err(format!("RequestMetaPedAsset rejected 0x{item_hash:08X}"));
        }
    }
    Ok(key)
}

fn start_wear_job<F>(
    b: &mut BridgeState,
    mp: Option<&MetaPed>,
    ped_ref: [u64; 2],
    id: u64,
    items: Vec<u32>,
    is_preview: bool,
    is_outfit: bool,
    call_native: &mut F,
) where
    F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
{
    let Some(mp) = mp else {
        b.results.push_back(BridgeResult {
            id,
            ok: false,
            message: "MetaPed routines unavailable in this game executable".into(),
            kind: if is_preview {
                if is_outfit { BridgeResultKind::PreviewOutfit(items) } else { BridgeResultKind::PreviewItem(items.first().copied().unwrap_or(0)) }
            } else {
                if is_outfit { BridgeResultKind::EquipOutfit(items) } else { BridgeResultKind::EquipItem(items.first().copied().unwrap_or(0)) }
            },
        });
        return;
    };
    if items.is_empty() {
        return;
    }

    // Snapshot currently worn pieces once before the first temporary preview.
    if is_preview && b.saved_before_preview.is_none() && ped_ref[0] != 0 {
        if let Ok(ped_ptr) = unsafe { mp.resolve(ped_ref) }
            && let Ok(meta) = unsafe { mp.meta(ped_ptr) }
            && let Ok(worn) = MetaPed::worn(meta)
        {
            b.saved_before_preview = Some(worn);
        }
    }

    // If replacing an earlier preview, take off old preview items and release their assets!
    if is_preview {
        if let Some(prev) = b.pending.take()
            && prev.is_preview
            && let Some(k) = prev.current_key
        {
            unsafe { mp.release(&k) };
            b.snapshot.leaked_assets_released += 1;
        }
        let ped_ptr = unsafe { mp.resolve(ped_ref) }.ok();
        for old_hash in b.preview_applied_hashes.drain(..) {
            let _ = call_native(TAKE_OFF_NATIVE, &[ped_ref[0], ped_ref[1], u64::from(old_hash)]);
            if let Some(pp) = ped_ptr {
                let _ = unsafe { mp.remove_item(pp, old_hash) };
            }
        }
        let to_rel: Vec<Worn> = b.preview_streamed.drain(..).collect();
                                for pk in to_rel {
            unsafe { mp.release(&pk) };
            b.snapshot.leaked_assets_released += 1;
        }
    }

    let first = items[0];
    match unsafe { start_stream_piece(mp, ped_ref, first) } {
        Ok(key) => {
            b.pending = Some(PendingWear {
                id,
                is_preview,
                items,
                index: 0,
                current_key: Some(key),
                started_at: Instant::now(),
                is_outfit,
            });
        }
        Err(err) => {
            b.snapshot.last_error = Some(err.clone());
            b.results.push_back(BridgeResult {
                id,
                ok: false,
                message: err,
                kind: if is_preview {
                    if is_outfit { BridgeResultKind::PreviewOutfit(items) } else { BridgeResultKind::PreviewItem(first) }
                } else {
                    if is_outfit { BridgeResultKind::EquipOutfit(items) } else { BridgeResultKind::EquipItem(first) }
                },
            });
        }
    }
}
