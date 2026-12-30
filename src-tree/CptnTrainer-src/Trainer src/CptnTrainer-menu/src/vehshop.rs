// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.

//! The Mod Shop — the menu side. The port of Kerosene's vehshop.cpp
//! (0.11.1, their pull request #133 validated in game on this build):
//! every slot the car has, every part the game lists for it, fitted
//! live with left/right or a browsable list for long slots, Full
//! Upgrade on performance slots, safe Random Look + Undo, and Back to
//! Stock.
//!
//! The split is the trainer's own: this module builds pages and parses
//! ids on the menu thread; the game thread (actions.rs, `vshop_tick`)
//! does every read and fit inside the native pump and publishes what
//! the pages show through `SHARED`. The two never call across.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::lang::tr;

use crate::model::{Id, Item, Kind, Page, Value};

pub(crate) mod data {
    include!("game/vehshop_data.inc");
}

pub(crate) mod presets {
    include!("game/vehshop_presets.inc");
}

pub(crate) mod standout {
    include!("game/standout_vehicles.inc");
}

/// Slots with at most this many parts render inline as a Left/Right Choice row
/// inside their group page. Longer slots (paint, rims, liveries) open a
/// dedicated browsable list page so the user can scroll up/down quickly.
pub const INLINE_CHOICE_LIMIT: usize = 16;

/// Destructive removal slots that strip essential parts (wheels, boat numbers).
/// Excluded from both manual lists and automated randomizers.
const DESTRUCTIVE_SLOTS: [u32; 3] = [
    0x975A_C445, // Wheel position: changing it can take the wheels off
    0xBCBD_A116, // Tire Removal (strips wheels leaving only brake discs)
    0xCBA0_B672, // Boat Number Removal
];

/// Strict allowlist of safe cosmetic slots for Random Look.
/// Explicitly excludes Tire Removal, all 24 stance/geometry slots (Camber,
/// Ride Height, Wheel/Rim Size, Width, Offset, Spacing, Track Width),
/// structural/factory slots (Chassis, Bodywork, Doors, Windows, Fenders,
/// Factory Suspension), and liveries/stickers/premixes.
const SAFE_RANDOM_SLOTS: [u32; 13] = [
    0xFDB5_08CB, // Primary Paint
    0x9685_3611, // Secondary Paint
    0x32A8_7BF6, // Secondary Paint (alternate)
    0x5A3D_8325, // Pearlescent / Third Paint
    0x5FBD_8E4D, // Rims (0x975AC445 is the wheel position, which must stay)
    0x8CB8_1681, // Spoiler
    0xA0E3_AB7F, // Side Skirts
    0x8011_6E55, // Exhaust
    0xE7A4_B1F5, // Front Bumper
    0x8D48_FD33, // Rear Bumper
    0x659D_A09B, // Hood
    0xBC96_A7E5, // Roof
    0x1E61_4435, // Headlights
];

/// Whether a slot hash is a known destructive removal slot.
pub fn is_destructive_slot(slot: u32) -> bool {
    DESTRUCTIVE_SLOTS.contains(&slot)
}

/// Whether a slot hash is in the safe cosmetic allowlist for Random Look.
pub fn is_safe_random_slot(slot: u32) -> bool {
    SAFE_RANDOM_SLOTS.contains(&slot)
}

/// Strips GTA formatting tags like `~case_lower~` and `~case_end~` from a
/// raw part name for clean display.
pub fn clean_part_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('~') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('~') {
            rest = &after[end + 1..];
        } else {
            out.push('~');
            rest = after;
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Display name for a part hash, cleaned of GTA formatting tags.
pub fn display_part_name(hash: u32) -> &'static str {
    match part_name(hash) {
        Some(raw) => {
            if raw.contains('~') {
                intern(&clean_part_name(raw))
            } else {
                raw
            }
        }
        None => intern(&format!("Part {hash:08X}")),
    }
}

/// Manual selection safety check: only rejects known-destructive named parts
/// (Damaged, Wreckage, Remove/Removal, Rm1/2/3, Broken, Delete, Debug,
/// Placeholder). Unnamed parts are kept so slots with mostly unnamed hashes
/// are never silently emptied.
pub fn is_safe_manual_part(item: u32) -> bool {
    let Some(raw) = part_name(item) else {
        return true;
    };
    let lower = raw.to_ascii_lowercase();
    const BAD: &[&str] = &[
        "damaged",
        "wreckage",
        "remove",
        "removal",
        " rm1",
        " rm2",
        " rm3",
        "broken",
        "cracked",
        "shatter",
        "missing",
        "delete",
        "debug",
        "placeholder",
    ];
    !BAD.iter().any(|pat| lower.contains(pat))
}

/// Automated safety check (for Random Look and Full Upgrade): requires a known
/// display name, passes `is_safe_manual_part`, and excludes weathered, rusty,
/// stock/factory, overlay, dependant, or stripped/no-* variants.
pub fn is_safe_auto_part(item: u32) -> bool {
    let Some(raw) = part_name(item) else {
        return false;
    };
    if !is_safe_manual_part(item) {
        return false;
    }
    let lower = raw.to_ascii_lowercase();
    const AUTO_BAD: &[&str] = &[
        "rust",
        "tarnish",
        "wear",
        "overlay",
        "dependant",
        "stock",
        "factory",
        "dirty",
        "primer",
        "unpainted",
        "no tint",
        "bent ",
        "burnt",
        "burning",
        "stripped",
        "replacement part",
        "hidebone",
        "disable",
        "police",
        "taxi",
        "siren",
    ];
    if AUTO_BAD.iter().any(|pat| lower.contains(pat)) {
        return false;
    }
    if lower.starts_with("no ") || lower.contains(" no ") {
        return false;
    }
    true
}

pub(crate) const RANDOM_PRIMARY: u32 = 0xFDB5_08CB;
pub(crate) const RANDOM_SECONDARY: u32 = 0x9685_3611;
pub(crate) const RANDOM_SECONDARY_ALT: u32 = 0x32A8_7BF6;

