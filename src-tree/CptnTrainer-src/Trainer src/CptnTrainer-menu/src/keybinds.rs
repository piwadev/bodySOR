// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.
//
// viseSOR custom quick keybinds: chord parsing, conflict checks, persistence,
// safe-bind filtering, and closed-menu trigger tracking.

use crate::model::Kind;
use crate::settings::{self, Settings};
use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

pub const VK_XBUTTON1: u8 = 0x05;
pub const VK_XBUTTON2: u8 = 0x06;
pub const VK_BACK: u8 = 0x08;
pub const VK_TAB: u8 = 0x09;
pub const VK_RETURN: u8 = 0x0D;
pub const VK_SHIFT: u8 = 0x10;
pub const VK_CONTROL: u8 = 0x11;
pub const VK_MENU: u8 = 0x12;
pub const VK_ESCAPE: u8 = 0x1B;
pub const VK_SPACE: u8 = 0x20;
pub const VK_PRIOR: u8 = 0x21;
pub const VK_NEXT: u8 = 0x22;
pub const VK_END: u8 = 0x23;
pub const VK_HOME: u8 = 0x24;
pub const VK_LEFT: u8 = 0x25;
pub const VK_UP: u8 = 0x26;
pub const VK_RIGHT: u8 = 0x27;
pub const VK_DOWN: u8 = 0x28;
pub const VK_INSERT: u8 = 0x2D;
pub const VK_DELETE: u8 = 0x2E;
pub const VK_F1: u8 = 0x70;
pub const VK_F4: u8 = 0x73;
pub const VK_F7: u8 = 0x76;
pub const VK_F8: u8 = 0x77;
pub const VK_F10: u8 = 0x79;
pub const VK_F12: u8 = 0x7B;

/// A single key or mouse side button, with optional Ctrl/Shift/Alt modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyChord {
    pub vk: u8,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeyChord {
    pub const fn new(vk: u8, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self { vk, ctrl, shift, alt }
    }

    pub const fn single(vk: u8) -> Self {
        Self { vk, ctrl: false, shift: false, alt: false }
    }

    pub fn format(self) -> String {
        let mut parts = Vec::with_capacity(4);
        if self.ctrl { parts.push("Ctrl".to_owned()); }
        if self.alt { parts.push("Alt".to_owned()); }
        if self.shift { parts.push("Shift".to_owned()); }
        parts.push(vk_name(self.vk));
        parts.join("+")
    }

    /// Compact keycap label for menu rows.
    pub fn short_label(self) -> String {
        let mut out = String::new();
        if self.ctrl { out.push_str("C+"); }
        if self.alt { out.push_str("A+"); }
        if self.shift { out.push_str("S+"); }
        let k = match self.vk {
            VK_XBUTTON1 => "M4".to_owned(),
            VK_XBUTTON2 => "M5".to_owned(),
            VK_SPACE => "Spc".to_owned(),
            VK_INSERT => "Ins".to_owned(),
            VK_PRIOR => "PgU".to_owned(),
            VK_NEXT => "PgD".to_owned(),
            _ => vk_name(self.vk),
        };
        if !self.ctrl && !self.alt && !self.shift {
            k
        } else {
            out.push_str(&k);
            out
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        let s = input.trim();
        if s.is_empty() { return None; }
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key_tok: Option<&str> = None;
        for raw in s.split('+') {
            let tok = raw.trim();
            if tok.is_empty() { return None; }
            match tok.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" | "menu" => alt = true,
                _ => {
                    if key_tok.is_some() { return None; }
                    key_tok = Some(tok);
                }
            }
        }
        let vk = parse_vk(key_tok?)?;
        if !is_bindable_vk(vk) { return None; }
        Some(Self { vk, ctrl, shift, alt })
    }
}

pub fn is_bindable_vk(vk: u8) -> bool {
    match vk {
        VK_XBUTTON1 | VK_XBUTTON2 => true,
        b'0'..=b'9' | b'A'..=b'Z' => true,
        0x60..=0x6F => true,
        0x70..=0x7B => true,
        VK_SPACE | VK_PRIOR | VK_NEXT | VK_END | VK_HOME | VK_INSERT => true,
        0xBA..=0xC0 | 0xDB..=0xDE => true,
        _ => false,
    }
}

