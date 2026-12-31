//! Atomic TOML persistence with rolling backups (.bak1/.bak2/.bak3), schema validation,
//! safe read-only fallback on corrupt files (never overwrites after a failed load),
//! and one-time migration of saved bodyshape data from viseSOR.

use crate::catalog::{Catalog, Gender, ItemOverride, PreMadeOutfit};
use crate::sliders::BODY_CONTROLS;
use crate::state::{
    AdminLogEntry, BodySorState, CharacterId, CharacterProfile, CustomOutfit, SavedAppearance,
    SCHEMA_VERSION,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use toml::Value;

#[derive(Debug)]
pub enum StorageError {
    Io(String),
    Parse(String),
    ReadOnlyAfterCorruptLoad,
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("bodySOR")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config").join("bodySOR")
    } else {
        PathBuf::from("bodySOR_data")
    }
}

pub fn default_state_path() -> PathBuf {
    default_data_dir().join("state.toml")
}

/// Atomically save state to path with rolling .bak1/.bak2/.bak3 backups.
/// Refuses to overwrite if the state was loaded in read-only recovery mode.
pub fn save_state(state: &BodySorState, path: &Path) -> Result<(), StorageError> {
    if state.storage_read_only {
        return Err(StorageError::ReadOnlyAfterCorruptLoad);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| StorageError::Io(e.to_string()))?;
    }

    let serialized = serialize_state(state);
    let tmp = path.with_extension("toml.tmp");
    {
        let mut f = File::create(&tmp).map_err(|e| StorageError::Io(e.to_string()))?;
        f.write_all(serialized.as_bytes())
            .map_err(|e| StorageError::Io(e.to_string()))?;
        f.sync_all().map_err(|e| StorageError::Io(e.to_string()))?;
    }

    let bak1 = path.with_extension("toml.bak1");
    let bak2 = path.with_extension("toml.bak2");
    let bak3 = path.with_extension("toml.bak3");
    if bak2.exists() { let _ = fs::rename(&bak2, &bak3); }
    if bak1.exists() { let _ = fs::rename(&bak1, &bak2); }
    if path.exists() { let _ = fs::copy(path, &bak1); }

    fs::rename(&tmp, path).map_err(|e| StorageError::Io(e.to_string()))?;
    Ok(())
}

/// Load state from path. If missing, creates fresh starter state.
/// If corrupt, NEVER overwrites - returns a safe starter state marked storage_read_only = true
/// with load_warning populated so the user can inspect or restore a backup.
pub fn load_state(path: &Path, catalog: &mut Catalog) -> BodySorState {
    if !path.exists() {
        return BodySorState::new_with_starter(catalog);
    }
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            let mut s = BodySorState::new_with_starter(catalog);
            s.storage_read_only = true;
            s.load_warning = Some(format!("Failed reading save file ({e}); read-only recovery active."));
            return s;
        }
    };
    match deserialize_state(&raw, catalog) {
        Ok(s) => s,
        Err(err) => {
            let mut s = BodySorState::new_with_starter(catalog);
            s.storage_read_only = true;
            s.load_warning = Some(format!(
                "Corrupt save file ({err}); read-only mode enabled so nothing is overwritten."
            ));
            s
        }
    }
}