/// Random candidates from one source. Unnamed rims and paints from the
/// game's own lists or paint catalog are allowed when few are named.
pub(crate) fn random_candidates(slot: u32, parts: &[u32]) -> Vec<u32> {
    if !is_safe_random_slot(slot) {
        return Vec::new();
    }
    let paint = matches!(slot, RANDOM_PRIMARY | RANDOM_SECONDARY | RANDOM_SECONDARY_ALT | 0x5A3D_8325);
    let mut named = Vec::new();
    let mut unnamed = Vec::new();
    for &p in parts {
        if p == 0 || p == slot { continue; }
        if paint {
            let n = part_name(p).unwrap_or("").to_ascii_lowercase();
            if ["stripe", "pattern", "wrap", "livery", "camo", "decal", "sticker", "checker"]
                .iter().any(|w| n.contains(w)) { continue; }
        }
        if is_safe_auto_part(p) {
            if !named.contains(&p) { named.push(p); }
        } else if (paint || slot == 0x5FBD_8E4D)
            && part_name(p).map_or(true, |n| n.trim().is_empty())
            && !unnamed.contains(&p)
        {
            unnamed.push(p);
        }
    }
    if named.len() < 2 {
        named.extend(unnamed);
    }
    named
}

pub(crate) fn colour_distance(a: [u8; 3], b: [u8; 3]) -> i32 {
    a.iter().zip(b).map(|(x, y)| (i32::from(*x) - i32::from(y)).pow(2)).sum()
}

/// A secondary or accent colour that goes with the primary one.
pub(crate) fn coordinated_paint(
    primary: u32,
    candidates: &[u32],
    colours: &[(u32, u32, [u8; 3])],
    slot: u32,
    seed: u64,
) -> Option<u32> {
    if candidates.is_empty() { return None; }
    if let Some((_, _, base)) = colours.iter().find(|c| c.1 == primary) {
        let known: Vec<(u32, [u8; 3])> = colours.iter()
            .filter(|c| c.0 == slot && candidates.contains(&c.1))
            .map(|c| (c.1, c.2)).collect();
        if !known.is_empty() {
            let target = match seed % 3 {
                0 => *base,
                1 => base.map(|v| (u16::from(v) * 4 / 5) as u8),
                _ => [24, 24, 26],
            };
            return known.iter().min_by_key(|(_, c)| colour_distance(*c, target)).map(|(p, _)| *p);
        }
    }
    let family = |item: u32| -> Option<String> {
        let n = part_name(item)?.to_ascii_lowercase();
        const FAMILIES: &[&str] = &[
            "black", "white", "silver", "gray", "grey", "red", "blue", "green",
            "yellow", "orange", "purple", "pink", "gold", "brown", "beige",
        ];
        if let Some(f) = FAMILIES.iter().find(|f| n.split(|c: char| !c.is_alphabetic()).any(|w| w == **f)) {
            return Some((*f).to_string());
        }
        Some(n)
    };
    if let Some(f) = family(primary) {
        let same: Vec<u32> = candidates.iter().copied().filter(|&p| family(p).as_ref() == Some(&f)).collect();
        if !same.is_empty() {
            return Some(same[(seed % same.len() as u64) as usize]);
        }
    }
    let neutral: Vec<u32> = candidates.iter().copied().filter(|&p| {
        family(p).is_some_and(|f| matches!(f.as_str(), "black" | "white" | "silver" | "gray" | "grey"))
    }).collect();
    if !neutral.is_empty() {
        return Some(neutral[(seed % neutral.len() as u64) as usize]);
    }
    // No way to tell whether these match: leave this colour as it is.
    None
}

/// Filters a slot's raw part list for manual selection: removes duplicates and
/// known-destructive parts while preserving game order.
pub fn filtered_slot_parts(parts: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(parts.len());
    for &p in parts {
        if p != 0 && is_safe_manual_part(p) && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Picks the best performance upgrade part for a slot: filters to safe auto
/// parts (falling back to safe manual parts if a slot has only stock/unnamed
/// labels), then chooses the highest Stage/Level number, or the last safe item
/// when unnumbered.
pub fn pick_best_upgrade(parts: &[u32]) -> Option<u32> {
    let auto_safe: Vec<u32> = parts.iter().copied().filter(|&p| is_safe_auto_part(p)).collect();
    let pool: Vec<u32> = if !auto_safe.is_empty() {
        auto_safe
    } else {
        parts.iter().copied().filter(|&p| is_safe_manual_part(p)).collect()
    };
    if pool.is_empty() {
        return None;
    }
    let mut best: Option<(i64, usize)> = None;
    for (i, &p) in pool.iter().enumerate() {
        let name = part_name(p).unwrap_or("");
        let mut stage = -1i64;
        for key in ["Stage ", "Level ", "stage ", "level "] {
            if let Some(pos) = name.find(key) {
                let digits: String = name[pos + key.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(n) = digits.parse::<i64>() {
                    stage = n;
                }
            }
        }
        let score = if stage >= 0 { stage } else { i as i64 };
        if best.map_or(true, |(b, _)| score > b) {
            best = Some((score, i));
        }
    }
    best.map(|(_, i)| pool[i])
}

/// The model key is the game's own: the low 64 bits of
/// MurmurHash3_x64_128 (seed 0) of the lower-case model name. The
/// tables are keyed by it ahead of time; this is here so the tests
/// can prove the keys right.
#[cfg(test)]
pub(crate) fn model_key(name: &str) -> u64 {
    fn rotl(x: u64, r: u32) -> u64 {
        x.rotate_left(r)
    }
    let data = name.to_lowercase();
    let bytes = data.as_bytes();
    let len = bytes.len();
    let mut h1: u64 = 0;
    let mut h2: u64 = 0;
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;
    for block in bytes.chunks_exact(16) {
        let mut k1 = u64::from_le_bytes(block[..8].try_into().unwrap());
        let mut k2 = u64::from_le_bytes(block[8..].try_into().unwrap());
        k1 = k1.wrapping_mul(C1);
        k1 = rotl(k1, 31);
        k1 = k1.wrapping_mul(C2);
        h1 ^= k1;
        h1 = rotl(h1, 27);
        h1 = h1.wrapping_add(h2);
        h1 = h1.wrapping_mul(5).wrapping_add(0x52dc_e729);
        k2 = k2.wrapping_mul(C2);
        k2 = rotl(k2, 33);
        k2 = k2.wrapping_mul(C1);
        h2 ^= k2;
        h2 = rotl(h2, 31);
        h2 = h2.wrapping_add(h1);
        h2 = h2.wrapping_mul(5).wrapping_add(0x3849_5ab5);
    }
    let tail = &bytes[bytes.len() / 16 * 16..];
    let rem = len & 15;
    let mut k1: u64 = 0;
    let mut k2: u64 = 0;
    for (j, &b) in tail.iter().enumerate() {
        if j < 8 {
            k1 ^= (b as u64) << (8 * j);
        } else {
            k2 ^= (b as u64) << (8 * (j - 8));
        }
    }
    if rem > 8 {
        k2 = k2.wrapping_mul(C2);
        k2 = rotl(k2, 33);
        k2 = k2.wrapping_mul(C1);
        h2 ^= k2;
    }
    if rem > 0 {
        k1 = k1.wrapping_mul(C1);
        k1 = rotl(k1, 31);
        k1 = k1.wrapping_mul(C2);
        h1 ^= k1;
    }
    h1 ^= len as u64;
    h2 ^= len as u64;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    fn fmix(mut k: u64) -> u64 {
        k ^= k >> 33;
        k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
        k ^= k >> 33;
        k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        k ^= k >> 33;
        k
    }
    h1 = fmix(h1);
    h2 = fmix(h2);
    h1 = h1.wrapping_add(h2);
    h1
}

/// The kits of a model key, when the game files list any for it.
pub(crate) fn kits_of(model: u64) -> &'static [presets::KitRow] {
    presets::MODEL_KITS
        .binary_search_by_key(&model, |(k, _)| *k)
        .ok()
        .map(|i| presets::MODEL_KITS[i].1)
        .unwrap_or(&[])
}

/// A preset's service name when vehicles.txt gives one (police,
/// taxi, military versions).
pub(crate) fn preset_name(hash: u32) -> Option<&'static str> {
    presets::PRESET_NAMES
        .binary_search_by_key(&hash, |(h, _)| *h)
        .ok()
        .map(|i| presets::PRESET_NAMES[i].1)
}

/// The parts a model's other versions carry, by its key.
pub(crate) fn model_parts(model: u64) -> &'static [u32] {
    presets::MODEL_PARTS
        .binary_search_by_key(&model, |(k, _)| *k)
        .ok()
        .map(|i| presets::MODEL_PARTS[i].1)
        .unwrap_or(&[])
}