pub fn capture_vks() -> Vec<u8> {
    let mut v = Vec::with_capacity(96);
    v.push(VK_XBUTTON1);
    v.push(VK_XBUTTON2);
    v.extend(b'0'..=b'9');
    v.extend(b'A'..=b'Z');
    v.extend(0x60u8..=0x6Fu8);
    v.extend(0x70u8..=0x7Bu8);
    v.extend([VK_SPACE, VK_PRIOR, VK_NEXT, VK_END, VK_HOME, VK_INSERT]);
    v.extend(0xBAu8..=0xC0u8);
    v.extend(0xDBu8..=0xDEu8);
    v
}

pub fn vk_name(vk: u8) -> String {
    match vk {
        VK_XBUTTON1 => "Mouse4".into(),
        VK_XBUTTON2 => "Mouse5".into(),
        VK_SPACE => "Space".into(),
        VK_PRIOR => "PgUp".into(),
        VK_NEXT => "PgDn".into(),
        VK_END => "End".into(),
        VK_HOME => "Home".into(),
        VK_INSERT => "Insert".into(),
        VK_TAB => "Tab".into(),
        VK_RETURN => "Enter".into(),
        VK_BACK => "Backspace".into(),
        VK_DELETE => "Delete".into(),
        VK_ESCAPE => "Esc".into(),
        b'0'..=b'9' | b'A'..=b'Z' => (vk as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x6A => "Num*".into(),
        0x6B => "Num+".into(),
        0x6D => "Num-".into(),
        0x6E => "Num.".into(),
        0x6F => "Num/".into(),
        0x70..=0x7B => format!("F{}", vk - 0x70 + 1),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "~".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("VK_{vk:02X}"),
    }
}

fn parse_vk(tok: &str) -> Option<u8> {
    let up = tok.to_ascii_uppercase();
    if up.len() == 1 {
        let b = up.as_bytes()[0];
        if b.is_ascii_alphanumeric() { return Some(b); }
    }
    if let Some(rest) = up.strip_prefix('F')
        && let Ok(n) = rest.parse::<u8>()
        && (1..=12).contains(&n)
    {
        return Some(0x70 + n - 1);
    }
    if let Some(rest) = up.strip_prefix("NUM") {
        if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
            return Some(0x60 + (rest.as_bytes()[0] - b'0'));
        }
        return match rest {
            "*" | "MUL" => Some(0x6A),
            "+" | "ADD" => Some(0x6B),
            "-" | "SUB" => Some(0x6D),
            "." | "DEC" => Some(0x6E),
            "/" | "DIV" => Some(0x6F),
            _ => None,
        };
    }
    match up.as_str() {
        "MOUSE4" | "M4" | "XBUTTON1" => Some(VK_XBUTTON1),
        "MOUSE5" | "M5" | "XBUTTON2" => Some(VK_XBUTTON2),
        "SPACE" | "SPC" => Some(VK_SPACE),
        "PGUP" | "PAGEUP" => Some(VK_PRIOR),
        "PGDN" | "PAGEDOWN" => Some(VK_NEXT),
        "END" => Some(VK_END),
        "HOME" => Some(VK_HOME),
        "INSERT" | "INS" => Some(VK_INSERT),
        ";" => Some(0xBA),
        "=" => Some(0xBB),
        "," => Some(0xBC),
        "-" => Some(0xBD),
        "." => Some(0xBE),
        "/" => Some(0xBF),
        "~" => Some(0xC0),
        "[" => Some(0xDB),
        "\\" => Some(0xDC),
        "]" => Some(0xDD),
        "'" => Some(0xDE),
        _ => None,
    }
}

