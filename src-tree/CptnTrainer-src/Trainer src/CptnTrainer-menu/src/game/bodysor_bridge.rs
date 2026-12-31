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
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bodysor_core::state::CharacterId;
use bodysor_core::ui::{CameraFocus, CameraPreset};

use super::camera::PreviewCamState;
use super::metaped::{
    BASE_BOTTOMS, BASE_TOPS, BODY_LOWERS, BODY_UPPERS, MetaPed, TAKE_OFF_NATIVE, WEAR_NATIVE, Worn,
};
use super::pose_morphs::{self, MorphTargets};
use super::wallet::Wallet;

/// Minimum interval between GTA VI wardrobe inventory commits (Kerosene: <600 ms crashes).
const WARDROBE_SYNC_PACE: Duration = Duration::from_millis(650);
/// Maximum clothing items committed per wardrobe transaction.
const WARDROBE_SYNC_BATCH: usize = 10;
/// Reserve slots at the top of GTA VI's ~5,700 shared pool so story rewards never overflow.
const WARDROBE_POOL_HEADROOM: u32 = 32;
/// Verified GTA VI 1.0.2.1 task/safety native hashes.
const IS_PED_RAGDOLL: u64 = 0xA7E3_A4AA_B81B_1688;
const TASK_STAND_STILL: u64 = 0x126C_E6A6_6E64_1EC1;
const CLEAR_PED_TASKS: u64 = 0xE950_0D32_1E10_C3ED;

/// Maximum time to wait for GTA VI to stream a MetaPed piece before failing cleanly.
const STREAM_TIMEOUT: Duration = Duration::from_secs(6);
const STREAM_RETRY: Duration = Duration::from_secs(1);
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
// Verified GTA VI 1.0.2.1 STATS & ATTRIBUTE natives (corroborated in natives.json & Kerosene training_data.cpp)
const STAT_ID_IS_VALID: u64 = 0xE368_BC00_3B70_1E68;
const STAT_ID_GET_INT: u64 = 0x37FD_10C1_8980_43D5;
const STAT_ID_SET_INT: u64 = 0x6A19_A111_5B22_0A20;
const CHAR_ID_NATIVE: u64 = 0x0CDE_8ACB_5D22_736D;
const CHAR_ATTR_GET: u64 = 0x5BEA_2E0B_9957_1F5A;
const CHAR_ATTR_SET: u64 = 0xC944_1974_E6FA_0BD7;
const GET_ATTRIBUTE_RANK: u64 = 0xD6FB_F21F_5B37_1DC1;
const SET_ATTRIBUTE_BASE_RANK: u64 = 0xA2B8_2B1A_A25E_D1FD;

const CHAR_HASHES: [u32; 2] = [0x072B_3FF4, 0xD058_819F]; // Jason, Lucia
const CHAR_SCOPES: [u32; 2] = [0x2535_0E5C, 0xB363_4B85]; // Jason, Lucia
const ATTR_WEIGHT: i32 = 14;
const ATTR_MUSCLE: i32 = 29;
const ATTR_MAX_HEALTH: i32 = 30;
const ATTR_MAX_STAMINA: i32 = 31;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerStatKind {
    Strength,
    Cardio,
    Focus,
    MaxHealth,
    MaxStamina,
    Muscle,
    Weight,
}