/// Every standout, story, gang, or mission configuration matching `model`.
pub(crate) fn standouts_of(model: u64) -> Vec<(usize, &'static standout::StandoutVehicle)> {
    standout::STANDOUT_VEHICLES
        .iter()
        .enumerate()
        .filter(|(_, s)| s.model_key == model)
        .collect()
}

/// The part names by hash, looked up in the generated table.
pub fn part_name(hash: u32) -> Option<&'static str> {
    data::PART_NAMES
        .binary_search_by_key(&hash, |(h, _)| *h)
        .ok()
        .map(|i| data::PART_NAMES[i].1)
}

/// A slot's group and name from the generated table.
pub fn slot_info(hash: u32) -> Option<(usize, &'static str)> {
    match hash {
        0x975A_C445 => return Some((1, "Wheel Position")),
        0x5FBD_8E4D => return Some((1, "Rims")),
        RANDOM_SECONDARY_ALT => return Some((2, "Secondary Paint")),
        _ => {}
    }
    data::SLOTS
        .iter()
        .find(|(h, _, _)| *h == hash)
        .map(|(_, g, n)| (*g, *n))
}

/// What the game thread publishes about the car the player is in:
/// the slots it has, the parts each accepts, what each slot wears.
#[derive(Default)]
pub struct CarState {
    /// The vehicle's two-cell handle, so a stale read never dresses
    /// the wrong car.
    pub vehicle: [u64; 2],
    /// The car has been inspected and answered.
    pub readable: bool,
    /// The slots the game lists for it.
    pub slots: Vec<u32>,
    /// The validated parts each slot accepts, slot-aligned with `slots`.
    pub parts: Vec<Vec<u32>>,
    /// The item each slot wears now (0: empty or unknown).
    pub fitted: Vec<u32>,
    /// The mod kit the car was made with.
    pub kit: u32,
    /// The car's model key — the factory versions and the parts of
    /// its other versions are looked up by it.
    pub model: u64,
    /// Why the car does not read, when it does not ("" on foot).
    pub why: &'static str,
    /// Only the parts the game's own shop lists for this car, slot-aligned.
    pub own_parts: Vec<Vec<u32>>,
    /// The game's catalog has paints for Random Look.
    pub catalog_paints: bool,
}

/// What the menu thread asks the game thread to do.
#[derive(Clone, Copy)]
pub enum Request {
    /// Re-read the car (a page opened, or the car may have changed).
    Inspect,
    /// Fit `item` in `slot`, the mod shop's way: rollback if fit fails.
    Fit { slot: u32, item: u32 },
    /// Take off what the slot wears.
    Remove { slot: u32 },
    /// The highest stage everywhere performance.
    FullUpgrade,
    /// Put back everything the shop changed on this car.
    BackToStock,
    /// Turn the car into one of its factory versions: the preset's
    /// kit, parts and livery at once.
    ApplyPreset { preset: u32 },
    /// Turn the car into a special/standout/gang/mission configuration.
    ApplyStandout { index: usize },
    /// A random safe cosmetic part in allowlisted paint, rim, body, and light slots.
    RandomLook,
    /// Undo the last Random Look on this vehicle.
    UndoRandomLook,
    /// Fit the parts saved in build `n`.
    ApplyBuild { n: usize },
    /// The game's own paint nearest to a colour of [`COLOURS`], on the
    /// primary (channel 0) or the secondary (channel 1) paint.
    Paint { channel: usize, colour: usize },
    /// The paint the car wore before the shop touched it.
    PaintRestore,
}

/// The colours the shop offers. The game has no free colour setter: its
/// paints are items, and the nearest one goes on.
pub const COLOURS: [(&str, [u8; 3]); 16] = [
    ("Jet Black", [8, 8, 10]),
    ("Graphite", [48, 52, 58]),
    ("Metallic Silver", [165, 170, 178]),
    ("Pure White", [240, 240, 240]),
    ("Crimson Red", [200, 20, 20]),
    ("Burgundy", [105, 12, 30]),
    ("Blaze Orange", [245, 100, 15]),
    ("Race Yellow", [245, 205, 25]),
    ("Lime Green", [110, 225, 40]),
    ("Racing Green", [15, 95, 40]),
    ("Electric Cyan", [25, 205, 235]),
    ("Ultra Blue", [20, 75, 225]),
    ("Midnight Blue", [10, 25, 80]),
    ("Royal Purple", [125, 35, 200]),
    ("Hot Pink", [245, 55, 155]),
    ("Gold", [200, 160, 60]),
];

/// The colour last asked for on each paint, for the row to show (0 none,
/// else the colour's index plus one).
static PAINT_SHOWN: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