pub fn serialize_state(state: &BodySorState) -> String {
    let mut root = toml::map::Map::new();
    root.insert("schema_version".into(), Value::Integer(state.schema_version as i64));
    root.insert("wallet_balance".into(), Value::Integer(state.wallet_balance as i64));
    root.insert("active_character".into(), Value::String(state.active_character.key()));
    root.insert("migrated_from_visesor".into(), Value::Boolean(state.migrated_from_visesor));

    root.insert(
        "owned_items".into(),
        Value::Array(state.owned_items.iter().map(|&id| Value::Integer(id as i64)).collect()),
    );
    root.insert(
        "acquired_order".into(),
        Value::Array(state.acquired_order.iter().map(|&id| Value::Integer(id as i64)).collect()),
    );
    root.insert(
        "owned_outfits".into(),
        Value::Array(state.owned_outfits.iter().map(|s| Value::String(s.clone())).collect()),
    );
    root.insert(
        "synced_wardrobe_items".into(),
        Value::Array(state.synced_wardrobe_items.iter().map(|&id| Value::Integer(id as i64)).collect()),
    );
    let mut failed_tbl = toml::map::Map::new();
    for (&id, why) in &state.failed_wardrobe_items {
        failed_tbl.insert(id.to_string(), Value::String(why.clone()));
    }
    root.insert("failed_wardrobe_items".into(), Value::Table(failed_tbl));

    let mut set = toml::map::Map::new();
    set.insert("open_key".into(), Value::Integer(state.settings.open_key as i64));
    set.insert("debug_hotkey_label".into(), Value::String(state.settings.debug_hotkey_label.clone()));
    set.insert("preview_while_browsing".into(), Value::Boolean(state.settings.preview_while_browsing));
    set.insert("auto_apply_on_enter".into(), Value::Boolean(state.settings.auto_apply_on_enter));
    set.insert("free_mode".into(), Value::Boolean(state.settings.free_mode));
    set.insert("preview_camera".into(), Value::Boolean(state.settings.preview_camera));
    set.insert("force_outfit".into(), Value::Boolean(state.settings.force_outfit));
    set.insert("dress_animation".into(), Value::Boolean(state.settings.dress_animation));
    set.insert("share_backend_url".into(), Value::String(state.settings.share_backend_url.clone()));
    set.insert("save_item_photos".into(), Value::Boolean(state.settings.save_item_photos));
    root.insert("settings".into(), Value::Table(set));

    let mut profs = toml::map::Map::new();
    for (key, p) in &state.profiles {
        let mut pt = toml::map::Map::new();
        pt.insert("height_pct".into(), Value::Float(p.height_pct as f64));

        let mut eq = toml::map::Map::new();
        for (&cat, &id) in &p.equipped {
            eq.insert(cat.to_string(), Value::Integer(id as i64));
        }
        pt.insert("equipped".into(), Value::Table(eq));

        pt.insert(
            "layered_items".into(),
            Value::Array(p.layered_items.iter().map(|&id| Value::Integer(id as i64)).collect()),
        );

        let map_f32 = |m: &BTreeMap<String, f32>| -> Value {
            let mut t = toml::map::Map::new();
            for (k, &v) in m {
                t.insert(k.clone(), Value::Float(v as f64));
            }
            Value::Table(t)
        };
        pt.insert("body_sliders".into(), map_f32(&p.body_sliders));
        pt.insert("body_base".into(), map_f32(&p.body_base));
        pt.insert("face_sliders".into(), map_f32(&p.face_sliders));
        pt.insert("fit_sliders".into(), map_f32(&p.fit_sliders));
        if !p.player_stats.is_empty() {
            let mut st_tbl = toml::map::Map::new();
            for (k, v) in &p.player_stats {
                st_tbl.insert(k.clone(), Value::Integer(i64::from(*v)));
            }
            pt.insert("player_stats".into(), Value::Table(st_tbl));
        }

        let outfits: Vec<Value> = p
            .custom_outfits
            .iter()
            .map(|o| {
                let mut ot = toml::map::Map::new();
                ot.insert("id".into(), Value::String(o.id.clone()));
                ot.insert("name".into(), Value::String(o.name.clone()));
                ot.insert("created_ts".into(), Value::Integer(o.created_ts as i64));
                ot.insert("items".into(), Value::Array(o.items.iter().map(|&i| Value::Integer(i as i64)).collect()));
                Value::Table(ot)
            })
            .collect();
        pt.insert("custom_outfits".into(), Value::Array(outfits));

        let snaps: Vec<Value> = p
            .saved_appearances
            .iter()
            .map(|s| {
                let mut st = toml::map::Map::new();
                st.insert("id".into(), Value::String(s.id.clone()));
                st.insert("name".into(), Value::String(s.name.clone()));
                st.insert("created_ts".into(), Value::Integer(s.created_ts as i64));
                st.insert("height_pct".into(), Value::Float(s.height_pct as f64));
                let mut seq = toml::map::Map::new();
                for (&cat, &id) in &s.equipped {
                    seq.insert(cat.to_string(), Value::Integer(id as i64));
                }
                st.insert("equipped".into(), Value::Table(seq));
                st.insert("layered_items".into(), Value::Array(s.layered_items.iter().map(|&i| Value::Integer(i as i64)).collect()));
                st.insert("body_sliders".into(), map_f32(&s.body_sliders));
                st.insert("face_sliders".into(), map_f32(&s.face_sliders));
                st.insert("fit_sliders".into(), map_f32(&s.fit_sliders));
                Value::Table(st)
            })
            .collect();
        pt.insert("saved_appearances".into(), Value::Array(snaps));

        profs.insert(key.clone(), Value::Table(pt));
    }
    root.insert("profiles".into(), Value::Table(profs));

    let mut adm = toml::map::Map::new();
    adm.insert("next_log_seq".into(), Value::Integer(state.admin.next_log_seq as i64));
    if let Some(ref pin) = state.admin.pin {
        adm.insert("pin".into(), Value::String(pin.clone()));
    }
    let mut lim = toml::map::Map::new();
    lim.insert("body_min_pct".into(), Value::Float(state.admin.slider_limits.body_min_pct as f64));
    lim.insert("body_max_pct".into(), Value::Float(state.admin.slider_limits.body_max_pct as f64));
    lim.insert("height_max_pct".into(), Value::Float(state.admin.slider_limits.height_max_pct as f64));
    lim.insert("face_min_pct".into(), Value::Float(state.admin.slider_limits.face_min_pct as f64));
    lim.insert("face_max_pct".into(), Value::Float(state.admin.slider_limits.face_max_pct as f64));
    adm.insert("slider_limits".into(), Value::Table(lim));

    let mut ovs = toml::map::Map::new();
    for (&id, ov) in &state.admin.item_overrides {
        let mut t = toml::map::Map::new();
        if let Some(ref n) = ov.name { t.insert("name".into(), Value::String(n.clone())); }
        if let Some(ref d) = ov.description { t.insert("description".into(), Value::String(d.clone())); }
        if let Some(p) = ov.price { t.insert("price".into(), Value::Integer(p as i64)); }
        if let Some(c) = ov.cat { t.insert("cat".into(), Value::Integer(c as i64)); }
        if let Some(e) = ov.enabled { t.insert("enabled".into(), Value::Boolean(e)); }
        if let Some(f) = ov.featured { t.insert("featured".into(), Value::Boolean(f)); }
        ovs.insert(format!("{id:08X}"), Value::Table(t));
    }
    adm.insert("item_overrides".into(), Value::Table(ovs));

    let logs: Vec<Value> = state
        .admin
        .action_log
        .iter()
        .map(|l| {
            let mut lt = toml::map::Map::new();
            lt.insert("seq".into(), Value::Integer(l.seq as i64));
            lt.insert("timestamp".into(), Value::Integer(l.timestamp as i64));
            lt.insert("action".into(), Value::String(l.action.clone()));
            lt.insert("target".into(), Value::String(l.target.clone()));
            lt.insert("detail".into(), Value::String(l.detail.clone()));
            Value::Table(lt)
        })
        .collect();
    adm.insert("action_log".into(), Value::Array(logs));

    let coutfits: Vec<Value> = state
        .admin
        .custom_outfits
        .iter()
        .map(|o| {
            let mut ot = toml::map::Map::new();
            ot.insert("id".into(), Value::String(o.id.clone()));
            ot.insert("name".into(), Value::String(o.name.clone()));
            ot.insert("description".into(), Value::String(o.description.clone()));
            ot.insert("gender".into(), Value::Integer(o.gender as i64));
            ot.insert("price".into(), Value::Integer(o.price as i64));
            ot.insert("enabled".into(), Value::Boolean(o.enabled));
            ot.insert("featured".into(), Value::Boolean(o.featured));
            ot.insert("items".into(), Value::Array(o.items.iter().map(|&i| Value::Integer(i as i64)).collect()));
            Value::Table(ot)
        })
        .collect();
    adm.insert("custom_outfits".into(), Value::Array(coutfits));

    root.insert("admin".into(), Value::Table(adm));

    toml::to_string_pretty(&Value::Table(root)).unwrap_or_default()
}