impl PlayerStatKind {
    pub const ALL: [PlayerStatKind; 7] = [
        Self::Strength,
        Self::Cardio,
        Self::Focus,
        Self::MaxHealth,
        Self::MaxStamina,
        Self::Muscle,
        Self::Weight,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Strength => "strength",
            Self::Cardio => "cardio",
            Self::Focus => "focus",
            Self::MaxHealth => "max_health",
            Self::MaxStamina => "max_stamina",
            Self::Muscle => "muscle",
            Self::Weight => "weight",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Strength => "Strength",
            Self::Cardio => "Cardio / Stamina",
            Self::Focus => "Focus",
            Self::MaxHealth => "Max Health",
            Self::MaxStamina => "Max Stamina",
            Self::Muscle => "Muscle Rank",
            Self::Weight => "Weight Rank",
        }
    }

    pub fn range(self, is_lucia: bool) -> (i32, i32) {
        match self {
            Self::Strength => (1, if is_lucia { 5 } else { 4 }),
            Self::Cardio | Self::Focus => (1, 4),
            Self::MaxHealth | Self::MaxStamina | Self::Muscle | Self::Weight => (0, 100),
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Strength | Self::Cardio | Self::Focus => " lvl",
            Self::MaxHealth | Self::MaxStamina | Self::Muscle | Self::Weight => "",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerStatsSnapshot {
    pub stat_natives_ok: bool,
    pub attr_natives_ok: bool,
    /// Display levels (1..=4 for Jason, 1..=5 for Lucia's Strength). 0 = unread.
    pub strength: i32,
    pub cardio: i32,
    pub focus: i32,
    /// Character attribute ranks (0..=100). -1 = unread.
    pub max_health: i32,
    pub max_stamina: i32,
    pub muscle: i32,
    pub weight: i32,
}

impl PlayerStatsSnapshot {
    pub const EMPTY: Self = Self {
        stat_natives_ok: false,
        attr_natives_ok: false,
        strength: 1,
        cardio: 1,
        focus: 1,
        max_health: -1,
        max_stamina: -1,
        muscle: -1,
        weight: -1,
    };

    pub fn get(self, kind: PlayerStatKind) -> i32 {
        match kind {
            PlayerStatKind::Strength => self.strength.max(1),
            PlayerStatKind::Cardio => self.cardio.max(1),
            PlayerStatKind::Focus => self.focus.max(1),
            PlayerStatKind::MaxHealth => self.max_health.max(0),
            PlayerStatKind::MaxStamina => self.max_stamina.max(0),
            PlayerStatKind::Muscle => self.muscle.max(0),
            PlayerStatKind::Weight => self.weight.max(0),
        }
    }

    pub fn set(&mut self, kind: PlayerStatKind, val: i32) {
        match kind {
            PlayerStatKind::Strength => self.strength = val,
            PlayerStatKind::Cardio => self.cardio = val,
            PlayerStatKind::Focus => self.focus = val,
            PlayerStatKind::MaxHealth => self.max_health = val,
            PlayerStatKind::MaxStamina => self.max_stamina = val,
            PlayerStatKind::Muscle => self.muscle = val,
            PlayerStatKind::Weight => self.weight = val,
        }
    }
}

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
    PreviewItem {
        id: u64,
        item_hash: u32,
        replace_hashes: Vec<u32>,
    },
    /// Apply multiple catalog items temporarily (pre-made/custom outfit preview).
    PreviewOutfit { id: u64, items: Vec<u32> },
    /// Cancel active temporary preview, release preview assets, and restore worn look.
    CancelPreview { id: u64 },
    /// Permanently equip a catalog item (only commits/charges in UI if ok=true).
    EquipItem {
        id: u64,
        item_hash: u32,
        replace_hashes: Vec<u32>,
    },
    /// Permanently equip a full outfit of item hashes (optionally with staged undress/dress sequence).
    EquipOutfit { id: u64, items: Vec<u32>, animate: bool },
    /// Queue owned clothing item hashes for paced in-game wardrobe sync.
    QueueWardrobeSync { items: Vec<u32> },
    /// Clear any pending in-game wardrobe sync queue.
    ClearWardrobeSync,
    /// Load a saved appearance, skipping unavailable pieces and continuing.
    AutoLoadOutfit { id: u64, items: Vec<u32> },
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
    ApplyMorphs {
        height_pct: f32,
        face_pct: [f32; 30],
        fit_cm: [f32; 8],
    },
    /// Enable/update the scripted preview camera.
    SetCamera {
        active: bool,
        preset: CameraPreset,
        focus: CameraFocus,
        yaw_deg: f32,
        pitch_deg: f32,
        zoom: f32,
    },
    /// Refresh worn items & active character from the live game ped.
    SyncFromGame,
    /// Set one real GTA VI 1.0.2.1 player stat or character attribute live.
    SetPlayerStat { stat: PlayerStatKind, value: i32 },
    /// Refresh live player stats & attributes from the game.
    RefreshPlayerStats,
    /// Deduct real in-game pocket cash after a confirmed purchase.
    SpendGameCash { amount: i64 },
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
    /// One paced batch of in-game wardrobe commits finished.
    WardrobeSyncBatch { added: Vec<u32>, no_slot: Vec<u32> },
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
    /// In a vehicle, swimming, in combat, a cutscene, or ragdoll: do not re-dress or animate.
    pub unsafe_moment: bool,
    /// Whether GTA VI 1.0.2.1's in-game wardrobe transaction route passed signature checks.
    pub wardrobe_sync_supported: bool,
    /// Current used/max slots in GTA VI's shared ~5,700 clothing/inventory pool.
    pub wardrobe_pool_used: u32,
    pub wardrobe_pool_most: u32,
    /// Pending items waiting in the paced wardrobe sync queue.
    pub wardrobe_pending_count: usize,
    /// Human-readable status of the last wardrobe sync step.
    pub wardrobe_last_status: String,
    /// Preview camera is rendering and its focus transition has settled.
    pub camera_settled: bool,
    /// A clothing preview/equip/restore job is streaming or queued.
    pub clothing_busy: bool,
    /// Live in-game pocket cash balance (None when wallet routines aren't ready).
    pub game_cash: Option<i64>,
    /// Live GTA VI 1.0.2.1 player stats & character attributes.
    pub player_stats: PlayerStatsSnapshot,
    /// Compact per-feature live self-test summary for the debug report.
    pub self_test_summary: String,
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
            unsafe_moment: false,
            wardrobe_sync_supported: false,
            wardrobe_pool_used: 0,
            wardrobe_pool_most: 0,
            wardrobe_pending_count: 0,
            wardrobe_last_status: String::new(),
            camera_settled: false,
            clothing_busy: false,
            game_cash: None,
            player_stats: PlayerStatsSnapshot::EMPTY,
            self_test_summary: String::new(),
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
    best_effort: bool,
    last_request: Instant,
    skipped: usize,
    /// Transient WEAR_NATIVE busy retries on the current resident piece.
    wear_retries: u8,
    /// Rollback reports the original failed commit when it finishes.
    rollback_error: Option<String>,
}

struct CommitBackup {
    ped: [u64; 2],
    worn: Vec<Worn>,
    committed: BTreeMap<u32, Worn>,
    removed_preview: bool,
}

/// Staged undress -> midpoint swap -> put-on sequence for outfit changes.
struct DressSequence {
    id: u64,
    target_items: Vec<u32>,
    to_strip: Vec<u32>,
    strip_index: usize,
    started_at: Instant,
    last_step_at: Instant,
    swapped: bool,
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
    backup: Option<CommitBackup>,
    last_tick: Option<Instant>,
    morphs: MorphTargets,
    morphs_dirty: bool,
    natural_size: [f32; 3],
    last_who: i64,
    next_id: u64,
    wardrobe_queue: VecDeque<u32>,
    last_wardrobe_commit: Option<Instant>,
    dress_seq: Option<DressSequence>,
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
        unsafe_moment: false,
        wardrobe_sync_supported: false,
        wardrobe_pool_used: 0,
        wardrobe_pool_most: 0,
        wardrobe_pending_count: 0,
        wardrobe_last_status: String::new(),
        camera_settled: false,
        clothing_busy: false,
        game_cash: None,
        player_stats: PlayerStatsSnapshot::EMPTY,
        self_test_summary: String::new(),
        leaked_assets_released: 0,
        last_error: None,
    },
    camera: PreviewCamState {
        active: false,
        preset: CameraPreset::FullBody,
        focus: CameraFocus::Auto,
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        zoom: 1.0,
        cam_handle: -1,
        smooth_target: None,
        smooth_dist: None,
        smooth_fov: None,
        smooth_yaw_deg: None,
        smooth_pitch_deg: None,
        smooth_cam_z_off: None,
        settled: false,
        rendering: false,
    },
    saved_before_preview: None,
    saved_for_toggle: None,
    preview_streamed: Vec::new(),
    preview_applied_hashes: Vec::new(),
    committed_streamed: BTreeMap::new(),
    pending: None,
    backup: None,
    last_tick: None,
    morphs: MorphTargets {
        height_pct: 100.0,
        face_pct: [0.0; 30],
        fit_cm: [0.0; 8],
    },
    morphs_dirty: false,
    natural_size: [1.0, 0.942, 1.0],
    last_who: -1,
    next_id: 1,
    wardrobe_queue: VecDeque::new(),
    last_wardrobe_commit: None,
    dress_seq: None,
});

pub fn next_cmd_id() -> u64 {
    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    let id = b.next_id;
    b.next_id = b.next_id.wrapping_add(1).max(1);
    id
}

/// Commands the menu queued while the script thread held the bridge lock.
/// The menu never waits for that lock: it leaves the command here and the
/// script thread takes it at the start of its next tick.
static DEFERRED: Mutex<VecDeque<BridgeCmd>> = Mutex::new(VecDeque::new());

pub fn enqueue(cmd: BridgeCmd) {
    let mut deferred = DEFERRED.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(mut b) = BRIDGE.try_lock() else {
        if deferred.len() >= 256 {
            deferred.pop_front();
        }
        deferred.push_back(cmd);
        return;
    };
    // Keep order: older deferred commands go in first.
    while let Some(old) = deferred.pop_front() {
        enqueue_locked(&mut b, old);
    }
    drop(deferred);
    enqueue_locked(&mut b, cmd);
}

fn enqueue_locked(b: &mut BridgeState, cmd: BridgeCmd) {
    match &cmd {
        BridgeCmd::SyncFromGame => {
            if b.queue.iter().any(|c| matches!(c, BridgeCmd::SyncFromGame)) {
                return;
            }
        }
        BridgeCmd::SetCamera { .. } => {
            b.queue
                .retain(|c| !matches!(c, BridgeCmd::SetCamera { .. }));
        }
        BridgeCmd::SetBodySlider { control_idx, .. } => {
            let idx = *control_idx;
            b.queue.retain(
                |c| !matches!(c, BridgeCmd::SetBodySlider { control_idx: i, .. } if *i == idx),
            );
        }
        BridgeCmd::SetHeight { .. } => {
            b.queue
                .retain(|c| !matches!(c, BridgeCmd::SetHeight { .. }));
        }
        BridgeCmd::SetFaceSlider { idx, .. } => {
            let target = *idx;
            b.queue
                .retain(|c| !matches!(c, BridgeCmd::SetFaceSlider { idx: i, .. } if *i == target));
        }
        BridgeCmd::SetFitSlider { idx, .. } => {
            let target = *idx;
            b.queue
                .retain(|c| !matches!(c, BridgeCmd::SetFitSlider { idx: i, .. } if *i == target));
        }
        _ => {}
    }
    // Keep only the latest preview between two ordering barriers.
    if is_preview_cmd(&cmd) {
        let last = b.queue.iter().rposition(is_dressing);
        if let Some(i) = last {
            if is_preview_cmd(&b.queue[i]) {
                b.queue.remove(i);
            }
        }
    }
    while b.queue.len() >= MAX_QUEUE {
        let i = b
            .queue
            .iter()
            .position(|c| matches!(c, BridgeCmd::SyncFromGame))
            .or_else(|| b.queue.iter().position(|c| is_preview_cmd(c)))
            .unwrap_or(0);
        if let Some(old) = b.queue.remove(i) {
            diag_log(format!("bridge: queue full, dropped {:?}", old));
            if let Some((id, kind)) = commit_kind(&old) {
                b.results.push_back(BridgeResult {
                    id,
                    ok: false,
                    message: "Queue full".into(),
                    kind,
                });
            }
        }
    }
    b.queue.push_back(cmd);
}