/// Number of slots remembered as changed on the current vehicle (for Back to Stock).
pub static STOCK_CHANGED: AtomicU32 = AtomicU32::new(0);
/// Whether a paint slot has been changed on the current vehicle.
pub static PAINT_CHANGED: AtomicBool = AtomicBool::new(false);
/// Whether an Undo Random Look snapshot is available for the current vehicle.
pub static CAN_UNDO_RANDOM: AtomicBool = AtomicBool::new(false);

fn colour_names() -> &'static [&'static str] {
    static NAMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        std::iter::once("Unchanged")
            .chain(COLOURS.iter().map(|(n, _)| *n))
            .collect()
    })
}

/// The shared state: written on the game thread, read on the menu
/// thread. Requests travel the other way through `REQUESTS`.
pub static SHARED: Mutex<CarState> = Mutex::new(CarState {
    vehicle: [0, 0],
    readable: false,
    slots: Vec::new(),
    parts: Vec::new(),
    fitted: Vec::new(),
    kit: 0,
    model: 0,
    why: "",
    own_parts: Vec::new(),
    catalog_paints: false,
});

/// The menu shows one of the shop's rows: the game thread follows the
/// car the player is in only then.
pub static VIEWING: AtomicBool = AtomicBool::new(false);

/// How many build slots the shop keeps.
pub const BUILDS: usize = 3;

/// One saved build: optional model key (0 for legacy saves) and slot:item pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedBuild {
    pub model: u64,
    pub parts: Vec<(u32, u32)>,
}

fn builds_file() -> std::path::PathBuf {
    crate::settings::dir().join("viseSOR-Builds.txt")
}

/// `n [@model_hex] slot:item slot:item …`, one line a build.
fn parse_builds(text: &str) -> Vec<(usize, SavedBuild)> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace().peekable();
            let n: usize = words.next()?.parse().ok()?;
            let mut model = 0u64;
            if let Some(tok) = words.peek().and_then(|w| w.strip_prefix('@')) {
                if let Ok(m) = u64::from_str_radix(tok, 16) {
                    model = m;
                    words.next();
                }
            }
            let parts = words
                .filter_map(|w| {
                    let (slot, item) = w.split_once(':')?;
                    Some((
                        u32::from_str_radix(slot, 16).ok()?,
                        u32::from_str_radix(item, 16).ok()?,
                    ))
                })
                .collect();
            Some((n, SavedBuild { model, parts }))
        })
        .collect()
}

/// The saved build `n`, empty when nothing was saved there.
pub fn read_build_entry(n: usize) -> SavedBuild {
    std::fs::read_to_string(builds_file())
        .ok()
        .and_then(|t| parse_builds(&t).into_iter().find(|(i, _)| *i == n))
        .map(|(_, b)| b)
        .unwrap_or(SavedBuild { model: 0, parts: Vec::new() })
}

/// The parts of build `n`, empty when nothing was saved there.
pub fn read_build(n: usize) -> Vec<(u32, u32)> {
    read_build_entry(n).parts
}

fn write_build(n: usize, model: u64, parts: &[(u32, u32)]) -> std::io::Result<()> {
    let mut builds = std::fs::read_to_string(builds_file())
        .map(|t| parse_builds(&t))
        .unwrap_or_default();
    builds.retain(|(i, _)| *i != n);
    builds.push((n, SavedBuild { model, parts: parts.to_vec() }));
    builds.sort_by_key(|(i, _)| *i);
    let text: String = builds
        .iter()
        .map(|(i, b)| {
            let model_tok = if b.model != 0 {
                format!(" @{:x}", b.model)
            } else {
                String::new()
            };
            let cells: String = b.parts.iter().map(|(s, v)| format!(" {s:x}:{v:x}")).collect();
            format!("{i}{model_tok}{cells}\n")
        })
        .collect();
    std::fs::create_dir_all(crate::settings::dir())?;
    std::fs::write(builds_file(), text)
}

/// The request queue — bounded, oldest dropped, the trainer's way.
static REQUESTS: Mutex<VecDeque<Request>> = Mutex::new(VecDeque::new());
/// Set when a fit batch finished: the menu pages rebuild to show it.
pub static DIRTY: AtomicBool = AtomicBool::new(false);
/// The last fit's outcome, for the row's reply (1 took, -1 refused).
pub static LAST_FIT: AtomicU32 = AtomicU32::new(0);

/// Asks the game thread; the queue keeps the newest sixteen, plenty
/// for anything a menu can click.
pub fn ask(r: Request) {
    let mut q = REQUESTS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= 16 {
        q.pop_front();
    }
    q.push_back(r);
}

/// The game thread's end of the queue.
pub fn take_requests() -> Vec<Request> {
    let mut q = REQUESTS.lock().unwrap_or_else(|e| e.into_inner());
    q.drain(..).collect()
}

/// The id of item `item` of page `page` — the mods' pattern, the
/// vshop namespace.
fn id_of(page: usize, item: usize) -> Id {
    intern(&format!("vshop.{page}.{item}"))
}

/// `(page, item)` of an id `id_of` made.
pub fn parse(id: &str) -> Option<(usize, usize)> {
    let rest = id.strip_prefix("vshop.")?;
    if rest == "root" {
        return None;
    }
    let (page, item) = rest.split_once('.')?;
    Some((page.parse().ok()?, item.parse().ok()?))
}

/// Interned strings for the runtime-built labels — the mods' own
/// pattern: leaked, never freed, bounded by what the game ships.
pub(crate) fn intern(text: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::OnceLock;
    static SEEN: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut seen = SEEN.get_or_init(|| Mutex::new(HashSet::new())).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&s) = seen.get(text) {
        return s;
    }
    let leaked: &'static str = Box::leak(text.to_owned().into_boxed_str());
    seen.insert(leaked);
    leaked
}

/// The names of an inline choice row with readable `(k/N)` progress,
/// leaked once per distinct list.
fn choice_names(parts: &[u32]) -> &'static [&'static str] {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static SEEN: OnceLock<Mutex<HashMap<Vec<u32>, &'static [&'static str]>>> = OnceLock::new();
    let mut seen = SEEN
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(&names) = seen.get(parts) {
        return names;
    }
    let total = parts.len();
    let mut names: Vec<&'static str> = vec![intern(&format!("Stock (0/{total})"))];
    for (idx, &p) in parts.iter().enumerate() {
        let label = display_part_name(p);
        names.push(intern(&format!("{label} ({}/{total})", idx + 1)));
    }
    let leaked: &'static [&'static str] = Box::leak(names.into_boxed_slice());
    seen.insert(parts.to_vec(), leaked);
    leaked
}