pub fn check_bindable(id: &str, kind: &Kind, confirm: bool) -> Result<(), &'static str> {
    if matches!(kind, Kind::Submenu(_)) {
        return Err("Submenus cannot be keybound — open the page and bind an option inside.");
    }
    if matches!(kind, Kind::Number { .. }) {
        return Err("Sliders cannot be keybound — only toggles, actions, and choices.");
    }
    if confirm {
        return Err("This action requires confirmation in the menu and cannot be quick-bound.");
    }
    let lower = id.to_ascii_lowercase();
    if id.starts_with("keybinds.")
        || id.starts_with("visesor.")
        || id.starts_with("go.")
        || matches!(
            id,
            "menu.search"
                | "menu.favourites"
                | "menu.favourites_clear"
                | "menu.layout_reset"
                | "settings.unload"
                | "trainer.unload"
                | "unload"
                | "settings.debug_report"
        )
        || lower.contains("unload")
        || lower.contains("reset")
        || lower.contains("clear_all")
        || lower.contains("delete")
        || lower.contains("wipe")
        || lower.contains("quit")
        || lower.contains("crash")
    {
        return Err("This system or destructive action cannot be assigned a quick keybind.");
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conflict {
    None,
    Action { existing_id: String },
    MenuKey(&'static str),
}

#[derive(Clone, Debug)]
pub struct Store {
    pub enabled: bool,
    pub notices: bool,
    pub open_key: KeyChord,
    pub binds: BTreeMap<String, KeyChord>,
    pub errors: Vec<String>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            enabled: true,
            notices: true,
            open_key: KeyChord::single(VK_F8),
            binds: BTreeMap::new(),
            errors: Vec::new(),
        }
    }
}

static STORE: OnceLock<RwLock<Store>> = OnceLock::new();

fn store() -> &'static RwLock<Store> {
    STORE.get_or_init(|| RwLock::new(load_from_settings()))
}

fn load_from_settings() -> Store {
    let doc = Settings::load();
    load_from_doc(&doc)
}

pub fn load_from_doc(doc: &Settings) -> Store {
    let mut s = Store::default();
    if doc.get("keybinds.enabled").is_some() {
        s.enabled = doc.boolean("keybinds.enabled");
    }
    if doc.get("keybinds.notices").is_some() {
        s.notices = doc.boolean("keybinds.notices");
    }
    if let Some(tbl) = doc.table("keybinds.bindings") {
        for (id, val) in tbl {
            if let Some(raw) = val.as_str() {
                if let Some(ch) = KeyChord::parse(raw) {
                    s.binds.insert(id.clone(), ch);
                } else {
                    s.errors.push(format!("Invalid saved bind for {id}: {raw}"));
                }
            }
        }
    }
    let rev = doc.integer("keybinds.open_key_rev").unwrap_or(0);
    let f8 = KeyChord::single(VK_F8);
    let f8_owner = s.binds.iter().find(|(_, b)| **b == f8).map(|(id, _)| id.clone());
    if let Some(raw) = doc.text("keybinds.open_key") {
        if let Some(ch) = KeyChord::parse(raw) {
            // Migrate old defaults once: v0.01 F4 (rev < 2) and v0.02 F7 (rev < 3) move to F8.
            // If F8 is already bound to a feature, keep the user's existing open key and note it.
            let old_default = (rev < 2 && ch == KeyChord::single(VK_F4))
                || (rev < 3 && ch == KeyChord::single(VK_F7));
            if old_default {
                if let Some(owner) = f8_owner {
                    s.open_key = ch;
                    s.errors.push(format!(
                        "Kept {} as Menu Open Key because F8 is already bound to {owner}.",
                        ch.format()
                    ));
                } else {
                    s.open_key = f8;
                }
            } else {
                s.open_key = ch;
            }
        } else {
            s.errors.push(format!("Invalid saved open_key: {raw}"));
        }
    } else if let Some(owner) = f8_owner {
        s.binds.remove(&owner);
        s.errors.push(format!(
            "Cleared F8 bind on {owner} because F8 is the Menu Open Key."
        ));
    }
    s
}

pub fn write_to_doc(doc: &mut Settings, s: &Store) {
    doc.set("keybinds.enabled", settings::boolean(s.enabled));
    doc.set("keybinds.notices", settings::boolean(s.notices));
    doc.set("keybinds.open_key", settings::text(s.open_key.format()));
    doc.set("keybinds.open_key_rev", settings::integer(3));
    let mut tbl = toml::map::Map::new();
    for (id, ch) in &s.binds {
        tbl.insert(id.clone(), settings::text(ch.format()));
    }
    doc.replace_table("keybinds.bindings", tbl);
}

fn save(s: &Store) {
    settings::write_through(|doc| write_to_doc(doc, s));
}

pub fn enabled() -> bool {
    store().read().unwrap_or_else(|e| e.into_inner()).enabled
}

pub fn set_enabled(on: bool) {
    let mut g = store().write().unwrap_or_else(|e| e.into_inner());
    g.enabled = on;
    let copy = g.clone();
    drop(g);
    save(&copy);
}