fn is_preview_cmd(c: &BridgeCmd) -> bool {
    matches!(
        c,
        BridgeCmd::PreviewItem { .. } | BridgeCmd::PreviewOutfit { .. }
    )
}
fn is_dressing(c: &BridgeCmd) -> bool {
    matches!(
        c,
        BridgeCmd::PreviewItem { .. }
            | BridgeCmd::PreviewOutfit { .. }
            | BridgeCmd::CancelPreview { .. }
            | BridgeCmd::EquipItem { .. }
            | BridgeCmd::EquipOutfit { .. }
            | BridgeCmd::AutoLoadOutfit { .. }
            | BridgeCmd::RemoveItem { .. }
            | BridgeCmd::ToggleOutfit { .. }
    )
}
fn commit_kind(c: &BridgeCmd) -> Option<(u64, BridgeResultKind)> {
    match c {
        BridgeCmd::EquipItem { id, item_hash, .. } => {
            Some((*id, BridgeResultKind::EquipItem(*item_hash)))
        }
        BridgeCmd::EquipOutfit { id, items, .. } => {
            Some((*id, BridgeResultKind::EquipOutfit(items.clone())))
        }
        _ => None,
    }
}
fn cmd_id(c: &BridgeCmd) -> Option<u64> {
    commit_kind(c).map(|(id, _)| id)
}

/// Whether the bridge is still ticking and owns this command (queued,
/// streaming, rolling back, or holding an unread result). A queued command
/// behind an actively progressing job also remains alive.
pub fn still_working_on(id: u64) -> bool {
    let b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    let alive = b
        .last_tick
        .is_some_and(|t| t.elapsed() < Duration::from_secs(5));
    alive
        && (b.pending.as_ref().is_some_and(|p| p.id == id)
            || b.results.iter().any(|r| r.id == id)
            || b.queue.iter().any(|c| cmd_id(c) == Some(id)))
}

/// Expire a command atomically with respect to the script thread.
/// Returns true only if the command was removed before it could run or
/// lost by the bridge. If a result is waiting or the bridge is alive, keep it.
pub fn expire_commit(id: u64) -> bool {
    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    let alive = b
        .last_tick
        .is_some_and(|t| t.elapsed() < Duration::from_secs(5));
    if b.results.iter().any(|r| r.id == id) {
        return false;
    }
    if alive
        && (b.pending.as_ref().is_some_and(|p| p.id == id)
            || b.queue.iter().any(|c| cmd_id(c) == Some(id)))
    {
        return false;
    }
    if let Some(i) = b.queue.iter().position(|c| cmd_id(c) == Some(id)) {
        b.queue.remove(i);
    }
    diag_log(format!("bridge: commit id={id} timed out; alive={alive}"));
    true
}

pub fn drain_results() -> Vec<BridgeResult> {
    // Never waits for the script thread; results stay queued until the next read.
    match BRIDGE.try_lock() {
        Ok(mut b) => b.results.drain(..).collect(),
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner().results.drain(..).collect(),
        Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
    }
}

/// Last snapshot the menu read, handed back when the script thread holds the lock.
static LAST_SNAPSHOT: Mutex<Option<LiveGameSnapshot>> = Mutex::new(None);