fn action(id: impl Into<Id>, label: &'static str, help: &'static str) -> Item {
    Item::new(id.into(), label, help, Kind::Action)
}

/// Logical group order: Performance, Paint & Wraps, Body, Wheels & Tires,
/// Lights, Windows & Interior, Police & Emergency, Plates, Advanced.
const GROUP_ORDER: [usize; 9] = [0, 2, 3, 1, 4, 5, 6, 7, 8];

/// The mod shop's pages, following `first` pages already in the menu:
/// the root, a page per non-empty slot group, dedicated browsable pages
/// for long slots (`> INLINE_CHOICE_LIMIT` parts), factory versions,
/// standout versions, saved builds, and paint colour.
pub fn pages(first: usize) -> Vec<Page> {
    let car = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if !car.readable {
        let why = if car.why.is_empty() { "Get in a vehicle first" } else { car.why };
        return vec![Page {
            title: "Mod Shop",
            items: vec![
                action(
                    id_of(0, 2),
                    why,
                    "The shop reads the vehicle you're in: its slots, the parts the game lists for them, what they wear. It fills by itself once you sit in one.",
                ),
                action("vshop.refresh.0", "Re-read this car", "Reads the slots and parts again."),
            ],
        }];
    }
    // (group, table order, slot, index in the car's own arrays)
    let mut ordered: Vec<(usize, usize, u32, usize)> = Vec::new();
    for (car_idx, &slot) in car.slots.iter().enumerate() {
        if is_destructive_slot(slot) {
            continue;
        }
        let has_parts = car.parts.get(car_idx).is_some_and(|p| !p.is_empty());
        if !has_parts {
            continue;
        }
        let (group, order) = match slot_info(slot) {
            Some((g, _)) => (g, data::SLOTS.iter().position(|(h, _, _)| *h == slot).unwrap_or(usize::MAX)),
            None => (data::SLOT_GROUPS.len() - 1, usize::MAX),
        };
        ordered.push((group, order, slot, car_idx));
    }
    ordered.sort_by_key(|&(g, o, s, _)| (GROUP_ORDER.iter().position(|&x| x == g), o, s));
    let mut groups: Vec<usize> = ordered.iter().map(|&(g, ..)| g).collect();
    groups.dedup();

    // Long slots (> INLINE_CHOICE_LIMIT parts) get dedicated browsable list pages.
    let long_slots: Vec<(u32, usize)> = ordered
        .iter()
        .filter(|&&(_, _, _, idx)| {
            car.parts.get(idx).map_or(false, |p| p.len() > INLINE_CHOICE_LIMIT)
        })
        .map(|&(_, _, slot, idx)| (slot, idx))
        .collect();

    let perf_slot_count = ordered
        .iter()
        .filter(|&&(g, _, _, idx)| {
            g == 0 && car.parts.get(idx).and_then(|p| pick_best_upgrade(p)).is_some()
        })
        .count();
    let mut ordered_random = 0usize;
    for (idx, &slot) in car.slots.iter().enumerate() {
        if car.own_parts.get(idx).is_some_and(|p| !random_candidates(slot, p).is_empty()) {
            ordered_random += 1;
        }
    }
    let safe_random_count = ordered_random + usize::from(car.catalog_paints);

    let long_base = first + 1 + groups.len();
    let versions_at = long_base + long_slots.len();

    let mut version_rows: Vec<Item> = Vec::new();
    for kit in kits_of(car.model) {
        for (n, &preset) in kit.presets.iter().enumerate() {
            let label = match preset_name(preset) {
                Some(name) => intern(name),
                None if kit.presets.len() == 1 => intern(kit.name),
                None => intern(&format!("{} — version {}", kit.name, n + 1)),
            };
            version_rows.push(action(
                intern(&format!("vshop.preset.{preset:x}")),
                label,
                "The car becomes this version at once — its mod kit, parts and livery, the way the game builds the police and service ones.",
            ));
        }
    }
    let mut standout_rows: Vec<Item> = Vec::new();
    for (idx, s) in standouts_of(car.model) {
        standout_rows.push(action(
            intern(&format!("vshop.standout.{idx}")),
            s.name,
            "Applies this special/standout configuration (kit, parts, and livery) to the car you're in.",
        ));
    }
    let standouts_at = versions_at + usize::from(!version_rows.is_empty());
    let builds_at = standouts_at + usize::from(!standout_rows.is_empty());
    let colour_at = builds_at + 1;

    let changed = STOCK_CHANGED.load(Ordering::Relaxed);
    let can_undo_random = CAN_UNDO_RANDOM.load(Ordering::Relaxed);

    let mut root = vec![
        Item::new(
            "go.vshop.colour",
            "Paint Colour",
            "Pick a primary or secondary colour: the nearest of the game's own paints goes on.",
            Kind::Submenu(colour_at),
        ),
    ];
    if perf_slot_count > 0 {
        root.push(action(
            id_of(0, 0),
            intern(&format!("Full Upgrade ({perf_slot_count} slots)")),
            "Fits the highest safe Stage or Level in every performance slot on this vehicle. Visual parts stay untouched.",
        ));
    }
    if safe_random_count > 0 {
        root.push(action(
            id_of(0, 3),
            "Random Look",
            "Applies a safe random combination of paint, rims, cosmetic body parts, and headlights. Leaves stance, wheels, and essential body panels intact.",
        ));
    }
    if can_undo_random {
        root.push(action(
            id_of(0, 4),
            "Undo Random Look",
            "Reverts the parts changed by the last Random Look on this vehicle.",
        ));
    }
    let stock_label = if changed > 0 {
        intern(&format!("Back to Stock ({changed} changed)"))
    } else {
        "Back to Stock"
    };
    let stock_help = if changed > 0 {
        "Puts back everything the shop changed on this car, exactly as it was."
    } else {
        "Nothing changed on this car yet."
    };
    root.push(action(id_of(0, 1), stock_label, stock_help));

    for (i, &g) in groups.iter().enumerate() {
        let count = ordered.iter().filter(|&&(og, ..)| og == g).count();
        let fitted_count = ordered
            .iter()
            .filter(|&&(og, _, _, idx)| og == g && car.fitted.get(idx).copied().unwrap_or(0) != 0)
            .count();
        root.push(Item::new(
            intern(&format!("go.vshop.group.{g}")),
            data::SLOT_GROUPS[g],
            intern(&format!("{count} {} ({fitted_count} fitted)", tr("slots on this vehicle"))),
            Kind::Submenu(first + 1 + i),
        ));
    }
    if !version_rows.is_empty() {
        root.push(Item::new(
            "go.vshop.versions",
            "Factory Versions",
            "Police, taxi, service and special versions of this vehicle — applied to the car you're in, the game's own presets.",
            Kind::Submenu(versions_at),
        ));
    }
    if !standout_rows.is_empty() {
        root.push(Item::new(
            "go.vshop.standouts",
            "Special & Standout Versions",
            "Unique, story, gang, and mission configurations for this model — applied to the car you're in.",
            Kind::Submenu(standouts_at),
        ));
    }
    root.push(Item::new(
        "go.vshop.builds",
        "Saved Builds",
        "Keep the parts this car wears, and put them back on later.",
        Kind::Submenu(builds_at),
    ));
    root.push(action("vshop.refresh.0", "Re-read this car", "Reads the slots and parts again."));

    let mut out = vec![Page { title: "Mod Shop", items: root }];
    let wearing_summary = |idx: usize| -> &'static str {
        let fitted = car.fitted.get(idx).copied().unwrap_or(0);
        let parts = car.parts.get(idx).map(|v| v.as_slice()).unwrap_or(&[]);
        if fitted == 0 {
            intern(&format!("Stock (0/{})", parts.len()))
        } else {
            let name = display_part_name(fitted);
            match parts.iter().position(|&p| p == fitted) {
                Some(pos) => intern(&format!("{name} ({}/{})", pos + 1, parts.len())),
                None => intern(&format!("{name} (custom)")),
            }
        }
    };

    // Group pages: short slots inline as Choice, long slots as browsable Submenu.
    for &g in &groups {
        let items: Vec<Item> = ordered
            .iter()
            .filter(|o| o.0 == g)
            .filter_map(|&(_, _, slot, idx)| {
                let (_, name) = slot_info(slot).unwrap_or((0, "Unknown slot"));
                let parts = car.parts.get(idx)?;
                if parts.is_empty() {
                    return None;
                }
                if parts.len() <= INLINE_CHOICE_LIMIT {
                    Some(Item::new(
                        intern(&format!("vshop.fit.{slot:x}")),
                        name,
                        intern(&format!("{}: {}", tr("Wearing"), wearing_summary(idx))),
                        Kind::Choice(choice_names(parts)),
                    ))
                } else {
                    let page_idx = long_slots
                        .iter()
                        .position(|&(s, _)| s == slot)
                        .map(|p| long_base + p)?;
                    Some(Item::new(
                        intern(&format!("go.vshop.slot.{slot:x}")),
                        intern(&format!("{name} ({})", parts.len())),
                        intern(&format!("{}: {} — open to browse list", tr("Wearing"), wearing_summary(idx))),
                        Kind::Submenu(page_idx),
                    ))
                }
            })
            .collect();
        out.push(Page { title: data::SLOT_GROUPS[g], items });
    }

    // Dedicated browsable pages for long slots.
    for &(slot, idx) in &long_slots {
        let (_, name) = slot_info(slot).unwrap_or((0, "Slot"));
        let fitted = car.fitted.get(idx).copied().unwrap_or(0);
        let parts = car.parts.get(idx).map(|v| v.as_slice()).unwrap_or(&[]);
        let total = parts.len();
        let mut items = Vec::with_capacity(total + 1);
        let stock_lbl = if fitted == 0 {
            intern(&format!("● Stock / Remove (0/{total})"))
        } else {
            intern(&format!("Stock / Remove (0/{total})"))
        };
        items.push(action(
            intern(&format!("vshop.pick.{slot:x}.0")),
            stock_lbl,
            "Restores this slot to stock.",
        ));
        for (pos, &part) in parts.iter().enumerate() {
            let pname = display_part_name(part);
            let lbl = if part == fitted {
                intern(&format!("● {pname} ({}/{total})", pos + 1))
            } else {
                intern(&format!("{pname} ({}/{total})", pos + 1))
            };
            items.push(action(
                intern(&format!("vshop.pick.{slot:x}.{part:x}")),
                lbl,
                intern(&format!("Fits {pname} in {name}.")),
            ));
        }
        out.push(Page { title: name, items });
    }

    if !version_rows.is_empty() {
        out.push(Page { title: "Factory Versions", items: version_rows });
    }
    if !standout_rows.is_empty() {
        out.push(Page { title: "Special & Standout Versions", items: standout_rows });
    }
    let mut builds = Vec::new();
    for n in 1..=BUILDS {
        let entry = read_build_entry(n);
        let saved = entry.parts.len();
        if saved > 0 {
            let compat = if entry.model != 0 && car.model != 0 && entry.model != car.model {
                " (different model — only matching slots apply)"
            } else {
                ""
            };
            builds.push(action(
                intern(&format!("vshop.build.apply.{n}")),
                intern(&format!("{} {n} ({saved} parts)", tr("Apply build"))),
                intern(&format!("{saved} {}{compat}", tr("parts saved here."))),
            ));
        }
        builds.push(action(
            intern(&format!("vshop.build.save.{n}")),
            intern(&format!("{} {n}", tr("Save to build"))),
            "Keeps every part this car wears now, paint included.",
        ));
    }
    out.push(Page { title: "Saved Builds", items: builds });

    let paint_changed = PAINT_CHANGED.load(Ordering::Relaxed);
    let mut colour: Vec<Item> = [("vshop.colour.1", "Primary colour"), ("vshop.colour.2", "Secondary colour")]
        .into_iter()
        .map(|(id, label)| {
            Item::new(
                id,
                label,
                "Left/Right picks the colour. The first time, the shop reads the game's paints briefly before it goes on.",
                Kind::Choice(colour_names()),
            )
        })
        .collect();
    colour.push(action(
        "vshop.colour.restore",
        "Restore the car's paint",
        if paint_changed {
            "Puts back the paint the car wore before the shop touched it."
        } else {
            "Paint has not been changed on this car yet."
        },
    ));
    out.push(Page { title: "Paint Colour", items: colour });
    out
}

