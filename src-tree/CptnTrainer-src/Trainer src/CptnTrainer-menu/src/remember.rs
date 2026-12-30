//! Remember gameplay features across launches.

use crate::model::Value;
use crate::settings::{self, Settings};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Stable gameplay features that are safe to put back.
/// Excluded on purpose: noclip, freecam, freeze/pause, slow motion, recording,
/// chaos/riot/fun sandbox toys, WIP items, one-shot actions, money and stats
/// that ask for confirmation, weather scene changes, ESP mode (session-only),
/// and preferences that already persist on their own (speedometer, menu look).
pub const ALLOW: &[&str] = &[
    "player.god",
    "player.never_wanted",
    "player.invisible",
    "player.stamina",
    "player.no_ragdoll",
    "player.damage_proofs",
    "player.no_fall_damage",
    "player.unflinching",
    "player.fast_run",
    "player.focus",
    "player.long_breath",
    "player.noiseless",
    "player.regen",
    "player.super_jump",
    "player.first_person",
    "player.see_through",
    "player.super_strength",
    "player.jump_height",
    "vehicle.god",
    "vehicle.top_speed",
    "vehicle.nitro",
    "vehicle.fuel",
    "vehicle.drift",
    "vehicle.seatbelt",
    "vehicle.no_key",
    "vehicle.always_clean",
    "vehicle.lock_doors",
    "vehicle.boost",
    "vehicle.brake_power",
    "vehicle.drift_tier",
    "vehicle.steer_bias",
    "vehicle.dirt",
    "vehicle.opacity",
    "weapons.infinite_ammo",
    "weapons.no_reload",
    "weapons.anywhere",
    "weapons.dmg_mult",
    "weapons.explosive_ammo",
    "weapons.fire_ammo",
    "world.no_peds",
    "world.no_traffic",
    "world.no_police",
    "world.traffic_density",
    "world.ped_density",
    "misc.no_black_bars",
    "misc.hide_hud",
    "misc.auto_skip",
    "misc.skip_cutscenes",
    "display.no_vignette",
    "people.story_killable",
    "time.system",
    "fun.emote_wheel",
    "fun.emote_music",
    "fun.emote_party_radius",
    "fun.emote_party_max",
];

/// Features that usually fail until the player is in a vehicle.
pub const VEHICLE: &[&str] = &[
    "vehicle.god",
    "vehicle.top_speed",
    "vehicle.nitro",
    "vehicle.fuel",
    "vehicle.drift",
    "vehicle.seatbelt",
    "vehicle.no_key",
    "vehicle.always_clean",
    "vehicle.lock_doors",
    "vehicle.boost",
    "vehicle.brake_power",
    "vehicle.drift_tier",
    "vehicle.steer_bias",
    "vehicle.dirt",
    "vehicle.opacity",
];

static ENABLED: AtomicBool = AtomicBool::new(true);
static SKIP_ONCE: AtomicBool = AtomicBool::new(false);
static LOADED: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
static DIRTY_SINCE: AtomicU64 = AtomicU64::new(0);
static ROWS: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());
static TOUCHED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static REPORT: Mutex<String> = Mutex::new(String::new());

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn allowed(id: &str) -> bool {
    ALLOW.contains(&id) && !crate::pins::restore_denied(id)
}

pub fn needs_vehicle(id: &str) -> bool {
    VEHICLE.contains(&id)
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn skip_once() -> bool {
    SKIP_ONCE.load(Ordering::Relaxed)
}

pub fn loaded() -> bool {
    LOADED.load(Ordering::Relaxed)
}

pub fn cancelled() -> bool {
    CANCEL.load(Ordering::Relaxed)
}

pub fn user_changed(id: &str) -> bool {
    TOUCHED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|k| k == id)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if !on {
        CANCEL.store(true, Ordering::Relaxed);
    }
    DIRTY_SINCE.store(now_ms().max(1), Ordering::Relaxed);
}