pub fn snapshot() -> LiveGameSnapshot {
    // Never waits for the script thread.
    match BRIDGE.try_lock() {
        Ok(b) => {
            let snap = b.snapshot.clone();
            drop(b);
            *LAST_SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(snap.clone());
            snap
        }
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner().snapshot.clone(),
        Err(std::sync::TryLockError::WouldBlock) => LAST_SNAPSHOT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_default(),
    }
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
    let mp = MetaPed::checked(base, size)
        .ok()
        .filter(|m| m.can_dress().is_ok());
    let metaped_ready = mp.is_some();
    let pose_helpers = pose_morphs::pose_helpers_ok(base);

    BRIDGE_ALIVE.store(true, Ordering::Relaxed);
    let mut b = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut deferred = DEFERRED.lock().unwrap_or_else(|e| e.into_inner());
        while let Some(cmd) = deferred.pop_front() {
            enqueue_locked(&mut b, cmd);
        }
    }
    b.last_tick = Some(Instant::now());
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

    // Safety sample for outfit lock: throttled, script thread only.
    {
        static LAST_SAFETY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let prev = LAST_SAFETY.load(Ordering::Relaxed);
        if ped_ref[0] != 0 && now_ms.saturating_sub(prev) >= 500 {
            LAST_SAFETY.store(now_ms, Ordering::Relaxed);
            let mut yes = |h: u64, args: &[u64]| call_native(h, args).map(|r| r[0] & 0xff != 0).unwrap_or(false);
            let veh = yes(0xE2DA_35F4_6685_4298, &[ped_ref[0], ped_ref[1], 0]);
            let swim = yes(0xED6A_4B3D_621C_D89C, &[ped_ref[0], ped_ref[1]]);
            let combat = yes(0x9959_D871_B7A6_0E03, &[ped_ref[0], ped_ref[1], 0, 0]);
            let cut = yes(0x5729_0336_25ED_A6F2, &[]);
            let ragdoll = yes(IS_PED_RAGDOLL, &[ped_ref[0], ped_ref[1]]);
            b.snapshot.unsafe_moment = veh || swim || combat || cut || ragdoll;
        }
    }

    // 0b. Periodically sample real in-game cash, real GTA VI 1.0.2.1 stats, and self-test status.
    {
        static LAST_POLL_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let prev = LAST_POLL_MS.load(Ordering::Relaxed);
        if ped_ref[0] != 0 && (prev == 0 || now_ms.saturating_sub(prev) >= 1000) {
            LAST_POLL_MS.store(now_ms, Ordering::Relaxed);
            if let Ok(wal) = Wallet::checked(base, size) {
                let cash = unsafe { wal.cash_balance() };
                if (0..=2_000_000_000).contains(&cash) {
                    b.snapshot.game_cash = Some(cash);
                }
            }
            if who == 0 || who == 1 {
                let sampled = read_player_stats(who as usize, ped_ref, &mut call_native);
                b.snapshot.player_stats = sampled;
            }
            b.snapshot.self_test_summary = format!(
                "metaped={} bodyshape={} pose={} stats_natives={} attr_natives={} cash={}",
                if metaped_ready { "PASS" } else { "FAIL" },
                if bodyshape_ok { "PASS" } else { "FAIL" },
                if pose_helpers { "PASS" } else { "FAIL" },
                if b.snapshot.player_stats.stat_natives_ok { "PASS" } else { "UNSUPPORTED" },
                if b.snapshot.player_stats.attr_natives_ok { "PASS" } else { "UNSUPPORTED" },
                b.snapshot.game_cash.map(|c| format!("${c}")).unwrap_or_else(|| "UNAVAILABLE".into()),
            );
        }
    }

    // 1. Tick scripted preview camera on the script thread.
    unsafe { b.camera.tick(ped_ref, &mut call_native) };
    b.snapshot.camera_settled = b.camera.settled && b.camera.rendering;
    b.snapshot.clothing_busy = b.pending.is_some() || !b.queue.is_empty();
    // 1b. While the studio menu is open, block punching, shooting, weapon drawing and
    // conflicting gameplay actions while keeping camera orbit/look free.
    if b.camera.active {
        // PAD::DISABLE_CONTROL_ACTION (GTA VI 1.0.2.1 verified hash)
        const DISABLE_CONTROL_ACTION: u64 = 0xF863_0943_0166_4992;
        const BLOCKED_ACTIONS: &[u32] = &[
            0x07CE_1E61, // attack / shoot
            0xF84F_A74F, // aim
            0xB2F3_77E8, // melee / punch
            0x9469_BE68, // draw weapon
            0xD084_2EDF, // next weapon
            0xF78D_7337, // previous weapon
            0xAC4B_D4F1, // weapon wheel
            0xF898_2F00, // lock-on
            0xF63A_17F9, 0x26A1_8F47, 0x09A9_2B8B, // lock-on options
            0x889A_626F, // vehicle weapon
            0xF433_0038, 0xD7CA_FCEF, // vehicle attack / aim
            0xF6BB_7378, 0x424B_D2D2, // interact
            0x7DCA_9C75, // talk
            0xB73B_CA77, 0xF19B_E385, // context
            0x4CF8_71D0, // phone
            0xE31C_6A41, // map
            0xE2B5_57A3, // emote wheel
        ];
        for &action in BLOCKED_ACTIONS {
            let _ = call_native(DISABLE_CONTROL_ACTION, &[0, u64::from(action), 0]);
        }
    }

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

    // 2b. Advance any active staged undress/dress outfit change sequence.
    if let Some(mut seq) = b.dress_seq.take() {
        let elapsed = seq.started_at.elapsed();
        if b.snapshot.unsafe_moment || ped_ref[0] == 0 || elapsed >= Duration::from_millis(1400) {
            // Unsafe moment or hard timeout: abort cleanly and finish equipping immediately.
            if ped_ref[0] != 0 {
                let _ = call_native(CLEAR_PED_TASKS, &[ped_ref[0], ped_ref[1], 1, 1]);
            }
            if !seq.swapped {
                start_wear_job(&mut b, mp.as_ref(), ped_ref, seq.id, seq.target_items, Vec::new(), false, true, &mut call_native);
            }
        } else if !seq.swapped {
            if seq.strip_index < seq.to_strip.len() && seq.last_step_at.elapsed() >= Duration::from_millis(75) {
                let h = seq.to_strip[seq.strip_index];
                seq.strip_index += 1;
                seq.last_step_at = Instant::now();
                if !is_protected_body_item(h) {
                    let _ = call_native(TAKE_OFF_NATIVE, &args_take_off_native(ped_ref, h));
                    if let Some(ref mp) = mp && let Ok(pp) = unsafe { mp.resolve(ped_ref) } {
                        let _ = unsafe { mp.remove_item(pp, h) };
                    }
                }
                b.dress_seq = Some(seq);
            } else if seq.strip_index >= seq.to_strip.len() && elapsed >= Duration::from_millis(340) {
                // Midpoint reached: start putting on the new outfit.
                seq.swapped = true;
                seq.last_step_at = Instant::now();
                let id = seq.id;
                let items = seq.target_items.clone();
                b.dress_seq = Some(seq);
                start_wear_job(&mut b, mp.as_ref(), ped_ref, id, items, Vec::new(), false, true, &mut call_native);
            } else {
                b.dress_seq = Some(seq);
            }
        } else if b.pending.is_none() && seq.last_step_at.elapsed() >= Duration::from_millis(240) {
            let _ = call_native(CLEAR_PED_TASKS, &[ped_ref[0], ped_ref[1], 1, 1]);
        } else {
            b.dress_seq = Some(seq);
        }
    }

    // 2c. Paced in-game wardrobe sync (>= 650 ms between commits, respects ~5,700 pool headroom).
    {
        let pace_ok = b.last_wardrobe_commit.is_none_or(|t| t.elapsed() >= WARDROBE_SYNC_PACE);
        if ped_ref[0] != 0 && pace_ok {
            match Wallet::checked(base, size) {
                Ok(wallet) => {
                    b.snapshot.wardrobe_sync_supported = true;
                    if let Some(pool) = wallet.clothing_room() {
                        b.snapshot.wardrobe_pool_used = pool.used;
                        b.snapshot.wardrobe_pool_most = pool.most;
                    }
                    if !b.wardrobe_queue.is_empty() {
                        let near_full = b.snapshot.wardrobe_pool_most > 0
                            && b.snapshot.wardrobe_pool_used.saturating_add(WARDROBE_POOL_HEADROOM)
                                >= b.snapshot.wardrobe_pool_most;
                        if near_full {
                            b.snapshot.wardrobe_last_status = format!("Paused: in-game pool near cap ({}/{})", b.snapshot.wardrobe_pool_used, b.snapshot.wardrobe_pool_most);
                            b.last_wardrobe_commit = Some(Instant::now());
                        } else if let Ok(entity) = unsafe { wallet.player_entity() } {
                            let mut batch = Vec::with_capacity(WARDROBE_SYNC_BATCH);
                            for _ in 0..WARDROBE_SYNC_BATCH {
                                if let Some(h) = b.wardrobe_queue.pop_front() {
                                    batch.push(h);
                                } else {
                                    break;
                                }
                            }
                            let commit = unsafe { wallet.add_wardrobe_items(entity, &batch, true) };
                            b.last_wardrobe_commit = Some(Instant::now());
                            if commit.not_ready {
                                for &h in batch.iter().rev() {
                                    b.wardrobe_queue.push_front(h);
                                }
                                b.snapshot.wardrobe_last_status = "Waiting for game inventory to finish loading".into();
                            } else if let Some(err) = commit.error {
                                for &h in batch.iter().rev() {
                                    b.wardrobe_queue.push_front(h);
                                }
                                diag_log(format!("wardrobe_sync: {err}"));
                                b.snapshot.wardrobe_last_status = err;
                            } else {
                                if let Some(pool) = wallet.clothing_room() {
                                    b.snapshot.wardrobe_pool_used = pool.used;
                                    b.snapshot.wardrobe_pool_most = pool.most;
                                }
                                diag_log(format!(
                                    "wardrobe_sync: +{} synced, {} no-slot ({} pending)",
                                    commit.added.len(),
                                    commit.no_slot.len(),
                                    b.wardrobe_queue.len()
                                ));
                                b.snapshot.wardrobe_last_status = if b.wardrobe_queue.is_empty() {
                                    "Up to date".into()
                                } else {
                                    format!("Syncing ({} pending)...", b.wardrobe_queue.len())
                                };
                                b.results.push_back(BridgeResult {
                                    id: 0,
                                    ok: true,
                                    message: format!("Synced {} items", commit.added.len()),
                                    kind: BridgeResultKind::WardrobeSyncBatch {
                                        added: commit.added,
                                        no_slot: commit.no_slot,
                                    },
                                });
                            }
                        }
                    }
                }
                Err(_) => {
                    b.snapshot.wardrobe_sync_supported = false;
                    b.snapshot.wardrobe_last_status = "Unavailable on this game build".into();
                    b.last_wardrobe_commit = Some(Instant::now());
                }
            }
        }
        b.snapshot.wardrobe_pending_count = b.wardrobe_queue.len();
    }
    // 3. Advance any in-flight asynchronous MetaPed streaming/equip/restore job.
    if let Some(mut pending) = b.pending.take() {
        if let Some(ref mp) = mp {
            let mut finished = false;
            let mut failed: Option<String> = None;
            if let Some(key) = pending.current_key {
                if unsafe { mp.resident(&key) } {
                    // Match Kerosene metaped.cpp:1391: hold a request ref right before
                    // WEAR_NATIVE so a recently unequipped asset isn't evicted mid-call.
                    let _ = unsafe { mp.request(&key) };
                    let wear_res = call_native(WEAR_NATIVE, &args_wear_native(ped_ref, &key));
                    let wore = wear_res.as_ref().is_ok_and(|r| r[0] & 0xff != 0);
                    if wore {
                        pending.wear_retries = 0;
                        if pending.is_preview {
                            b.preview_applied_hashes.push(key.item);
                            b.preview_streamed.push(key);
                            b.snapshot.preview_active = true;
                        } else {
                            b.committed_streamed.insert(key.item, key);
                        }
                        pending.current_key = None;
                        pending.index += 1;
                        match unsafe { advance_job(mp, ped_ref, &mut pending) } {
                            Ok(true) => {}
                            Ok(false) => finished = true,
                            Err(e) => failed = Some(e),
                        }
                    } else if wear_res.is_ok() && pending.wear_retries < 6 {
                        pending.wear_retries += 1;
                    } else {
                        let detail = match &wear_res {
                            Err(e) => format!("native error: {e}"),
                            Ok(r) => format!(
                                "returned 0 (r0=0x{:X}, key_lo=0x{:016X}, key_hi=0x{:08X})",
                                r[0], key.key_lo, key.key_hi
                            ),
                        };
                        diag_log(format!(
                            "dress: WEAR_NATIVE failed for 0x{:08X}: {detail}",
                            key.item
                        ));
                        failed = Some(format!("Game rejected item 0x{:08X} ({detail})", key.item));
                    }
                } else if pending.started_at.elapsed() >= STREAM_TIMEOUT {
                    failed = Some(format!(
                        "Timed out loading item 0x{:08X} after 6 s",
                        key.item
                    ));
                } else if pending.last_request.elapsed() >= STREAM_RETRY {
                    let ok = unsafe { mp.request(&key) };
                    pending.last_request = Instant::now();
                    if !ok {
                        diag_log(format!("dress: re-request refused for 0x{:08X}", key.item));
                    }
                }
            } else {
                // A job whose first piece failed is normally handled when started.
                finished = true;
            }

            if let Some(err) = failed {
                diag_log(format!("dress: job id={} piece failed: {err}", pending.id));
                if let Some(key) = pending.current_key.take() {
                    // Keep an asset still referenced by the previous committed look.
                    let retained = b
                        .backup
                        .as_ref()
                        .is_some_and(|bk| bk.committed.values().any(|w| *w == key))
                        || b.committed_streamed.values().any(|w| *w == key);
                    if !retained {
                        unsafe { mp.release(&key) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                }
                if pending.best_effort || pending.is_restore {
                    pending.skipped += 1;
                    pending.index += 1;
                    match unsafe { advance_job(mp, ped_ref, &mut pending) } {
                        Ok(true) => b.pending = Some(pending),
                        Ok(false) => finish_job(&mut b, mp, pending),
                        Err(e) => {
                            diag_log(format!("dress: unexpected continuation error: {e}"));
                            finish_job(&mut b, mp, pending);
                        }
                    }
                } else if !pending.is_preview {
                    rollback_commit(&mut b, mp, ped_ref, pending, err, &mut call_native);
                } else {
                    b.snapshot.last_error = Some(err.clone());
                    b.results.push_back(BridgeResult {
                        id: pending.id,
                        ok: false,
                        message: err,
                        kind: result_kind(&pending),
                    });
                }
            } else if finished {
                finish_job(&mut b, mp, pending);
            } else {
                b.pending = Some(pending);
            }
        } else {
            diag_log(format!(
                "dress: appearance system unavailable during job id={}",
                pending.id
            ));
            // Keep the job while the character is temporarily unavailable, but
            // eventually report failure. Preserve backup only if rollback can run.
            if pending.started_at.elapsed() < STREAM_TIMEOUT {
                b.pending = Some(pending);
            } else {
                b.backup = None;
                b.results.push_back(BridgeResult {
                    id: pending.id,
                    ok: false,
                    message: pending.rollback_error.clone().unwrap_or_else(|| {
                        "Character appearance system unavailable in this game build".into()
                    }),
                    kind: result_kind(&pending),
                });
            }
        }
    }

    // 4. Process queued commands (up to 6 per frame).
    for _ in 0..6 {
        // Preserve every in-flight commit, auto-load and restore. Camera,
        // slider and read-only sync commands may run while dressing continues.
        let mut index = None;
        for (i, c) in b.queue.iter().enumerate() {
            if let Some(ref p) = b.pending {
                if is_dressing(c) {
                    if !p.is_preview {
                        continue;
                    }
                }
            }
            index = Some(i);
            break;
        }
        let Some(index) = index else {
            break;
        };
        let Some(cmd) = b.queue.remove(index) else {
            break;
        };
        if is_dressing(&cmd) && b.pending.as_ref().is_some_and(|p| p.is_preview) {
            if let Some(p) = b.pending.take() {
                if let (Some(k), Some(mp)) = (p.current_key, mp.as_ref()) {
                    unsafe { mp.release(&k) };
                    b.snapshot.leaked_assets_released += 1;
                }
            }
        }
        match cmd {
            BridgeCmd::SetCamera {
                active,
                preset,
                focus,
                yaw_deg,
                pitch_deg,
                zoom,
            } => {
                b.camera.active = active;
                b.camera.preset = preset;
                b.camera.focus = focus;
                b.camera.yaw_deg = yaw_deg;
                b.camera.pitch_deg = pitch_deg;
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
                        let slot = match who {
                            0 => 0usize,
                            1 => 1usize,
                            _ => 2usize,
                        };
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
            BridgeCmd::ApplyMorphs {
                height_pct,
                face_pct,
                fit_cm,
            } => {
                b.morphs.height_pct = height_pct.clamp(100.0, 125.0);
                b.morphs.face_pct = face_pct;
                b.morphs.fit_cm = fit_cm;
                b.morphs_dirty = true;
            }
            BridgeCmd::SetPlayerStat { stat, value } => {
                if who == 0 || who == 1 {
                    match write_player_stat(who as usize, ped_ref, stat, value, &mut call_native) {
                        Ok(applied) => {
                            b.snapshot.player_stats.set(stat, applied);
                            diag_log(format!("stats: set {} = {applied} (char {who})", stat.key()));
                        }
                        Err(e) => {
                            diag_log(format!("stats: failed to set {}: {e}", stat.key()));
                        }
                    }
                }
            }
            BridgeCmd::RefreshPlayerStats => {
                if (who == 0 || who == 1) && ped_ref[0] != 0 {
                    b.snapshot.player_stats = read_player_stats(who as usize, ped_ref, &mut call_native);
                }
            }
            BridgeCmd::SpendGameCash { amount } => {
                if amount > 0 && ped_ref[0] != 0 {
                    match Wallet::checked(base, size) {
                        Ok(wal) => match unsafe { wal.spend_cash(amount) } {
                            Ok(after) => {
                                b.snapshot.game_cash = Some(after);
                                diag_log(format!("wallet: spent ${amount}, remaining game cash ${after}"));
                            }
                            Err(e) => {
                                diag_log(format!("wallet: spend ${amount} skipped: {e}"));
                            }
                        },
                        Err(e) => diag_log(format!("wallet: unavailable for spend: {e}")),
                    }
                }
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
                        .filter(|w| {
                            !is_protected_body_item(w.item) && !is_protected_category(w.category)
                        })
                        .map(|w| w.item)
                        .collect();
                }
            }
            BridgeCmd::RemoveItem { id, item_hash } => {
                if is_protected_body_item(item_hash) {
                    diag_log(format!(
                        "remove: refused protected body item 0x{item_hash:08X}"
                    ));
                    b.results.push_back(BridgeResult {
                        id,
                        ok: false,
                        message: "Base body layers cannot be removed".into(),
                        kind: BridgeResultKind::RemoveItem(item_hash),
                    });
                } else if let Some(ref mp) = mp
                    && ped_ref[0] != 0
                {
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
                if let Some(ref mp) = mp
                    && ped_ref[0] != 0
                {
                    if let Some(saved) = b.saved_for_toggle.take() {
                        // Restore previously removed outfit asynchronously.
                        let keys: Vec<Worn> =
                            saved.into_iter().filter(|w| w.restorable()).collect();
                        if !keys.is_empty() {
                            let mut job = new_job(id, false, true, Vec::new(), keys, true);
                            job.toggle_restore = true;
                            install_job(&mut b, mp, ped_ref, job);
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
                                !is_protected_body_item(w.item)
                                    && !is_protected_category(w.category)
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
                if let Some(ref mp) = mp
                    && ped_ref[0] != 0
                {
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
                        if !missing.is_empty() {
                            diag_log(format!(
                                "preview_cancel: async restoring {} replaced pieces",
                                missing.len()
                            ));
                            let job = new_job(id, false, true, Vec::new(), missing, false);
                            install_job(&mut b, mp, ped_ref, job);
                            continue;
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
            BridgeCmd::PreviewItem {
                id,
                item_hash,
                replace_hashes,
            } => {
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
                start_wear_job(
                    &mut b,
                    mp.as_ref(),
                    ped_ref,
                    id,
                    items,
                    Vec::new(),
                    true,
                    true,
                    &mut call_native,
                );
            }
            BridgeCmd::EquipItem {
                id,
                item_hash,
                replace_hashes,
            } => {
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
            BridgeCmd::AutoLoadOutfit { id, items } => {
                start_wear_job_mode(
                    &mut b,
                    mp.as_ref(),
                    ped_ref,
                    id,
                    items,
                    Vec::new(),
                    false,
                    true,
                    true,
                    &mut call_native,
                );
            }
            BridgeCmd::EquipOutfit { id, items, animate } => {
                if animate && !b.snapshot.unsafe_moment && ped_ref[0] != 0 {
                    let to_strip: Vec<u32> = mp
                        .as_ref()
                        .and_then(|m| unsafe { m.resolve(ped_ref) }.ok().and_then(|pp| unsafe { m.meta(pp) }.ok()))
                        .and_then(|meta| MetaPed::worn(meta).ok())
                        .map(|worn| {
                            worn.into_iter()
                                .filter(|w| !is_protected_body_item(w.item) && !is_protected_category(w.category))
                                .map(|w| w.item)
                                .collect()
                        })
                        .unwrap_or_default();
                    let _ = call_native(TASK_STAND_STILL, &[ped_ref[0], ped_ref[1], 950]);
                    b.dress_seq = Some(DressSequence {
                        id,
                        target_items: items,
                        to_strip,
                        strip_index: 0,
                        started_at: Instant::now(),
                        last_step_at: Instant::now(),
                        swapped: false,
                    });
                } else {
                    start_wear_job(
                        &mut b,
                        mp.as_ref(),
                        ped_ref,
                        id,
                        items,
                        Vec::new(),
                        false,
                        true,
                        &mut call_native,
                    );
                }
            }
            BridgeCmd::QueueWardrobeSync { items } => {
                for h in items {
                    if !is_protected_body_item(h) && !b.wardrobe_queue.contains(&h) {
                        b.wardrobe_queue.push_back(h);
                    }
                }
                b.snapshot.wardrobe_pending_count = b.wardrobe_queue.len();
            }
            BridgeCmd::ClearWardrobeSync => {
                b.wardrobe_queue.clear();
                b.snapshot.wardrobe_pending_count = 0;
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
    if p.rollback_error.is_some() {
        return if p.is_outfit {
            BridgeResultKind::EquipOutfit(p.items.clone())
        } else {
            BridgeResultKind::EquipItem(p.items.first().copied().unwrap_or(0))
        };
    }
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
            diag_log(format!(
                "dress: initial reload request refused for 0x{:08X}; retrying",
                key.item
            ));
        }
    }
    Ok(key)
}

unsafe fn start_stream_piece(
    mp: &MetaPed,
    ped_ref: [u64; 2],
    item_hash: u32,
) -> Result<Worn, String> {
    if ped_ref[0] == 0 {
        return Err("Player character is not available yet".into());
    }
    let ped_ptr = unsafe { mp.resolve(ped_ref) }?;
    let gender = MetaPed::ped_gender(ped_ptr);
    let Some(key) = (unsafe { mp.build_key(item_hash, gender, 0) }) else {
        return Err(format!(
            "Item 0x{item_hash:08X} is not compatible with this character"
        ));
    };
    if !unsafe { mp.resident(&key) } {
        if !unsafe { mp.request(&key) } {
            diag_log(format!(
                "dress: initial request refused for 0x{item_hash:08X}; retrying"
            ));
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
    start_wear_job_mode(
        b,
        mp,
        ped_ref,
        id,
        items,
        replace_hashes,
        is_preview,
        is_outfit,
        false,
        call_native,
    );
}

fn wear_result_kind(is_preview: bool, is_outfit: bool, items: &[u32]) -> BridgeResultKind {
    match (is_preview, is_outfit) {
        (true, false) => BridgeResultKind::PreviewItem(items.first().copied().unwrap_or(0)),
        (true, true) => BridgeResultKind::PreviewOutfit(items.to_vec()),
        (false, false) => BridgeResultKind::EquipItem(items.first().copied().unwrap_or(0)),
        (false, true) => BridgeResultKind::EquipOutfit(items.to_vec()),
    }
}

#[allow(clippy::too_many_arguments)]
fn start_wear_job_mode<F>(
    b: &mut BridgeState,
    mp: Option<&MetaPed>,
    ped_ref: [u64; 2],
    id: u64,
    items: Vec<u32>,
    replace_hashes: Vec<u32>,
    is_preview: bool,
    is_outfit: bool,
    best_effort: bool,
    call_native: &mut F,
) where
    F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
{
    let items: Vec<u32> = items
        .into_iter()
        .filter(|&h| !is_protected_body_item(h))
        .collect();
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
        b.results.push_back(BridgeResult {
            id,
            ok: false,
            message: "No wearable pieces".into(),
            kind: wear_result_kind(is_preview, is_outfit, &items),
        });
        return;
    }

    if !is_preview && !best_effort {
        let current = unsafe { worn_now(mp, ped_ref) };
        let before = b.saved_before_preview.clone().or(current);
        let Some(worn) = before else {
            b.results.push_back(BridgeResult {
                id,
                ok: false,
                message: "Could not read the character's current clothes".into(),
                kind: wear_result_kind(is_preview, is_outfit, &items),
            });
            return;
        };
        b.backup = Some(CommitBackup {
            ped: ped_ref,
            worn,
            committed: b.committed_streamed.clone(),
            removed_preview: false,
        });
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
                    // Commit backup retains removed assets until the commit succeeds.
                    if b.backup.is_none() {
                        unsafe { mp.release(&k) };
                        b.snapshot.leaked_assets_released += 1;
                    }
                }
            }
        }
    }

    diag_log(format!(
        "dress: started job id={id} preview={is_preview} outfit={is_outfit} auto={best_effort} count={}",
        items.len()
    ));
    let mut job = new_job(id, is_preview, false, items, Vec::new(), is_outfit);
    job.best_effort = best_effort;
    match unsafe { advance_job(mp, ped_ref, &mut job) } {
        Ok(true) => b.pending = Some(job),
        Ok(false) => finish_job(b, mp, job),
        Err(err) => {
            diag_log(format!("dress: start failed: {err}"));
            if !is_preview && !best_effort {
                rollback_commit(b, mp, ped_ref, job, err, call_native);
            } else {
                b.snapshot.last_error = Some(err.clone());
                b.results.push_back(BridgeResult {
                    id,
                    ok: false,
                    message: err,
                    kind: result_kind(&job),
                });
            }
        }
    }
}

unsafe fn worn_now(mp: &MetaPed, ped_ref: [u64; 2]) -> Option<Vec<Worn>> {
    if ped_ref[0] == 0 {
        return None;
    }
    let pp = unsafe { mp.resolve(ped_ref) }.ok()?;
    let meta = unsafe { mp.meta(pp) }.ok()?;
    MetaPed::worn(meta).ok()
}

fn new_job(
    id: u64,
    is_preview: bool,
    is_restore: bool,
    items: Vec<u32>,
    exact_keys: Vec<Worn>,
    is_outfit: bool,
) -> PendingWear {
    let now = Instant::now();
    PendingWear {
        id,
        is_preview,
        is_restore,
        items,
        exact_keys,
        index: 0,
        current_key: None,
        started_at: now,
        is_outfit,
        toggle_restore: false,
        best_effort: is_restore,
        last_request: now,
        skipped: 0,
        wear_retries: 0,
        rollback_error: None,
    }
}

/// Start streaming the piece at pending.index. Best-effort jobs skip every
/// piece that cannot be started. Ok(false) means no pieces remain.
unsafe fn advance_job(
    mp: &MetaPed,
    ped_ref: [u64; 2],
    p: &mut PendingWear,
) -> Result<bool, String> {
    loop {
        let total = if p.is_restore {
            p.exact_keys.len()
        } else {
            p.items.len()
        };
        if p.index >= total {
            p.current_key = None;
            return Ok(false);
        }
        let res = if p.is_restore {
            unsafe { start_stream_exact_key(mp, p.exact_keys[p.index]) }
        } else {
            unsafe { start_stream_piece(mp, ped_ref, p.items[p.index]) }
        };
        match res {
            Ok(k) => {
                p.current_key = Some(k);
                p.started_at = Instant::now();
                p.last_request = p.started_at;
                return Ok(true);
            }
            Err(e) => {
                if p.best_effort || p.is_restore {
                    diag_log(format!(
                        "dress: job id={} skipping piece {}: {e}",
                        p.id, p.index
                    ));
                    p.skipped += 1;
                    p.index += 1;
                } else {
                    return Err(e);
                }
            }
        }
    }
}

fn install_job(b: &mut BridgeState, mp: &MetaPed, ped_ref: [u64; 2], mut p: PendingWear) {
    match unsafe { advance_job(mp, ped_ref, &mut p) } {
        Ok(true) => b.pending = Some(p),
        Ok(false) => finish_job(b, mp, p),
        Err(e) => unreachable_or_report(b, p, e),
    }
}

fn unreachable_or_report(b: &mut BridgeState, p: PendingWear, e: String) {
    diag_log(format!("dress: job id={} could not start: {e}", p.id));
    b.snapshot.last_error = Some(e.clone());
    b.results.push_back(BridgeResult {
        id: p.id,
        ok: false,
        message: e,
        kind: result_kind(&p),
    });
}

fn finish_job(b: &mut BridgeState, mp: &MetaPed, p: PendingWear) {
    b.pending = None;
    if let Some(err) = p.rollback_error.clone() {
        b.backup = None;
        b.snapshot.last_error = Some(err.clone());
        diag_log(format!(
            "dress: rolled back failed commit id={} skipped={}",
            p.id, p.skipped
        ));
        b.results.push_back(BridgeResult {
            id: p.id,
            ok: false,
            message: err,
            kind: result_kind(&p),
        });
        return;
    }
    if !p.is_preview && !p.is_restore {
        b.saved_before_preview = None;
        b.preview_applied_hashes.clear();
        let to_rel: Vec<Worn> = b.preview_streamed.drain(..).collect();
        for pk in to_rel {
            if !b.committed_streamed.values().any(|w| *w == pk) {
                unsafe { mp.release(&pk) };
                b.snapshot.leaked_assets_released += 1;
            }
        }
        if let Some(backup) = b.backup.take() {
            for old in backup.committed.values() {
                if !b.committed_streamed.values().any(|w| w == old) {
                    unsafe { mp.release(old) };
                    b.snapshot.leaked_assets_released += 1;
                }
            }
        }
        b.snapshot.preview_active = false;
    }
    if p.toggle_restore {
        b.snapshot.outfit_stripped = false;
    }
    b.snapshot.last_error = None;
    let total = if p.is_restore {
        p.exact_keys.len()
    } else {
        p.items.len()
    };
    diag_log(format!(
        "dress: completed job id={} preview={} restore={} best_effort={} count={total} skipped={}",
        p.id, p.is_preview, p.is_restore, p.best_effort, p.skipped
    ));
    let message = if p.toggle_restore {
        "Previous outfit restored"
    } else if p.is_restore {
        "Preview cancelled and previous look restored"
    } else if p.is_preview {
        "Preview applied"
    } else if p.best_effort {
        "Saved outfit loaded"
    } else {
        "Equipped on character"
    };
    // If an auto-load could not apply any piece, tell the user.
    let all_skipped = p.best_effort && !p.is_restore && total > 0 && p.skipped >= total;
    b.results.push_back(BridgeResult {
        id: p.id,
        ok: !all_skipped,
        message: message.into(),
        kind: result_kind(&p),
    });
}

fn rollback_commit<F>(
    b: &mut BridgeState,
    mp: &MetaPed,
    ped_ref: [u64; 2],
    p: PendingWear,
    err: String,
    call_native: &mut F,
) where
    F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
{
    b.pending = None;
    b.snapshot.last_error = Some(err.clone());
    let Some(backup) = b.backup.take() else {
        b.results.push_back(BridgeResult {
            id: p.id,
            ok: false,
            message: err,
            kind: result_kind(&p),
        });
        return;
    };
    if backup.ped != ped_ref || ped_ref[0] == 0 {
        diag_log(format!(
            "dress: cannot roll back id={} because the character changed",
            p.id
        ));
        b.results.push_back(BridgeResult {
            id: p.id,
            ok: false,
            message: err,
            kind: result_kind(&p),
        });
        return;
    }
    let pp = unsafe { mp.resolve(ped_ref) }.ok();
    let current = unsafe { worn_now(mp, ped_ref) }.unwrap_or_default();

    // Remove every outer piece added during the failed job or its preceding preview.
    let mut remove: Vec<u32> = Vec::new();
    for w in &current {
        if !is_protected_body_item(w.item)
            && !is_protected_category(w.category)
            && !backup.worn.iter().any(|old| old.item == w.item)
            && !remove.contains(&w.item)
        {
            remove.push(w.item);
        }
    }
    // Game changes can be asynchronous; also remove pieces this job recorded.
    for w in b
        .committed_streamed
        .values()
        .chain(b.preview_streamed.iter())
    {
        if !backup.worn.iter().any(|old| old.item == w.item)
            && !is_protected_body_item(w.item)
            && !is_protected_category(w.category)
            && !remove.contains(&w.item)
            && (p.items.contains(&w.item) || b.preview_applied_hashes.contains(&w.item))
        {
            remove.push(w.item);
        }
    }
    for item in remove {
        let _ = call_native(TAKE_OFF_NATIVE, &args_take_off_native(ped_ref, item));
        if let Some(pp) = pp {
            let _ = unsafe { mp.remove_item(pp, item) };
        }
    }

    let mut release: Vec<Worn> = b.preview_streamed.drain(..).collect();
    release.extend(b.committed_streamed.values().copied());
    let mut released: Vec<Worn> = Vec::new();
    for k in release {
        if !backup.committed.values().any(|old| *old == k) && !released.contains(&k) {
            // Don't release an asset belonging to a previous piece that remains worn.
            if !backup.worn.iter().any(|old| *old == k) {
                unsafe { mp.release(&k) };
                b.snapshot.leaked_assets_released += 1;
            }
            released.push(k);
        }
    }
    b.committed_streamed = backup.committed.clone();
    b.preview_applied_hashes.clear();
    b.saved_before_preview = None;
    b.snapshot.preview_active = false;

    let after = unsafe { worn_now(mp, ped_ref) }.unwrap_or_default();
    let mut missing: Vec<Worn> = Vec::new();
    for w in backup.worn {
        if !w.restorable() || is_protected_body_item(w.item) || is_protected_category(w.category) {
            continue;
        }
        if !after.iter().any(|a| a.item == w.item) {
            missing.push(w);
        } else {
            // A new piece may have replaced this one in a delayed game job.
            // Reapply previous pieces sharing a category with changed pieces.
            let touched = p.items.contains(&w.item)
                || current
                    .iter()
                    .any(|c| c.category == w.category && c.item != w.item);
            if touched && w.category != 0 {
                missing.push(w);
            }
        }
    }
    let mut rollback = new_job(p.id, false, true, p.items, missing, p.is_outfit);
    rollback.rollback_error = Some(err);
    install_job(b, mp, ped_ref, rollback);
}

fn stat_key_for(who: usize, kind: PlayerStatKind) -> Option<[u32; 4]> {
    let skill_hash = match kind {
        PlayerStatKind::Strength => 0xBA36_579Au32,
        PlayerStatKind::Cardio => 0x151F_A137u32,
        PlayerStatKind::Focus => 0xE391_E9E5u32,
        _ => return None,
    };
    let scope = *CHAR_SCOPES.get(who)?;
    Some([0x29BF_0DEEu32, skill_hash, scope, u32::MAX])
}

fn attr_id_for(kind: PlayerStatKind) -> Option<i32> {
    match kind {
        PlayerStatKind::MaxHealth => Some(ATTR_MAX_HEALTH),
        PlayerStatKind::MaxStamina => Some(ATTR_MAX_STAMINA),
        PlayerStatKind::Muscle => Some(ATTR_MUSCLE),
        PlayerStatKind::Weight => Some(ATTR_WEIGHT),
        _ => None,
    }
}

fn read_player_stats<F>(who: usize, ped_ref: [u64; 2], call_native: &mut F) -> PlayerStatsSnapshot
where
    F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
{
    let mut out = PlayerStatsSnapshot::EMPTY;
    if who > 1 {
        return out;
    }

    for kind in [PlayerStatKind::Strength, PlayerStatKind::Cardio, PlayerStatKind::Focus] {
        if let Some(mut key) = stat_key_for(who, kind) {
            let key_ptr = key.as_mut_ptr() as u64;
            let valid = call_native(STAT_ID_IS_VALID, &[key_ptr])
                .is_ok_and(|r| r[0] & 0xFF != 0);
            if valid {
                out.stat_natives_ok = true;
                #[repr(align(16))]
                struct AlignedI64(i64);
                let mut val = AlignedI64(-1);
                if call_native(STAT_ID_GET_INT, &[key_ptr, &mut val.0 as *mut i64 as u64])
                    .is_ok_and(|r| r[0] & 0xFF != 0)
                    && val.0 >= 0
                {
                    let (lo, hi) = kind.range(who == 1);
                    out.set(kind, ((val.0 as i32) + 1).clamp(lo, hi));
                }
            }
        }
    }

    let char_id = call_native(CHAR_ID_NATIVE, &[u64::from(CHAR_HASHES[who])])
        .ok()
        .map(|r| r[0] as u32 as i32)
        .filter(|&id| id >= 0);

    for kind in [
        PlayerStatKind::MaxHealth,
        PlayerStatKind::MaxStamina,
        PlayerStatKind::Muscle,
        PlayerStatKind::Weight,
    ] {
        let Some(attr) = attr_id_for(kind) else { continue };
        let rank = if let Some(cid) = char_id {
            call_native(CHAR_ATTR_GET, &[cid as u64, attr as u64])
                .ok()
                .map(|r| r[0] as u32 as i32)
        } else if ped_ref[0] != 0 {
            call_native(GET_ATTRIBUTE_RANK, &[ped_ref[0], ped_ref[1], attr as u64])
                .ok()
                .map(|r| r[0] as u32 as i32)
        } else {
            None
        };
        if let Some(v) = rank.filter(|&r| (0..=1000).contains(&r)) {
            out.attr_natives_ok = true;
            out.set(kind, v.clamp(0, 100));
        }
    }
    out
}

fn write_player_stat<F>(
    who: usize,
    ped_ref: [u64; 2],
    kind: PlayerStatKind,
    value: i32,
    call_native: &mut F,
) -> Result<i32, String>
where
    F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
{
    if who > 1 {
        return Err("Stats only apply to Jason and Lucia".into());
    }
    let (lo, hi) = kind.range(who == 1);
    let clamped = value.clamp(lo, hi);

    if let Some(mut key) = stat_key_for(who, kind) {
        let key_ptr = key.as_mut_ptr() as u64;
        let valid = call_native(STAT_ID_IS_VALID, &[key_ptr])
            .is_ok_and(|r| r[0] & 0xFF != 0);
        if !valid {
            return Err(format!("Stat {} is not valid on this build", kind.key()));
        }
        let game_level = (clamped - 1).max(0);
        call_native(STAT_ID_SET_INT, &[key_ptr, game_level as u64])?;
        return Ok(clamped);
    }

    if let Some(attr) = attr_id_for(kind) {
        let mut wrote = false;
        if let Ok(r) = call_native(CHAR_ID_NATIVE, &[u64::from(CHAR_HASHES[who])]) {
            let cid = r[0] as u32 as i32;
            if cid >= 0 {
                let _ = call_native(CHAR_ATTR_SET, &[cid as u64, attr as u64, clamped as u64]);
                wrote = true;
            }
        }
        if ped_ref[0] != 0 {
            let _ = call_native(
                SET_ATTRIBUTE_BASE_RANK,
                &[ped_ref[0], ped_ref[1], attr as u64, clamped as u64],
            );
            wrote = true;
        }
        if wrote {
            return Ok(clamped);
        }
        return Err(format!("Attribute {} natives unavailable", kind.key()));
    }

    Err("Unknown stat".into())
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