/// The value item `id` shows: the fitted part's index in its slot's
/// list, 0 for stock or unknown.
pub fn value(id: &str) -> Value {
    if let Some(n) = id.strip_prefix("vshop.colour.") {
        let channel = usize::from(n == "2");
        return Value::Index(PAINT_SHOWN[channel].load(Ordering::Relaxed) as usize);
    }
    let Some(slot) = id.strip_prefix("vshop.fit.") else {
        return Value::None;
    };
    let Ok(hash) = u32::from_str_radix(slot, 16) else {
        return Value::None;
    };
    let car = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(idx) = car.slots.iter().position(|s| *s == hash) else {
        return Value::Index(0);
    };
    let fitted = car.fitted.get(idx).copied().unwrap_or(0);
    let pos = car
        .parts
        .get(idx)
        .and_then(|parts| parts.iter().position(|p| *p == fitted));
    Value::Index(pos.map(|p| p + 1).unwrap_or(0))
}

fn show_fitted(slot: u32, item: u32) {
    let mut car = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(idx) = car.slots.iter().position(|s| *s == slot) {
        if let Some(f) = car.fitted.get_mut(idx) {
            *f = item;
            DIRTY.store(true, Ordering::Relaxed);
        }
    }
}

/// The menu set item `id`.
pub fn apply(id: &str, value: Value) -> Result<Option<String>, String> {
    if id == "vshop.colour.restore" {
        if !PAINT_CHANGED.load(Ordering::Relaxed) {
            return Ok(Some("Paint has not been changed on this car yet.".into()));
        }
        for shown in &PAINT_SHOWN {
            shown.store(0, Ordering::Relaxed);
        }
        ask(Request::PaintRestore);
        return Ok(Some("The car's own paint is going back on.".into()));
    }
    if let Some(n) = id.strip_prefix("vshop.colour.") {
        let channel = usize::from(n == "2");
        let Value::Index(i) = value else {
            return Err("Not a colour choice.".into());
        };
        PAINT_SHOWN[channel].store(i as u32, Ordering::Relaxed);
        if i == 0 {
            return Ok(None);
        }
        let colour = i - 1;
        if colour >= COLOURS.len() {
            return Err("No such colour.".into());
        }
        ask(Request::Paint { channel, colour });
        return Ok(Some("The colour is going on.".into()));
    }
    if let Some(hash) = id.strip_prefix("vshop.preset.") {
        let preset = u32::from_str_radix(hash, 16).map_err(|_| "Not a preset.".to_string())?;
        ask(Request::ApplyPreset { preset });
        return Ok(Some("The version goes on — the car re-reads itself a moment later.".into()));
    }
    if let Some(idx) = id.strip_prefix("vshop.standout.") {
        let index: usize = idx.parse().map_err(|_| "Not a standout version.".to_string())?;
        if index >= standout::STANDOUT_VEHICLES.len() {
            return Err("No such standout version.".into());
        }
        ask(Request::ApplyStandout { index });
        return Ok(Some("The special configuration goes on — the car re-reads itself a moment later.".into()));
    }
    if let Some(n) = id.strip_prefix("vshop.build.save.") {
        let n: usize = n.parse().map_err(|_| "Not a build.".to_string())?;
        let car = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        if !car.readable {
            return Err("Get in a vehicle first".into());
        }
        let model = car.model;
        let parts: Vec<(u32, u32)> = car
            .slots
            .iter()
            .zip(car.fitted.iter())
            .filter(|(_, item)| **item != 0)
            .map(|(s, i)| (*s, *i))
            .collect();
        drop(car);
        write_build(n, model, &parts).map_err(|e| format!("{e}"))?;
        DIRTY.store(true, Ordering::Relaxed);
        return Ok(Some(format!("{} {n}: {}", tr("Saved to build"), parts.len())));
    }
    if let Some(n) = id.strip_prefix("vshop.build.apply.") {
        let n: usize = n.parse().map_err(|_| "Not a build.".to_string())?;
        if read_build(n).is_empty() {
            return Err("Nothing saved in this build yet.".into());
        }
        ask(Request::ApplyBuild { n });
        return Ok(Some("The saved parts are going on.".into()));
    }
    if let Some(rest) = id.strip_prefix("vshop.pick.") {
        let (slot_hex, item_hex) = rest.split_once('.').ok_or("Not a part row.")?;
        let slot = u32::from_str_radix(slot_hex, 16).map_err(|_| "Not a slot.".to_string())?;
        let item = u32::from_str_radix(item_hex, 16).map_err(|_| "Not a part.".to_string())?;
        if item == 0 {
            show_fitted(slot, 0);
            ask(Request::Remove { slot });
            return Ok(Some("Back to stock on this slot.".into()));
        }
        show_fitted(slot, item);
        ask(Request::Fit { slot, item });
        let name = display_part_name(item);
        return Ok(Some(format!("{} {name}…", tr("Fitting"))));
    }
    if let Some(slot) = id.strip_prefix("vshop.fit.") {
        let hash = u32::from_str_radix(slot, 16).map_err(|_| "Not a slot.".to_string())?;
        let Value::Index(i) = value else {
            return Err("Not a part choice.".into());
        };
        if i == 0 {
            show_fitted(hash, 0);
            ask(Request::Remove { slot: hash });
            return Ok(Some("Back to stock on this slot.".into()));
        }
        let mut car = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        let idx = car.slots.iter().position(|s| *s == hash).ok_or("The car changed.")?;
        let item = car
            .parts
            .get(idx)
            .and_then(|parts| parts.get(i - 1))
            .copied()
            .ok_or("No such part.")?;
        if let Some(f) = car.fitted.get_mut(idx) { *f = item; }
        drop(car);
        DIRTY.store(true, Ordering::Relaxed);
        ask(Request::Fit { slot: hash, item });
        let name = display_part_name(item);
        return Ok(Some(format!("{} {name}…", tr("Fitting"))));
    }
    if id.starts_with("vshop.refresh.") {
        ask(Request::Inspect);
        return Ok(Some("Re-reading the car.".into()));
    }
    match parse(id) {
        Some((0, 0)) => {
            ask(Request::FullUpgrade);
            Ok(Some("Full upgrade asked: the highest safe stage in every performance slot.".into()))
        }
        Some((0, 1)) => {
            if STOCK_CHANGED.load(Ordering::Relaxed) == 0 {
                return Ok(Some("Nothing changed on this car yet.".into()));
            }
            ask(Request::BackToStock);
            Ok(Some("Back to stock asked.".into()))
        }
        Some((0, 2)) => Ok(Some("Sit in a vehicle: the shop fills by itself.".into())),
        Some((0, 3)) => {
            ask(Request::RandomLook);
            Ok(Some("Applying a safe random look…".into()))
        }
        Some((0, 4)) => {
            if !CAN_UNDO_RANDOM.load(Ordering::Relaxed) {
                return Ok(Some("No random look to undo on this car.".into()));
            }
            ask(Request::UndoRandomLook);
            Ok(Some("Undoing the last random look…".into()))
        }
        _ => Err("Not a mod shop row.".into()),
    }
}