pub fn load(saved: &Settings) {
    let on = if saved.get("remember.enabled").is_some() {
        saved.boolean("remember.enabled")
    } else {
        true
    };
    ENABLED.store(on, Ordering::Relaxed);
    let mut rows = Vec::new();
    if let Some(toml::Value::Array(items)) = saved.get("remember.features") {
        for item in items {
            let Some(table) = item.as_table() else { continue };
            let Some(id) = table.get("id").and_then(|v| v.as_str()) else { continue };
            let Some(value) = table.get("value").and_then(decode) else { continue };
            if matches!(value, Value::Bool(false)) {
                continue;
            }
            if allowed(id) {
                rows.push((id.to_owned(), value));
            }
        }
    }
    *ROWS.lock().unwrap_or_else(|e| e.into_inner()) = rows;
    let shift = shift_held();
    SKIP_ONCE.store(shift, Ordering::Relaxed);
    if shift {
        set_report("Restore skipped once because Shift was held at startup.");
    } else if !on {
        set_report("Remember features is off; saved features were not restored.");
    } else {
        set_report("Restore has not run yet.");
    }
    LOADED.store(true, Ordering::Relaxed);
}

pub fn note_shift_if_held() {
    if shift_held() && !SKIP_ONCE.swap(true, Ordering::Relaxed) {
        set_report("Restore skipped once because Shift was held when restore was about to start.");
    }
}

fn shift_held() -> bool {
    #[cfg(all(windows, not(test)))]
    {
        crate::poll::down(0x10) || crate::poll::down(0xA0) || crate::poll::down(0xA1)
    }
    #[cfg(not(all(windows, not(test))))]
    {
        false
    }
}

fn decode(v: &toml::Value) -> Option<Value> {
    match v {
        toml::Value::Boolean(b) => Some(Value::Bool(*b)),
        toml::Value::Integer(i) => (*i >= 0).then_some(Value::Index(*i as usize)),
        toml::Value::Float(f) if f.is_finite() => Some(Value::Number(*f)),
        _ => None,
    }
}

fn encode(v: &Value) -> Option<toml::Value> {
    match v {
        Value::Bool(b) => Some(toml::Value::Boolean(*b)),
        Value::Index(i) => Some(toml::Value::Integer(*i as i64)),
        Value::Number(f) if f.is_finite() => Some(toml::Value::Float(*f)),
        _ => None,
    }
}

/// Record a user change. Restore applies through the game path and does not call this.
pub fn note(id: &str, value: &Value) {
    if !enabled() || !allowed(id) || crate::pins::is_pinned(id) {
        return;
    }
    {
        let mut touched = TOUCHED.lock().unwrap_or_else(|e| e.into_inner());
        if !touched.iter().any(|k| k == id) {
            touched.push(id.to_owned());
        }
    }
    let mut rows = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(value, Value::Bool(false)) {
        let before = rows.len();
        rows.retain(|(k, _)| k != id);
        if rows.len() != before {
            DIRTY_SINCE.store(now_ms().max(1), Ordering::Relaxed);
        }
        return;
    }
    if encode(value).is_none() {
        return;
    }
    if let Some(slot) = rows.iter_mut().find(|(k, _)| k == id) {
        if slot.1 == *value {
            return;
        }
        slot.1 = value.clone();
    } else {
        rows.push((id.to_owned(), value.clone()));
    }
    DIRTY_SINCE.store(now_ms().max(1), Ordering::Relaxed);
}

pub fn saved_rows() -> Vec<(String, Value)> {
    ROWS.lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(id, value)| allowed(id) && !matches!(value, Value::Bool(false)) && !crate::pins::is_pinned(id))
        .cloned()
        .collect()
}

pub fn forget() {
    ROWS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    CANCEL.store(true, Ordering::Relaxed);
    DIRTY_SINCE.store(0, Ordering::Relaxed);
    write_now();
    set_report("Saved features were forgotten.");
}

fn write_now() {
    {
        let rows = saved_rows();
        let on = enabled();
        settings::write_through(|doc| {
            doc.set("remember.enabled", settings::boolean(on));
            let mut arr = Vec::new();
            for (id, value) in rows {
                let Some(encoded) = encode(&value) else { continue };
                let mut table = toml::map::Map::new();
                table.insert("id".into(), toml::Value::String(id));
                table.insert("value".into(), encoded);
                arr.push(toml::Value::Table(table));
            }
            doc.set("remember.features", toml::Value::Array(arr));
        });
    }
    DIRTY_SINCE.store(0, Ordering::Relaxed);
}

pub fn flush() {
    let since = DIRTY_SINCE.load(Ordering::Relaxed);
    if since != 0 && now_ms().saturating_sub(since) >= 1000 {
        write_now();
    }
}