pub fn notices_on() -> bool {
    store().read().unwrap_or_else(|e| e.into_inner()).notices
}

pub fn set_notices(on: bool) {
    let mut g = store().write().unwrap_or_else(|e| e.into_inner());
    g.notices = on;
    let copy = g.clone();
    drop(g);
    save(&copy);
}

pub fn open_key() -> KeyChord {
    store().read().unwrap_or_else(|e| e.into_inner()).open_key
}

pub fn open_key_label() -> String {
    open_key().format()
}

/// Default F7 is delivered by the menu key table. Any other open key is
/// delivered only by the keybind runner, so one press toggles once.
pub fn open_key_handled_by_runner() -> bool {
    open_key() != KeyChord::single(VK_F8)
}

/// The custom open key's virtual key, if the open key is not the default F7.
pub fn custom_open_vk() -> Option<u8> {
    open_key_handled_by_runner().then(|| open_key().vk)
}

pub fn set_open_key(chord: KeyChord) {
    let mut g = store().write().unwrap_or_else(|e| e.into_inner());
    g.binds.retain(|_, &mut c| c != chord);
    g.open_key = chord;
    let copy = g.clone();
    drop(g);
    save(&copy);
}

pub fn reset_open_key() {
    set_open_key(KeyChord::single(VK_F8));
}

pub fn get(id: &str) -> Option<KeyChord> {
    store().read().unwrap_or_else(|e| e.into_inner()).binds.get(id).copied()
}

pub fn short_label_for(id: &str) -> Option<String> {
    get(id).map(KeyChord::short_label)
}

pub fn label_for(id: &str) -> Option<String> {
    get(id).map(KeyChord::format)
}

pub fn all_binds() -> Vec<(String, KeyChord)> {
    store()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .binds
        .iter()
        .map(|(k, &v)| (k.clone(), v))
        .collect()
}

pub fn reserved_builtin(chord: KeyChord) -> Option<&'static str> {
    if chord == KeyChord::new(b'F', true, false, false) {
        return Some("Menu Search (Ctrl+F)");
    }
    if chord == KeyChord::new(VK_F10, true, true, false) {
        return Some("Save Debug Report (Ctrl+Shift+F10)");
    }
    if chord == KeyChord::single(VK_F1) {
        return Some("Settings Overlay (F1)");
    }
    if chord == KeyChord::single(0x75) {
        return Some("Preset Chord Modifier (F6 + 1/2/3)");
    }
    if chord == KeyChord::single(b'Y') {
        return Some("Emote Sync (Y)");
    }
    if chord == KeyChord::single(b'Z') {
        return Some("Emote Wheel (Z)");
    }
    None
}

pub fn check_conflict(chord: KeyChord, target_id: &str, is_open_key: bool) -> Conflict {
    if let Some(what) = reserved_builtin(chord) {
        return Conflict::MenuKey(what);
    }
    let g = store().read().unwrap_or_else(|e| e.into_inner());
    if !is_open_key && chord == g.open_key {
        return Conflict::MenuKey("Menu Open Key");
    }
    for (id, &c) in &g.binds {
        if c == chord && (is_open_key || id != target_id) {
            return Conflict::Action { existing_id: id.clone() };
        }
    }
    Conflict::None
}

pub fn assign(id: &str, chord: KeyChord, _replace: bool) -> Result<(), Conflict> {
    let mut g = store().write().unwrap_or_else(|e| e.into_inner());
    if chord == g.open_key {
        return Err(Conflict::MenuKey("Menu Open Key"));
    }
    if let Some(what) = reserved_builtin(chord) {
        return Err(Conflict::MenuKey(what));
    }
    for (existing, &c) in &g.binds {
        if c == chord && existing != id {
            return Err(Conflict::Action { existing_id: existing.clone() });
        }
    }
    g.binds.insert(id.to_owned(), chord);
    let copy = g.clone();
    drop(g);
    save(&copy);
    Ok(())
}

pub fn remove(id: &str) -> bool {
    let mut g = store().write().unwrap_or_else(|e| e.into_inner());
    let removed = g.binds.remove(id).is_some();
    if removed {
        let copy = g.clone();
        drop(g);
        save(&copy);
    }
    removed
}