pub fn deserialize_state(raw: &str, catalog: &mut Catalog) -> Result<BodySorState, String> {
    let tbl: toml::Table = raw.parse().map_err(|e: toml::de::Error| e.to_string())?;

    let ver = tbl.get("schema_version").and_then(Value::as_integer).unwrap_or(0) as u32;
    if ver == 0 || ver > SCHEMA_VERSION {
        return Err(format!("unsupported schema_version {ver}"));
    }

    let mut state = BodySorState::new_with_starter(catalog);
    state.schema_version = ver;
    if let Some(w) = tbl.get("wallet_balance").and_then(Value::as_integer) {
        state.wallet_balance = w.max(0) as u64;
    }
    if let Some(ac) = tbl.get("active_character").and_then(Value::as_str) {
        state.active_character = CharacterId::from_key(ac);
    }
    if let Some(m) = tbl.get("migrated_from_visesor").and_then(Value::as_bool) {
        state.migrated_from_visesor = m;
    }
    if let Some(arr) = tbl.get("owned_items").and_then(Value::as_array) {
        state.owned_items = arr.iter().filter_map(Value::as_integer).map(|v| v as u32).collect();
    }
    if let Some(arr) = tbl.get("acquired_order").and_then(Value::as_array) {
        state.acquired_order = arr.iter().filter_map(Value::as_integer).map(|v| v as u32).collect();
    }
    if let Some(arr) = tbl.get("owned_outfits").and_then(Value::as_array) {
        state.owned_outfits = arr.iter().filter_map(Value::as_str).map(String::from).collect();
    }
    if let Some(arr) = tbl.get("synced_wardrobe_items").and_then(Value::as_array) {
        state.synced_wardrobe_items = arr.iter().filter_map(Value::as_integer).map(|v| v as u32).collect();
    }
    if let Some(ft) = tbl.get("failed_wardrobe_items").and_then(Value::as_table) {
        for (k, v) in ft {
            if let (Ok(id), Some(why)) = (k.parse::<u32>(), v.as_str()) {
                state.failed_wardrobe_items.insert(id, why.to_string());
            }
        }
    }

    if let Some(set) = tbl.get("settings").and_then(Value::as_table) {
        if let Some(v) = set.get("open_key").and_then(Value::as_integer) { state.settings.open_key = v as u32; }
        if let Some(v) = set.get("debug_hotkey_label").and_then(Value::as_str) { state.settings.debug_hotkey_label = v.to_string(); }
        if let Some(v) = set.get("preview_while_browsing").and_then(Value::as_bool) { state.settings.preview_while_browsing = v; }
        if let Some(v) = set.get("auto_apply_on_enter").and_then(Value::as_bool) { state.settings.auto_apply_on_enter = v; }
        if let Some(v) = set.get("free_mode").and_then(Value::as_bool) { state.settings.free_mode = v; }
        if let Some(v) = set.get("preview_camera").and_then(Value::as_bool) { state.settings.preview_camera = v; }
        if let Some(v) = set.get("force_outfit").and_then(Value::as_bool) { state.settings.force_outfit = v; }
        if let Some(v) = set.get("dress_animation").and_then(Value::as_bool) { state.settings.dress_animation = v; }
        if let Some(v) = set.get("share_backend_url").and_then(Value::as_str) { if !v.trim().is_empty() { state.settings.share_backend_url = v.to_string(); } }
        if let Some(v) = set.get("save_item_photos").and_then(Value::as_bool) { state.settings.save_item_photos = v; }
    }

    let read_f32_map = |t: Option<&toml::map::Map<String, Value>>| -> BTreeMap<String, f32> {
        let mut out = BTreeMap::new();
        if let Some(m) = t {
            for (k, v) in m {
                if let Some(f) = v.as_float().or_else(|| v.as_integer().map(|i| i as f64)) {
                    out.insert(k.clone(), f as f32);
                }
            }
        }
        out
    };

    if let Some(profs) = tbl.get("profiles").and_then(Value::as_table) {
        for (key, pv) in profs {
            if let Some(pt) = pv.as_table() {
                let mut prof = CharacterProfile::default();
                if let Some(h) = pt.get("height_pct").and_then(Value::as_float) {
                    prof.height_pct = (h as f32).clamp(100.0, 125.0);
                }
                if let Some(eq) = pt.get("equipped").and_then(Value::as_table) {
                    for (ck, cv) in eq {
                        if let (Ok(cat), Some(id)) = (ck.parse::<u16>(), cv.as_integer()) {
                            prof.equipped.insert(cat, id as u32);
                        }
                    }
                }
                if let Some(arr) = pt.get("layered_items").and_then(Value::as_array) {
                    prof.layered_items = arr.iter().filter_map(Value::as_integer).map(|v| v as u32).collect();
                }
                prof.body_sliders = read_f32_map(pt.get("body_sliders").and_then(Value::as_table));
                prof.body_base = read_f32_map(pt.get("body_base").and_then(Value::as_table));
                prof.face_sliders = read_f32_map(pt.get("face_sliders").and_then(Value::as_table));
                prof.fit_sliders = read_f32_map(pt.get("fit_sliders").and_then(Value::as_table));
                if let Some(st_tbl) = pt.get("player_stats").and_then(Value::as_table) {
                    for (sk, sv) in st_tbl {
                        if let Some(iv) = sv.as_integer() {
                            prof.player_stats.insert(sk.clone(), iv as i32);
                        }
                    }
                }

                if let Some(arr) = pt.get("custom_outfits").and_then(Value::as_array) {
                    for ov in arr {
                        if let Some(ot) = ov.as_table() {
                            prof.custom_outfits.push(CustomOutfit {
                                id: ot.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                                name: ot.get("name").and_then(Value::as_str).unwrap_or("Outfit").to_string(),
                                created_ts: ot.get("created_ts").and_then(Value::as_integer).unwrap_or(0) as u64,
                                items: ot
                                    .get("items")
                                    .and_then(Value::as_array)
                                    .map(|a| a.iter().filter_map(Value::as_integer).map(|v| v as u32).collect())
                                    .unwrap_or_default(),
                            });
                        }
                    }
                }

                if let Some(arr) = pt.get("saved_appearances").and_then(Value::as_array) {
                    for sv in arr {
                        if let Some(st) = sv.as_table() {
                            let mut equipped = BTreeMap::new();
                            if let Some(eq) = st.get("equipped").and_then(Value::as_table) {
                                for (ck, cv) in eq {
                                    if let (Ok(cat), Some(id)) = (ck.parse::<u16>(), cv.as_integer()) {
                                        equipped.insert(cat, id as u32);
                                    }
                                }
                            }
                            let layered_items: BTreeSet<u32> = st
                                .get("layered_items")
                                .and_then(Value::as_array)
                                .map(|a| a.iter().filter_map(Value::as_integer).map(|v| v as u32).collect())
                                .unwrap_or_default();
                            prof.saved_appearances.push(SavedAppearance {
                                id: st.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                                name: st.get("name").and_then(Value::as_str).unwrap_or("Saved Look").to_string(),
                                created_ts: st.get("created_ts").and_then(Value::as_integer).unwrap_or(0) as u64,
                                height_pct: st.get("height_pct").and_then(Value::as_float).unwrap_or(100.0) as f32,
                                equipped,
                                layered_items,
                                body_sliders: read_f32_map(st.get("body_sliders").and_then(Value::as_table)),
                                face_sliders: read_f32_map(st.get("face_sliders").and_then(Value::as_table)),
                                fit_sliders: read_f32_map(st.get("fit_sliders").and_then(Value::as_table)),
                            });
                        }
                    }
                }
                state.profiles.insert(key.clone(), prof);
            }
        }
    }

    if let Some(adm) = tbl.get("admin").and_then(Value::as_table) {
        if let Some(p) = adm.get("pin").and_then(Value::as_str) {
            if !p.is_empty() { state.admin.pin = Some(p.to_string()); }
        }
        if let Some(s) = adm.get("next_log_seq").and_then(Value::as_integer) {
            state.admin.next_log_seq = s.max(0) as u64;
        }
        if let Some(lim) = adm.get("slider_limits").and_then(Value::as_table) {
            if let Some(v) = lim.get("body_min_pct").and_then(Value::as_float) { state.admin.slider_limits.body_min_pct = v as f32; }
            if let Some(v) = lim.get("body_max_pct").and_then(Value::as_float) { state.admin.slider_limits.body_max_pct = v as f32; }
            if let Some(v) = lim.get("height_max_pct").and_then(Value::as_float) { state.admin.slider_limits.height_max_pct = v as f32; }
            if let Some(v) = lim.get("face_min_pct").and_then(Value::as_float) { state.admin.slider_limits.face_min_pct = v as f32; }
            if let Some(v) = lim.get("face_max_pct").and_then(Value::as_float) { state.admin.slider_limits.face_max_pct = v as f32; }
        }
        if let Some(ovs) = adm.get("item_overrides").and_then(Value::as_table) {
            for (k, v) in ovs {
                if let (Ok(id), Some(t)) = (u32::from_str_radix(k, 16), v.as_table()) {
                    let ov = ItemOverride {
                        name: t.get("name").and_then(Value::as_str).map(String::from),
                        description: t.get("description").and_then(Value::as_str).map(String::from),
                        price: t.get("price").and_then(Value::as_integer).map(|i| i as u32),
                        cat: t.get("cat").and_then(Value::as_integer).map(|i| i as u16),
                        enabled: t.get("enabled").and_then(Value::as_bool),
                        featured: t.get("featured").and_then(Value::as_bool),
                    };
                    catalog.apply_admin_override(id, &ov);
                    state.admin.item_overrides.insert(id, ov);
                }
            }
        }
        if let Some(logs) = adm.get("action_log").and_then(Value::as_array) {
            for lv in logs {
                if let Some(lt) = lv.as_table() {
                    state.admin.action_log.push(AdminLogEntry {
                        seq: lt.get("seq").and_then(Value::as_integer).unwrap_or(0) as u64,
                        timestamp: lt.get("timestamp").and_then(Value::as_integer).unwrap_or(0) as u64,
                        action: lt.get("action").and_then(Value::as_str).unwrap_or("").to_string(),
                        target: lt.get("target").and_then(Value::as_str).unwrap_or("").to_string(),
                        detail: lt.get("detail").and_then(Value::as_str).unwrap_or("").to_string(),
                    });
                }
            }
        }
        if let Some(arr) = adm.get("custom_outfits").and_then(Value::as_array) {
            for ov in arr {
                if let Some(ot) = ov.as_table() {
                    let outfit = PreMadeOutfit {
                        id: ot.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                        name: ot.get("name").and_then(Value::as_str).unwrap_or("Outfit").to_string(),
                        description: ot.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
                        gender: Gender::from_u8(ot.get("gender").and_then(Value::as_integer).unwrap_or(0) as u8),
                        price: ot.get("price").and_then(Value::as_integer).unwrap_or(500) as u32,
                        enabled: ot.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                        featured: ot.get("featured").and_then(Value::as_bool).unwrap_or(false),
                        items: ot
                            .get("items")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(Value::as_integer).map(|v| v as u32).collect())
                            .unwrap_or_default(),
                    };
                    catalog.premade_outfits.push(outfit.clone());
                    state.admin.custom_outfits.push(outfit);
                }
            }
        }
    }

    Ok(state)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub jason_controls: usize,
    pub lucia_controls: usize,
    pub jason_bases: usize,
    pub lucia_bases: usize,
}