// The keys in the generated tables are the game's own — proven here
// against the models vehicles.txt keys explicitly, and every table
// sorted, or the binary searches would lie.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builds_read_back() {
        let builds = parse_builds("2 ab:cd 1:2\n3 @deadbeef 10:20\nnonsense\n1\n");
        assert_eq!(
            builds,
            vec![
                (2, SavedBuild { model: 0, parts: vec![(0xab, 0xcd), (1, 2)] }),
                (3, SavedBuild { model: 0xdeadbeef, parts: vec![(0x10, 0x20)] }),
                (1, SavedBuild { model: 0, parts: Vec::new() }),
            ]
        );
    }

    #[test]
    fn the_model_keys_are_the_games_own() {
        assert_eq!(model_key("lowline"), 0xE72C_8698_3FEF_4C16);
        assert_eq!(model_key("apc"), 0x3E44_C05A_19E2_EBBD);
        assert_eq!(model_key("blast"), 0xFDA9_BEA1_D416_F987);
        assert_eq!(model_key("bison1800"), 0x0900_32E0_9079_F6FE);
    }

    #[test]
    fn the_preset_tables_are_sorted_for_the_binary_searches() {
        let keys: Vec<u64> = presets::MODEL_KITS.iter().map(|(k, _)| *k).collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        let names: Vec<u32> = presets::PRESET_NAMES.iter().map(|(h, _)| *h).collect();
        assert!(names.windows(2).all(|w| w[0] < w[1]));
        let parts: Vec<u64> = presets::MODEL_PARTS.iter().map(|(k, _)| *k).collect();
        assert!(parts.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn the_kits_cover_the_research_numbers() {
        let kits: usize = presets::MODEL_KITS.iter().map(|(_, k)| k.len()).sum();
        let count: usize = presets::MODEL_KITS
            .iter()
            .flat_map(|(_, k)| k.iter())
            .map(|k| k.presets.len())
            .sum();
        assert_eq!(kits, 365);
        assert_eq!(count, 3344);
        let lowline = kits_of(model_key("lowline"));
        assert!(!lowline.is_empty());
        assert_eq!(preset_name(0x25A2_17E7), Some("Police Lowline"));
    }

    #[test]
    fn random_look_excludes_destructive_and_stance_slots() {
        // Destructive slots excluded from both manual and random
        assert!(is_destructive_slot(0xBCBD_A116)); // Tire Removal
        assert!(!is_safe_random_slot(0xBCBD_A116));
        // Stance / geometry slots excluded from Random Look
        assert!(!is_safe_random_slot(0x2210_2152)); // Camber
        assert!(!is_safe_random_slot(0x5DAB_D1FE)); // Ride Height (Front)
        assert!(!is_safe_random_slot(0x70CC_453C)); // Wheel Size
        assert!(!is_safe_random_slot(0x805D_8F10)); // Livery / Wrap
        assert!(!is_safe_random_slot(0xEF9F_3DC2)); // Fenders
        // Safe cosmetic slots allowed
        assert!(is_safe_random_slot(0xFDB5_08CB)); // Primary Paint
        assert!(is_safe_random_slot(0x5FBD_8E4D)); // Rims
        assert!(!is_safe_random_slot(0x975A_C445)); // Wheel position
        assert!(is_safe_random_slot(0x8CB8_1681)); // Spoiler
    }

    #[test]
    fn safety_filters_block_damaged_and_keep_unnamed_manual_parts() {
        // 0x0038F1EE = "Damaged Hood 1", 0x002C4C78 = "Damaged Window Rm2"
        assert!(!is_safe_manual_part(0x0038_F1EE));
        assert!(!is_safe_manual_part(0x002C_4C78));
        assert!(!is_safe_auto_part(0x0038_F1EE));
        // 0x004CE24C = "Tall Off-Road Bumper" (safe)
        assert!(is_safe_manual_part(0x004C_E24C));
        assert!(is_safe_auto_part(0x004C_E24C));
        // Unnamed hash: allowed in manual, blocked in auto
        assert!(is_safe_manual_part(0xDEAD_BEEF));
        assert!(!is_safe_auto_part(0xDEAD_BEEF));
    }

    #[test]
    fn clean_part_name_strips_gta_tags() {
        assert_eq!(
            clean_part_name("Snowflake 10~case_lower~s~case_end~ SUV Rims"),
            "Snowflake 10s SUV Rims"
        );
        assert_eq!(clean_part_name("Plain Bumper"), "Plain Bumper");
    }

    #[test]
    fn random_candidates_allow_unnamed_rims_and_paints_only() {
        let unnamed = [0xDEAD_BEEF, 0, 0xDEAD_BEEF];
        assert_eq!(random_candidates(0x5FBD_8E4D, &unnamed), vec![0xDEAD_BEEF]);
        assert_eq!(random_candidates(RANDOM_PRIMARY, &unnamed), vec![0xDEAD_BEEF]);
        assert!(random_candidates(0xE7A4_B1F5, &unnamed).is_empty());
        for &(h, n) in data::PART_NAMES.iter() {
            let n = n.to_ascii_lowercase();
            if ["stripped", "replacement part", "hidebone", "disable", "police", "taxi", "siren"]
                .iter().any(|w| n.contains(w))
            {
                assert!(!is_safe_auto_part(h), "{n}");
            }
        }
    }

    #[test]
    fn random_secondary_paint_matches_the_primary_colour() {
        let colours = vec![
            (RANDOM_PRIMARY, 1, [20, 40, 160]),
            (RANDOM_SECONDARY_ALT, 2, [230, 220, 20]),
            (RANDOM_SECONDARY_ALT, 3, [25, 45, 150]),
            (RANDOM_SECONDARY_ALT, 4, [24, 24, 26]),
        ];
        assert_eq!(coordinated_paint(1, &[2, 3, 4], &colours, RANDOM_SECONDARY_ALT, 0), Some(3));
        assert_eq!(coordinated_paint(1, &[2, 3, 4], &colours, RANDOM_SECONDARY_ALT, 2), Some(4));
        assert_eq!(coordinated_paint(0xDEAD_BEEF, &[0xDEAD_BEE0], &[], RANDOM_SECONDARY, 0), None);
    }
}