pub fn clear_all() -> usize {
    let mut g = store().write().unwrap_or_else(|e| e.into_inner());
    let n = g.binds.len();
    g.binds.clear();
    let copy = g.clone();
    drop(g);
    save(&copy);
    n
}

pub fn record_error(msg: impl Into<String>) {
    let mut g = store().write().unwrap_or_else(|e| e.into_inner());
    if g.errors.len() >= 20 { g.errors.remove(0); }
    g.errors.push(msg.into());
}

pub fn recent_errors() -> Vec<String> {
    store().read().unwrap_or_else(|e| e.into_inner()).errors.clone()
}

pub fn debug_report_section() -> String {
    let g = store().read().unwrap_or_else(|e| e.into_inner());
    let mut out = String::new();
    out.push_str(&format!("Enabled: {} | Notices: {} | Open key: {}\n", g.enabled, g.notices, g.open_key.format()));
    if g.binds.is_empty() {
        out.push_str("Bindings: (none)\n");
    } else {
        out.push_str(&format!("Bindings ({}):\n", g.binds.len()));
        for (id, ch) in &g.binds {
            out.push_str(&format!("  {id} = {}\n", ch.format()));
        }
    }
    if !g.errors.is_empty() {
        out.push_str("Bind errors:\n");
        for e in &g.errors {
            out.push_str(&format!("  - {e}\n"));
        }
    }
    out
}