pub fn set_report(text: impl Into<String>) {
    *REPORT.lock().unwrap_or_else(|e| e.into_inner()) = text.into();
}

pub fn debug_report_section() -> String {
    let mut out = String::new();
    out.push_str(&format!("remember features: {}\n", if enabled() { "on" } else { "off" }));
    out.push_str(&format!("shift skip this launch: {}\n", if skip_once() { "yes" } else { "no" }));
    let rows = saved_rows();
    out.push_str(&format!("saved features: {}\n", rows.len()));
    for (id, value) in &rows {
        out.push_str(&format!("  {id} = {value:?}\n"));
    }
    let report = REPORT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    out.push_str(&report);
    out.push('\n');
    out
}

pub fn should_restore() -> bool {
    loaded() && enabled() && !skip_once() && !cancelled()
}

pub fn restored_notice(n: usize) -> String {
    if n == 1 {
        "Restored 1 feature".into()
    } else {
        format!("Restored {n} features")
    }
}

#[cfg(test)]
pub fn allowed_ids() -> &'static [&'static str] {
    ALLOW
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    #[test]
    fn every_allowed_id_is_a_toggle_number_or_choice_in_the_tree() {
        let pages = crate::tree::pages();
        let mut missing = Vec::new();
        let mut bad = Vec::new();
        for id in ALLOW {
            let mut found = None;
            for page in &pages {
                if let Some(item) = page.items.iter().find(|item| item.id == *id) {
                    found = Some(&item.kind);
                    break;
                }
            }
            match found {
                None => missing.push(*id),
                Some(Kind::Toggle | Kind::Number { .. } | Kind::Choice(_)) => {}
                Some(_) => bad.push(*id),
            }
            assert!(allowed(id) || crate::pins::restore_denied(id), "{id} denied unexpectedly");
            assert!(!crate::pins::restore_denied(id), "{id} is restore-denied by pins");
        }
        assert!(missing.is_empty(), "missing from tree: {missing:?}");
        assert!(bad.is_empty(), "not toggle/number/choice: {bad:?}");
        assert!(ALLOW.len() >= 50, "coverage {}", ALLOW.len());
    }

    #[test]
    fn remember_round_trip_uses_real_save_and_load() {
        let _ = std::fs::remove_file(settings::settings_file());
        ENABLED.store(true, Ordering::Relaxed);
        CANCEL.store(false, Ordering::Relaxed);
        ROWS.lock().unwrap().clear();
        TOUCHED.lock().unwrap().clear();
        note("player.god", &Value::Bool(true));
        note("player.jump_height", &Value::Number(12.0));
        note("vehicle.drift_tier", &Value::Index(2));
        note("player.god", &Value::Bool(false));
        write_now();
        let text = std::fs::read_to_string(settings::settings_file()).expect("settings written");
        assert!(text.contains("remember.features") || text.contains("[remember]"), "{text}");
        assert!(!text.contains("player.god"), "off toggle must not be stored: {text}");
        ROWS.lock().unwrap().clear();
        let doc = settings::Settings::load();
        load(&doc);
        let rows = saved_rows();
        assert!(rows.iter().any(|(id, v)| id == "player.jump_height" && *v == Value::Number(12.0)), "{rows:?}");
        assert!(rows.iter().any(|(id, v)| id == "vehicle.drift_tier" && *v == Value::Index(2)), "{rows:?}");
        assert!(!rows.iter().any(|(id, _)| id == "player.god"), "{rows:?}");
        assert!(user_changed("player.god"));
    }

    #[test]
    fn forget_and_disable_cancel_restore() {
        CANCEL.store(false, Ordering::Relaxed);
        LOADED.store(true, Ordering::Relaxed);
        ENABLED.store(true, Ordering::Relaxed);
        SKIP_ONCE.store(false, Ordering::Relaxed);
        forget();
        assert!(cancelled());
        assert!(!should_restore());
        CANCEL.store(false, Ordering::Relaxed);
        set_enabled(false);
        assert!(cancelled());
        set_enabled(true);
    }

    #[test]
    fn restored_notice_grammar() {
        assert_eq!(restored_notice(1), "Restored 1 feature");
        assert_eq!(restored_notice(2), "Restored 2 features");
    }
}