/// Import saved bodyshape data from viseSOR settings.toml (supports both nested
/// [bodyshape.jason.controls] and legacy flat bodyctl_j_* / bodybase_j_* keys).
fn scale_visesor_control(v: f64) -> f32 {
    // viseSOR stores raw control deltas in -0.5..=1.5; bodySOR stores percentages (-100..=150).
    let pct = if v.abs() <= 2.0 { v * 100.0 } else { v };
    (pct as f32).clamp(-100.0, 150.0)
}

pub fn migrate_visesor_toml(raw_toml: &str, state: &mut BodySorState) -> Result<MigrationReport, String> {
    let tbl: toml::Table = raw_toml.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let mut rep = MigrationReport::default();

    let valid_keys: BTreeSet<&str> = BODY_CONTROLS.iter().map(|c| c.key).collect();

    if let Some(bs) = tbl.get("bodyshape").and_then(Value::as_table) {
        for (who_key, char_id) in [("jason", CharacterId::Jason), ("lucia", CharacterId::Lucia)] {
            if let Some(wt) = bs.get(who_key).and_then(Value::as_table) {
                let prof = state.profile_mut(&char_id);
                if let Some(ctls) = wt.get("controls").and_then(Value::as_table) {
                    for (k, v) in ctls {
                        if valid_keys.contains(k.as_str()) {
                            if let Some(f) = v.as_float().or_else(|| v.as_integer().map(|i| i as f64)) {
                                prof.body_sliders.insert(k.clone(), scale_visesor_control(f));
                                if who_key == "jason" { rep.jason_controls += 1; } else { rep.lucia_controls += 1; }
                            }
                        }
                    }
                }
                if let Some(bases) = wt.get("base").and_then(Value::as_table) {
                    for (k, v) in bases {
                        if let Some(f) = v.as_float().or_else(|| v.as_integer().map(|i| i as f64)) {
                            prof.body_base.insert(k.clone(), f as f32);
                            if who_key == "jason" { rep.jason_bases += 1; } else { rep.lucia_bases += 1; }
                        }
                    }
                }
            }
        }
    }

    for (k, v) in tbl {
        let f = v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
        let Some(f) = f else { continue };
        if let Some(rest) = k.strip_prefix("bodyctl_j_") {
            if valid_keys.contains(rest) {
                state.profile_mut(&CharacterId::Jason).body_sliders.insert(rest.to_string(), scale_visesor_control(f));
                rep.jason_controls += 1;
            }
        } else if let Some(rest) = k.strip_prefix("bodyctl_l_") {
            if valid_keys.contains(rest) {
                state.profile_mut(&CharacterId::Lucia).body_sliders.insert(rest.to_string(), scale_visesor_control(f));
                rep.lucia_controls += 1;
            }
        } else if let Some(rest) = k.strip_prefix("bodybase_j_") {
            state.profile_mut(&CharacterId::Jason).body_base.insert(rest.to_string(), f as f32);
            rep.jason_bases += 1;
        } else if let Some(rest) = k.strip_prefix("bodybase_l_") {
            state.profile_mut(&CharacterId::Lucia).body_base.insert(rest.to_string(), f as f32);
            rep.lucia_bases += 1;
        }
    }

    if rep.jason_controls + rep.lucia_controls + rep.jason_bases + rep.lucia_bases > 0 {
        state.migrated_from_visesor = true;
    }
    Ok(rep)
}

/// Auto-discover viseSOR / CptnTrainer settings.toml under %LOCALAPPDATA% and migrate once.
pub fn try_auto_migrate_visesor(state: &mut BodySorState) -> Option<MigrationReport> {
    if state.migrated_from_visesor {
        return None;
    }
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let candidates = [
        PathBuf::from(&local).join("viseSOR").join("viseSOR-Setting.toml"),
        PathBuf::from(&local).join("victory").join("CptnTrainer").join("viseSOR-Setting.toml"),
        PathBuf::from(&local).join("viseSOR").join("settings.toml"),
    ];
    for p in candidates {
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(rep) = migrate_visesor_toml(&raw, state) {
                if rep.jason_controls + rep.lucia_controls + rep.jason_bases + rep.lucia_bases > 0 {
                    return Some(rep);
                }
            }
        }
    }
    None
}