#[cfg(test)]
pub fn reset_for_tests() {
    *store().write().unwrap_or_else(|e| e.into_inner()) = Store::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn parses_and_formats_chords_including_modifiers_and_mouse_side_buttons() {
        let cases = [
            ("F5", KeyChord::single(0x74), "F5"),
            ("Ctrl+G", KeyChord::new(b'G', true, false, false), "Ctrl+G"),
            ("ctrl + shift + f9", KeyChord::new(0x78, true, true, false), "Ctrl+Shift+F9"),
            ("Alt+Mouse4", KeyChord::new(VK_XBUTTON1, false, false, true), "Alt+Mouse4"),
            ("Mouse5", KeyChord::single(VK_XBUTTON2), "Mouse5"),
            ("Num5", KeyChord::single(0x65), "Num5"),
        ];
        for (raw, expected, canonical) in cases {
            let parsed = KeyChord::parse(raw).expect(raw);
            assert_eq!(parsed, expected);
            assert_eq!(parsed.format(), canonical);
            assert_eq!(KeyChord::parse(&parsed.format()), Some(expected));
        }
        assert_eq!(KeyChord::parse("Ctrl"), None);
        assert_eq!(KeyChord::parse("Esc"), None);
        assert_eq!(KeyChord::parse("Enter"), None);
        assert_eq!(KeyChord::parse(""), None);
    }

    #[test]
    fn rejects_destructive_submenu_slider_and_confirm_items() {
        assert!(check_bindable("player.god_mode", &Kind::Toggle, false).is_ok());
        assert!(check_bindable("player.heal", &Kind::Action, false).is_ok());
        assert!(check_bindable("world.gravity", &Kind::Choice(&["Normal", "Moon"]), false).is_ok());
        assert!(check_bindable("player.abilities", &Kind::Submenu(1), false).is_err());
        assert!(check_bindable("player.speed", &Kind::Number { min: 0.0, max: 10.0, step: 1.0, decimals: 0, suffix: "" }, false).is_err());
        assert!(check_bindable("player.cash", &Kind::Action, true).is_err());
        assert!(check_bindable("settings.unload", &Kind::Action, false).is_err());
        assert!(check_bindable("visesor.reset", &Kind::Action, false).is_err());
        assert!(check_bindable("menu.favourites_clear", &Kind::Action, false).is_err());
    }

    #[test]
    fn detects_conflicts_and_replaces_when_confirmed() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_tests();
        let g = KeyChord::new(b'G', true, false, false);
        assert_eq!(assign("player.god_mode", g, false), Ok(()));
        assert_eq!(check_conflict(g, "player.noclip", false), Conflict::Action { existing_id: "player.god_mode".into() });
        assert_eq!(assign("player.noclip", g, false), Err(Conflict::Action { existing_id: "player.god_mode".into() }));
        // Conflicts are strictly refused; user must clear the existing bind first.
        assert_eq!(assign("player.noclip", g, true), Err(Conflict::Action { existing_id: "player.god_mode".into() }));
        assert_eq!(get("player.god_mode"), Some(g));
        assert!(remove("player.god_mode"));
        assert_eq!(assign("player.noclip", g, false), Ok(()));
        assert_eq!(get("player.noclip"), Some(g));
        assert_eq!(check_conflict(KeyChord::single(VK_F8), "player.heal", false), Conflict::MenuKey("Menu Open Key"));
        assert_eq!(check_conflict(KeyChord::single(0x75), "player.heal", false), Conflict::MenuKey("Preset Chord Modifier (F6 + 1/2/3)"));
        assert_eq!(check_conflict(KeyChord::single(b'Y'), "player.heal", false), Conflict::MenuKey("Emote Sync (Y)"));
        assert_eq!(check_conflict(KeyChord::single(b'Z'), "player.heal", false), Conflict::MenuKey("Emote Wheel (Z)"));
        assert_eq!(check_conflict(KeyChord::single(VK_F1), "player.heal", false), Conflict::MenuKey("Settings Overlay (F1)"));
        // With a modifier (e.g. Ctrl+Y) it does not collide with bare Y
        assert_eq!(check_conflict(KeyChord::new(b'Y', true, false, false), "player.heal", false), Conflict::None);
    }

    #[test]
    fn open_key_has_exactly_one_path() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_tests();
        assert!(!open_key_handled_by_runner(), "default F8 is handled by the key table");
        assert!(crate::input::KEYS.iter().any(|&(vk, input)| vk == crate::input::VK_F8 && input == crate::model::Input::Toggle));
        assert_eq!(crate::input::KEYS.iter().filter(|&&(_, input)| input == crate::model::Input::Toggle).count(), 1);
        set_open_key(KeyChord::single(VK_F7));
        assert!(open_key_handled_by_runner(), "a custom open key is handled by the runner");
        set_open_key(KeyChord::single(VK_F8));
        assert!(!open_key_handled_by_runner());
    }

    #[test]
    #[test]
    fn f8_migration_keeps_custom_keys_and_defaults_to_f8() {
        // Nothing saved: the default open key is F8.
        let empty = Settings::empty();
        assert_eq!(load_from_doc(&empty).open_key, KeyChord::single(VK_F8));

        // A custom key from v0.02 stays custom.
        let mut custom = Settings::empty();
        custom.set("keybinds.open_key", settings::text("F6"));
        custom.set("keybinds.open_key_rev", settings::integer(2));
        assert_eq!(load_from_doc(&custom).open_key, KeyChord::single(0x75));

        // Once migrated (rev 3), choosing F7 again is respected.
        let mut again = Settings::empty();
        again.set("keybinds.open_key", settings::text("F7"));
        again.set("keybinds.open_key_rev", settings::integer(3));
        assert_eq!(load_from_doc(&again).open_key, KeyChord::single(VK_F7));
    }

    fn old_defaults_migrate_to_f8_once_and_respect_conflicts() {
        let mut doc = Settings::empty();
        doc.set("keybinds.open_key", settings::text("F4"));
        assert_eq!(load_from_doc(&doc).open_key, KeyChord::single(VK_F8));

        let mut doc2 = Settings::empty();
        doc2.set("keybinds.open_key", settings::text("F7"));
        doc2.set("keybinds.open_key_rev", settings::integer(2));
        assert_eq!(load_from_doc(&doc2).open_key, KeyChord::single(VK_F8));

        let mut doc_c = Settings::empty();
        doc_c.set("keybinds.open_key", settings::text("Insert"));
        doc_c.set("keybinds.open_key_rev", settings::integer(2));
        assert_eq!(load_from_doc(&doc_c).open_key, KeyChord::single(VK_INSERT));

        let mut doc3 = Settings::empty();
        doc3.set("keybinds.open_key", settings::text("F7"));
        doc3.set("keybinds.open_key_rev", settings::integer(3));
        assert_eq!(load_from_doc(&doc3).open_key, KeyChord::single(VK_F7));

        let mut doc_conf = Settings::empty();
        doc_conf.set("keybinds.open_key", settings::text("F7"));
        doc_conf.set("keybinds.open_key_rev", settings::integer(2));
        let mut tbl = toml::map::Map::new();
        tbl.insert("player.god".into(), settings::text("F8"));
        doc_conf.replace_table("keybinds.bindings", tbl);
        let kept = load_from_doc(&doc_conf);
        assert_eq!(kept.open_key, KeyChord::single(VK_F7));
        assert!(kept.errors.iter().any(|e| e.contains("F8") && e.contains("player.god")));
    }

    fn persists_round_trip_in_settings_toml() {
        let mut s = Store::default();
        s.enabled = false;
        s.notices = false;
        s.open_key = KeyChord::single(0x77);
        s.binds.insert("player.god_mode".into(), KeyChord::new(b'G', true, false, false));
        s.binds.insert("vehicle.repair".into(), KeyChord::single(VK_XBUTTON1));
        let mut doc = Settings::empty();
        write_to_doc(&mut doc, &s);
        let serialized = doc.serialize();
        let reloaded = Settings::parse_toml(&serialized);
        let out = load_from_doc(&reloaded);
        assert!(!out.enabled);
        assert!(!out.notices);
        assert_eq!(out.open_key, KeyChord::single(0x77));
        assert_eq!(out.binds.get("player.god_mode"), Some(&KeyChord::new(b'G', true, false, false)));
        assert_eq!(out.binds.get("vehicle.repair"), Some(&KeyChord::single(VK_XBUTTON1)));
    }

    #[test]
    fn triggers_toggle_action_and_choice_through_menu_backend_path() {
        use crate::model::{Backend, Id, Item, Kind, Menu, Page, Value};
        use std::collections::HashMap;

        struct Mock {
            vals: HashMap<Id, Value>,
            actions: usize,
        }
        impl Backend for Mock {
            fn value(&self, id: Id) -> Value {
                self.vals.get(id).copied().unwrap_or(Value::Bool(false))
            }
            fn set(&mut self, id: Id, v: Value) -> Result<Option<String>, String> {
                if id == "player.heal" {
                    self.actions += 1;
                    return Ok(Some("Healed!".into()));
                }
                self.vals.insert(id, v);
                Ok(None)
            }
            fn available(&self, _id: Id) -> Result<(), String> { Ok(()) }
        }

        let pages = vec![
            Page { title: "Main", items: vec![Item::new("cat.p", "Player", "", Kind::Submenu(1))] },
            Page {
                title: "Player",
                items: vec![
                    Item::new("player.god_mode", "God mode", "", Kind::Toggle),
                    Item::new("player.heal", "Heal and armour", "", Kind::Action),
                    Item::new("world.gravity", "World gravity", "", Kind::Choice(&["Normal", "Moon", "Zero"])),
                ],
            },
        ];
        let mut menu = Menu::new(pages, 10);
        let mut backend = Mock { vals: HashMap::new(), actions: 0 };
        backend.vals.insert("world.gravity", Value::Index(0));

        // Toggle flips false -> true -> false
        assert_eq!(menu.trigger_by_id("player.god_mode", &mut backend), Ok("God mode ON".into()));
        assert_eq!(backend.value("player.god_mode"), Value::Bool(true));
        assert_eq!(menu.trigger_by_id("player.god_mode", &mut backend), Ok("God mode OFF".into()));
        assert_eq!(backend.value("player.god_mode"), Value::Bool(false));

        // One-shot action fires
        assert_eq!(menu.trigger_by_id("player.heal", &mut backend), Ok("Healed!".into()));
        assert_eq!(backend.actions, 1);

        // Choice cycles Normal -> Moon -> Zero -> Normal
        assert_eq!(menu.trigger_by_id("world.gravity", &mut backend), Ok("World gravity: Moon".into()));
        assert_eq!(menu.trigger_by_id("world.gravity", &mut backend), Ok("World gravity: Zero".into()));
        assert_eq!(menu.trigger_by_id("world.gravity", &mut backend), Ok("World gravity: Normal".into()));
    }
}

#[cfg(test)]
mod persist_round_trip {
    use super::*;

    #[test]
    fn keybinds_survive_real_save_and_load() {
        let _ = std::fs::remove_file(crate::settings::settings_file());
        set_enabled(false);
        set_notices(false);
        let doc = crate::settings::Settings::load();
        assert_eq!(doc.get("keybinds.enabled").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(doc.get("keybinds.notices").and_then(|v| v.as_bool()), Some(false));
        let loaded = load_from_settings();
        assert!(!loaded.enabled);
        assert!(!loaded.notices);
        set_enabled(true);
        set_notices(true);
    }
}
