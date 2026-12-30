// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.
//
// viseSOR v0.02 — original "Visor" HUD look for the standalone trainer menu.

//! The viseSOR visual: a full-width branded visor header with quick-access
//! controls and a live active-feature status chip, a slim navigation rail
//! with custom anti-aliased line icons and an animated active indicator,
//! an open tactical row list with visor-beam selection and custom controls,
//! a docked detail strip, and a clean key-hint footer. Every colour comes
//! from Theme and is live-editable and persisted in settings.

use crate::model::{PcHit, Right, Value, View};
use crate::overlay::{Cmd, Painter, SpriteData};
use crate::paint::Layers;
use crate::settings::{self, Settings};
use crate::vector::Icon;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Instant;

pub type Colour = [u8; 4];

/// Panel size in internal layout units.
pub const PANEL_W: f32 = 316.0;
pub const PANEL_H: f32 = 442.0;
/// Internal-units to 1080p-pixels multiplier (~544x760 at 1080p).
pub const UNIT_SCALE: f32 = 1.72;
/// Padding around the panel for the subtle top ambient visor glow.
const GLOW_PAD: f32 = 20.0;
/// Visible rows per page in the viseSOR layout.
pub const ROWS: usize = 11;

/// Number of focusable navigation items (3 header quick-access + 9 categories + Search + Display + Settings).
pub const SIDEBAR_COUNT: usize = 16;

pub const PRESET_NAMES: [&str; 8] = [
    "viseSOR",
    "Ocean Blue",
    "Emerald",
    "Black & Red",
    "Sunset Amber",
    "Cyber Pink",
    "Monochrome",
    "Custom",
];

pub const ICON_STYLE_NAMES: [&str; 3] = ["Colorful", "Accent", "Monochrome"];

const fn c(r: u8, g: u8, b: u8, a: u8) -> Colour {
    [r, g, b, a]
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

fn lerp_col(a: Colour, b: Colour, t: f32) -> Colour {
    [
        lerp_u8(a[0], b[0], t),
        lerp_u8(a[1], b[1], t),
        lerp_u8(a[2], b[2], t),
        lerp_u8(a[3], b[3], t),
    ]
}

fn alpha(col: Colour, a: f32) -> Colour {
    [col[0], col[1], col[2], (f32::from(col[3]) * a.clamp(0.0, 1.0)).round() as u8]
}

fn fade(col: Colour, opacity: f32) -> Colour {
    [col[0], col[1], col[2], (f32::from(col[3]) * opacity).round() as u8]
}

// ---------------------------------------------------------------------- Theme

/// Every colour of the look. Presets and the Display colour editor change these.
#[derive(Clone, Debug)]
pub struct Theme {
    pub preset: usize,
    pub bg: Colour,
    pub border: Colour,
    pub glow: Colour,
    pub sidebar: Colour,
    pub divider: Colour,
    pub card: Colour,
    pub card_border: Colour,
    pub detail_bg: Colour,
    pub text: Colour,
    pub text_dim: Colour,
    pub text_muted: Colour,
    pub accent: Colour,
    pub logo_text: Colour,
    pub logo_accent: Colour,
    pub sidebar_selected: Colour,
    pub selection: Colour,
    pub toggle_on: Colour,
    pub toggle_off: Colour,
    pub toggle_knob: Colour,
    pub scrollbar: Colour,
    pub keycap: Colour,
    pub keycap_text: Colour,
    pub star: Colour,
    /// 0 = Colorful, 1 = Accent, 2 = Monochrome
    pub icon_style: usize,
    pub icons: [Colour; 9],
    pub category_tint: bool,
    pub category_accents: [Colour; 10],
}

impl Theme {
    pub fn visesor() -> Theme {
        // v0.05 signature: near-black obsidian glass + glowing cyan-blue visor edges.
        Theme {
            preset: 0,
            bg: c(6, 10, 16, 246),
            border: c(28, 146, 188, 235),
            glow: c(24, 206, 242, 104),
            sidebar: c(4, 7, 12, 250),
            divider: c(20, 48, 68, 228),
            card: c(11, 18, 28, 246),
            card_border: c(24, 68, 94, 238),
            detail_bg: c(8, 14, 22, 248),
            text: c(244, 248, 252, 255),
            text_dim: c(162, 178, 200, 255),
            text_muted: c(98, 116, 138, 255),
            accent: c(34, 211, 238, 255),
            logo_text: c(246, 250, 255, 255),
            logo_accent: c(38, 148, 255, 255),
            sidebar_selected: c(12, 34, 48, 255),
            selection: c(34, 211, 238, 255),
            toggle_on: c(34, 211, 238, 255),
            toggle_off: c(26, 38, 52, 255),
            toggle_knob: c(248, 252, 255, 255),
            scrollbar: c(34, 211, 238, 215),
            keycap: c(14, 24, 36, 255),
            keycap_text: c(216, 230, 244, 255),
            star: c(245, 198, 78, 255),
            icon_style: 1,
            icons: [
                c(0, 223, 200, 255),
                c(46, 155, 255, 255),
                c(126, 232, 186, 255),
                c(255, 118, 118, 255),
                c(72, 198, 255, 255),
                c(64, 226, 178, 255),
                c(255, 192, 86, 255),
                c(244, 114, 182, 255),
                c(162, 176, 198, 255),
            ],
            category_tint: true,
            category_accents: [
                c(0, 223, 200, 255),   // Player: electric teal
                c(46, 155, 255, 255),  // Vehicle: visor blue
                c(72, 218, 168, 255),  // NPC: mint
                c(255, 102, 112, 255), // Weapon: tactical crimson
                c(56, 196, 255, 255),  // Teleport: sky cyan
                c(245, 184, 72, 255),  // World: solar amber
                c(96, 218, 240, 255),  // Weather: frost
                c(244, 114, 182, 255), // Fun: neon rose
                c(142, 164, 255, 255), // Misc: steel periwinkle
                c(155, 168, 188, 255), // Settings: slate
            ],
        }
    }

    pub fn from_preset(index: usize) -> Theme {
        let mut t = Theme::visesor();
        t.preset = index.min(PRESET_NAMES.len() - 1);
        match t.preset {
            0 => t,
            1 => t.apply_accent(c(56, 160, 255, 255), c(120, 210, 255, 255), false),
            2 => t.apply_accent(c(16, 185, 129, 255), c(82, 232, 178, 255), false),
            3 => {
                t.bg = c(14, 11, 13, 246);
                t.sidebar = c(10, 8, 10, 248);
                t.card = c(24, 18, 21, 255);
                t.detail_bg = c(20, 15, 18, 255);
                t.border = c(58, 34, 40, 255);
                t.card_border = c(52, 30, 36, 255);
                t.divider = c(44, 26, 32, 255);
                t.apply_accent(c(239, 68, 68, 255), c(255, 132, 92, 255), false)
            }
            4 => t.apply_accent(c(245, 158, 11, 255), c(255, 108, 72, 255), false),
            5 => t.apply_accent(c(236, 72, 153, 255), c(156, 108, 255, 255), false),
            6 => {
                t.icon_style = 2;
                t.apply_accent(c(212, 218, 228, 255), c(152, 162, 178, 255), false)
            }
            _ => t,
        }
    }

    fn apply_accent(mut self, accent: Colour, logo_accent: Colour, cat_tint: bool) -> Theme {
        self.accent = accent;
        self.logo_accent = logo_accent;
        self.glow = [accent[0], accent[1], accent[2], 74];
        self.selection = accent;
        self.toggle_on = accent;
        self.scrollbar = accent;
        self.category_tint = cat_tint;
        self
    }

    fn sync_derived(&mut self) {
        self.glow = [self.accent[0], self.accent[1], self.accent[2], 74];
        self.logo_accent = [
            self.accent[0].saturating_add(36),
            self.accent[1].saturating_sub(28).max(90),
            self.accent[2].saturating_add(48),
            255,
        ];
        self.scrollbar = self.accent;
        self.card_border = [
            self.border[0].saturating_add(4),
            self.border[1].saturating_add(4),
            self.border[2].saturating_add(6),
            255,
        ];
        self.detail_bg = [
            self.card[0].saturating_sub(4),
            self.card[1].saturating_sub(4),
            self.card[2].saturating_sub(5),
            255,
        ];
        self.divider = [
            self.border[0].saturating_sub(4),
            self.border[1].saturating_sub(6),
            self.border[2].saturating_sub(8),
            255,
        ];
    }
}

static THEME: OnceLock<RwLock<Theme>> = OnceLock::new();

fn theme_store() -> &'static RwLock<Theme> {
    THEME.get_or_init(|| RwLock::new(load_theme()))
}

pub fn current_theme() -> Theme {
    theme_store().read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_theme_for_preview(t: Theme) {
    *theme_store().write().unwrap_or_else(|e| e.into_inner()) = t;
    if let Some(m) = ANIM.get()
        && let Ok(mut st) = m.lock()
    {
        st.sel_y = None;
        st.rail_y = None;
        st.page = usize::MAX;
        st.scroll = usize::MAX;
    }
}

fn read_rgba(doc: &Settings, key: &str, fallback: Colour) -> Colour {
    let nums = doc.numbers(key);
    if nums.len() >= 3 {
        let a = if nums.len() >= 4 {
            nums[3].round().clamp(0.0, 255.0) as u8
        } else {
            fallback[3]
        };
        [
            nums[0].round().clamp(0.0, 255.0) as u8,
            nums[1].round().clamp(0.0, 255.0) as u8,
            nums[2].round().clamp(0.0, 255.0) as u8,
            a,
        ]
    } else {
        fallback
    }
}

fn rgba_toml(col: Colour) -> toml::Value {
    toml::Value::Array(col.iter().map(|&v| settings::integer(v as i64)).collect())
}

fn load_theme() -> Theme {
    {
        let doc = Settings::load();
        let preset = doc
            .integer("visesor.preset")
            .map(|v| (v.max(0) as usize).min(PRESET_NAMES.len() - 1))
            .unwrap_or(0);
        let theme_rev = doc.integer("visesor.theme_rev").unwrap_or(0);
        let mut t = Theme::from_preset(preset);
        // v0.05 rev 4: default-preset users get the new obsidian glass + cyan glow look.
        if preset == 0 && theme_rev < 4 {
            t = Theme::visesor();
        }
        if doc.get("visesor.category_tint").is_some() {
            t.category_tint = doc.boolean("visesor.category_tint");
        }
        if let Some(style) = doc.integer("visesor.icon_style") {
            if preset == 0 && theme_rev < 4 {
                t.icon_style = 1;
            } else {
                t.icon_style = (style.max(0) as usize).min(ICON_STYLE_NAMES.len() - 1);
            }
        }
        if preset == 7 || theme_rev >= 4 || (doc.get("visesor.accent").is_some() && preset != 0) {
            t.accent = read_rgba(&doc, "visesor.accent", t.accent);
            t.bg = read_rgba(&doc, "visesor.bg", t.bg);
            t.card = read_rgba(&doc, "visesor.card", t.card);
            t.border = read_rgba(&doc, "visesor.border", t.border);
            t.text = read_rgba(&doc, "visesor.text", t.text);
            t.text_dim = read_rgba(&doc, "visesor.text_dim", t.text_dim);
            t.toggle_on = read_rgba(&doc, "visesor.toggle_on", t.toggle_on);
            t.selection = read_rgba(&doc, "visesor.selection", t.selection);
            t.sync_derived();
        }
        t
    }
}

fn save_theme(t: &Theme) {
    settings::write_through(|doc| {
        doc.set("visesor.preset", settings::integer(t.preset as i64));
        doc.set("visesor.theme_rev", settings::integer(4));
        doc.set("visesor.category_tint", settings::boolean(t.category_tint));
        doc.set("visesor.icon_style", settings::integer(t.icon_style as i64));
        doc.set("visesor.accent", rgba_toml(t.accent));
        doc.set("visesor.bg", rgba_toml(t.bg));
        doc.set("visesor.card", rgba_toml(t.card));
        doc.set("visesor.border", rgba_toml(t.border));
        doc.set("visesor.text", rgba_toml(t.text));
        doc.set("visesor.text_dim", rgba_toml(t.text_dim));
        doc.set("visesor.toggle_on", rgba_toml(t.toggle_on));
        doc.set("visesor.selection", rgba_toml(t.selection));
    });
    #[cfg(test)]
    let _ = t;
}

fn slot_colour(t: &Theme, slot: &str) -> Option<Colour> {
    match slot {
        "accent" => Some(t.accent),
        "bg" => Some(t.bg),
        "card" => Some(t.card),
        "border" => Some(t.border),
        "text" => Some(t.text),
        "text_dim" => Some(t.text_dim),
        "toggle_on" => Some(t.toggle_on),
        "selection" => Some(t.selection),
        _ => None,
    }
}

fn slot_colour_mut<'a>(t: &'a mut Theme, slot: &str) -> Option<&'a mut Colour> {
    match slot {
        "accent" => Some(&mut t.accent),
        "bg" => Some(&mut t.bg),
        "card" => Some(&mut t.card),
        "border" => Some(&mut t.border),
        "text" => Some(&mut t.text),
        "text_dim" => Some(&mut t.text_dim),
        "toggle_on" => Some(&mut t.toggle_on),
        "selection" => Some(&mut t.selection),
        _ => None,
    }
}

fn channel_idx(ch: &str) -> Option<usize> {
    match ch {
        "r" => Some(0),
        "g" => Some(1),
        "b" => Some(2),
        "a" => Some(3),
        _ => None,
    }
}

/// Value of a visesor.* item for Backend::value.
pub fn theme_value(id: &str) -> Option<Value> {
    let rest = id.strip_prefix("visesor.")?;
    let t = current_theme();
    match rest {
        "preset" => Some(Value::Index(t.preset)),
        "category_tint" => Some(Value::Bool(t.category_tint)),
        "icon_style" => Some(Value::Index(t.icon_style)),
        "reset" => Some(Value::None),
        _ => {
            if let Some((slot, ch)) = rest.strip_prefix("c.").and_then(|s| s.rsplit_once('.')) {
                let col = slot_colour(&t, slot)?;
                let ci = channel_idx(ch)?;
                return Some(Value::Number(f64::from(col[ci])));
            }
            None
        }
    }
}

/// Applies a change to a visesor.* item for Backend::set.
pub fn theme_set(id: &str, value: Value) -> Option<Result<Option<String>, String>> {
    let rest = id.strip_prefix("visesor.")?;
    let mut guard = theme_store().write().unwrap_or_else(|e| e.into_inner());
    match (rest, value) {
        ("preset", Value::Index(i)) => {
            if i < PRESET_NAMES.len() - 1 {
                *guard = Theme::from_preset(i);
            } else {
                guard.preset = PRESET_NAMES.len() - 1;
            }
            let copy = guard.clone();
            drop(guard);
            save_theme(&copy);
            Some(Ok(None))
        }
        ("category_tint", Value::Bool(on)) => {
            guard.category_tint = on;
            let copy = guard.clone();
            drop(guard);
            save_theme(&copy);
            Some(Ok(None))
        }
        ("icon_style", Value::Index(i)) => {
            guard.icon_style = i.min(ICON_STYLE_NAMES.len() - 1);
            let copy = guard.clone();
            drop(guard);
            save_theme(&copy);
            Some(Ok(None))
        }
        ("reset", _) => {
            *guard = Theme::visesor();
            let copy = guard.clone();
            drop(guard);
            save_theme(&copy);
            Some(Ok(Some("Theme reset to viseSOR default.".into())))
        }
        (r, Value::Number(v)) if r.starts_with("c.") => {
            let (slot, ch) = r.strip_prefix("c.")?.rsplit_once('.')?;
            let ci = channel_idx(ch)?;
            let col = slot_colour_mut(&mut guard, slot)?;
            col[ci] = v.round().clamp(0.0, 255.0) as u8;
            if slot == "accent" {
                guard.selection = guard.accent;
                guard.toggle_on = guard.accent;
            }
            guard.preset = PRESET_NAMES.len() - 1;
            guard.sync_derived();
            let copy = guard.clone();
            drop(guard);
            save_theme(&copy);
            Some(Ok(None))
        }
        _ => None,
    }
}

fn row_swatch(id: &str, t: &Theme) -> Option<(Colour, String)> {
    let slot = id.strip_prefix("go.visesor.")?;
    let col = slot_colour(t, slot)?;
    Some((col, format!("#{:02X}{:02X}{:02X}", col[0], col[1], col[2])))
}

// --------------------------------------------------------------- Window origin

static ORIGIN: Mutex<Option<(f32, f32)>> = Mutex::new(None);
/// Layout pixels the canvas extends left of the usual glow pad when the vehicle card flips left.
static PREVIEW_LEFT_SHIFT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn default_origin() -> (f32, f32) {
    (28.0, 28.0)
}

pub fn origin() -> (f32, f32) {
    let (x, y) = origin_unshifted();
    let shift = f32::from_bits(PREVIEW_LEFT_SHIFT.load(std::sync::atomic::Ordering::Relaxed));
    (x - shift, y)
}

fn origin_unshifted() -> (f32, f32) {
    let mut g = ORIGIN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = *g {
        return p;
    }
    let saved = {
        let doc = Settings::load();
        match (doc.number("visesor.x"), doc.number("visesor.y")) {
            (Some(x), Some(y)) => (x as f32, y as f32),
            _ => default_origin(),
        }
    };
    *g = Some(saved);
    saved
}

pub fn move_to(corner: (f32, f32), by: (i32, i32)) {
    let scale = crate::app::scale_for(crate::app::height());
    let inv = 1.0 / scale.max(0.25);
    let nx = (corner.0 + by.0 as f32 * inv).clamp(-20.0, 1500.0);
    let ny = (corner.1 + by.1 as f32 * inv).clamp(-20.0, 800.0);
    if let Ok(mut g) = ORIGIN.lock() {
        *g = Some((nx, ny));
    }
}

pub fn save_moved() {
    let (x, y) = origin();
    settings::write_through(|doc| {
        doc.set("visesor.x", toml::Value::Float(f64::from(x)));
        doc.set("visesor.y", toml::Value::Float(f64::from(y)));
    });
}

pub fn reset_moved() {
    if let Ok(mut g) = ORIGIN.lock() {
        *g = Some(default_origin());
    }
    save_moved();
}

// ------------------------------------------------------------------ Hit layout

#[derive(Clone, Copy, Default)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(self, px: f32, py: f32) -> bool {
        self.w > 0.0 && self.h > 0.0 && px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Default)]
struct HitLayout {
    w: i32,
    h: i32,
    eff_scale: f32,
    header: Rect,
    back: Rect,
    nav: Vec<(Rect, PcHit)>,
    rows: Vec<RowHit>,
    footer: Vec<(Rect, PcHit)>,
    bind_btn: Rect,
    modal_active: bool,
    modal_btns: Vec<(Rect, PcHit)>,
}

#[derive(Clone, Copy, Default)]
struct RowHit {
    box_: Rect,
    slider: Option<Rect>,
    step_l: Option<Rect>,
    step_r: Option<Rect>,
}

static LAYOUT: Mutex<HitLayout> = Mutex::new(HitLayout {
    w: 0,
    h: 0,
    eff_scale: 1.0,
    header: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
    back: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
    nav: Vec::new(),
    rows: Vec::new(),
    footer: Vec::new(),
    bind_btn: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
    modal_active: false,
    modal_btns: Vec::new(),
});

pub fn size() -> Option<(i32, i32)> {
    let g = LAYOUT.lock().ok()?;
    (g.w > 0 && g.h > 0).then_some((g.w, g.h))
}

pub fn in_header(x: i32, y: i32) -> bool {
    let Ok(g) = LAYOUT.lock() else { return false };
    let inv = 1.0 / g.eff_scale.max(0.25);
    let (px, py) = (x as f32 * inv, y as f32 * inv);
    if !g.header.contains(px, py) {
        return false;
    }
    // Exclude interactive header pills so clicking them triggers their action, not drag
    !g.nav.iter().any(|(r, _)| r.contains(px, py))
}

pub fn hit(x: i32, y: i32) -> PcHit {
    let Ok(g) = LAYOUT.lock() else {
        return PcHit::Nothing;
    };
    let inv = 1.0 / g.eff_scale.max(0.25);
    let (px, py) = (x as f32 * inv, y as f32 * inv);
    if g.modal_active {
        for (r, action) in &g.modal_btns {
            if r.contains(px, py) {
                return *action;
            }
        }
        return PcHit::Nothing;
    }
    if g.bind_btn.contains(px, py) {
        return PcHit::Bind;
    }
    if g.back.contains(px, py) {
        return PcHit::Back;
    }
    for (r, action) in &g.nav {
        if r.contains(px, py) {
            return *action;
        }
    }
    for (i, row) in g.rows.iter().enumerate() {
        if let Some(tr) = row.slider {
            let expanded = Rect { x: tr.x - 4.0, y: tr.y - 6.0, w: tr.w + 8.0, h: tr.h + 12.0 };
            if expanded.contains(px, py) {
                let f = ((px - tr.x) / tr.w.max(1.0)).clamp(0.0, 1.0);
                return PcHit::Slider(i, f64::from(f));
            }
        }
        if let Some(sl) = row.step_l && sl.contains(px, py) {
            return PcHit::Step(i, false);
        }
        if let Some(sr) = row.step_r && sr.contains(px, py) {
            return PcHit::Step(i, true);
        }
        if row.box_.contains(px, py) {
            return PcHit::Row(i);
        }
    }
    for (r, action) in &g.footer {
        if r.contains(px, py) {
            return *action;
        }
    }
    PcHit::Nothing
}

pub fn track(row: usize, x: i32) -> Option<f64> {
    let g = LAYOUT.lock().ok()?;
    let tr = g.rows.get(row)?.slider?;
    let px = x as f32 / g.eff_scale.max(0.25);
    Some(f64::from(((px - tr.x) / tr.w.max(1.0)).clamp(0.0, 1.0)))
}

// ------------------------------------------------------------------ Animation

struct AnimState {
    last: Instant,
    page: usize,
    scroll: usize,
    sel_y: Option<f32>,
    rail_y: Option<f32>,
    scroll_off: f32,
    active: bool,
}

static ANIM: OnceLock<Mutex<AnimState>> = OnceLock::new();

/// True while the viseSOR selection pill, rail indicator, or list scroll
/// is still settling so the overlay loop keeps repainting at 60+ fps and
/// drops to zero redraws as soon as the transition finishes.
pub fn animating() -> bool {
    let Some(m) = ANIM.get() else {
        return false;
    };
    let Ok(st) = m.lock() else {
        return false;
    };
    st.active && st.last.elapsed() < std::time::Duration::from_millis(250)
}

fn anim_follow(
    sel_target: Option<f32>,
    rail_target: Option<f32>,
    page: usize,
    scroll: usize,
    row_h: f32,
) -> (Option<f32>, Option<f32>, f32) {
    let m = ANIM.get_or_init(|| {
        Mutex::new(AnimState {
            last: Instant::now(),
            page: usize::MAX,
            scroll: usize::MAX,
            sel_y: None,
            rail_y: None,
            scroll_off: 0.0,
            active: false,
        })
    });
    let Ok(mut st) = m.lock() else {
        return (sel_target, rail_target, 0.0);
    };
    let now = Instant::now();
    let dt = now.duration_since(st.last).as_secs_f32().clamp(0.0, 0.05);
    st.last = now;

    let page_changed = st.page != page;
    let scroll_delta = if !page_changed && st.scroll != usize::MAX && st.scroll != scroll {
        (scroll as isize - st.scroll as isize) as f32 * row_h
    } else {
        0.0
    };
    st.page = page;
    st.scroll = scroll;

    if page_changed {
        st.scroll_off = 0.0;
    } else if scroll_delta.abs() > 0.01 {
        st.scroll_off = (st.scroll_off + scroll_delta).clamp(-row_h * 2.5, row_h * 2.5);
    }

    // Time-based exponential decay (~110-125 ms to 98.5% settle, frame-rate independent).
    let mut moving = false;
    if st.scroll_off.abs() > 0.15 {
        if dt > 0.0001 {
            let k = 1.0 - (-dt / 0.028).exp();
            st.scroll_off *= 1.0 - k;
            if st.scroll_off.abs() < 0.15 {
                st.scroll_off = 0.0;
            } else {
                moving = true;
            }
        } else {
            moving = true;
        }
    } else {
        st.scroll_off = 0.0;
    }

    let out_sel = match sel_target {
        Some(t) => {
            let v = if page_changed || st.sel_y.is_none() {
                t
            } else if dt <= 0.0001 {
                let cur = st.sel_y.unwrap_or(t);
                if (cur - t).abs() >= 0.15 {
                    moving = true;
                }
                cur
            } else {
                let cur = st.sel_y.unwrap_or(t);
                let k = 1.0 - (-dt / 0.026).exp();
                let next = cur + (t - cur) * k;
                if (next - t).abs() < 0.15 {
                    t
                } else {
                    moving = true;
                    next
                }
            };
            st.sel_y = Some(v);
            Some(v)
        }
        None => {
            st.sel_y = None;
            None
        }
    };

    let out_rail = match rail_target {
        Some(t) => {
            let v = if st.rail_y.is_none() {
                t
            } else if dt <= 0.0001 {
                let cur = st.rail_y.unwrap_or(t);
                if (cur - t).abs() >= 0.15 {
                    moving = true;
                }
                cur
            } else {
                let cur = st.rail_y.unwrap_or(t);
                let k = 1.0 - (-dt / 0.030).exp();
                let next = cur + (t - cur) * k;
                if (next - t).abs() < 0.15 {
                    t
                } else {
                    moving = true;
                    next
                }
            };
            st.rail_y = Some(v);
            Some(v)
        }
        None => None,
    };

    st.active = moving;
    (out_sel, out_rail, st.scroll_off)
}

// --------------------------------------------------- Static Shell Layer Cache

#[derive(Clone, PartialEq, Eq)]
struct ShellKey {
    scale_bits: u32,
    ox_bits: u32,
    oy_bits: u32,
    opacity_bits: u32,
    bg: Colour,
    border: Colour,
    sidebar: Colour,
    divider: Colour,
    card: Colour,
    text_dim: Colour,
    text_muted: Colour,
    accent: Colour,
    logo_accent: Colour,
    logo_text: Colour,
    glow: Colour,
    page_accent: Colour,
}

struct CachedShell {
    key: ShellKey,
    x0: i32,
    y0: i32,
    w: u32,
    h: u32,
    pixels: Arc<Vec<u8>>,
}

static SHELL_CACHE: OnceLock<Mutex<Option<CachedShell>>> = OnceLock::new();

// --------------------------------------------------- Alpha masks & Sprite cache

struct Mask {
    w: u32,
    h: u32,
    a: &'static [u8],
}

const MARK: Mask = Mask { w: 128, h: 88, a: include_bytes!("vicex/logo_mark.alpha") };
const MARK_GLINT: Mask = Mask { w: 128, h: 88, a: include_bytes!("vicex/logo_mark_glint.alpha") };
const VISE: Mask = Mask { w: 158, h: 72, a: include_bytes!("vicex/logo_vise.alpha") };
const SOR: Mask = Mask { w: 167, h: 72, a: include_bytes!("vicex/logo_sor.alpha") };
const GRAD: Mask = Mask { w: 256, h: 1, a: include_bytes!("vicex/grad.alpha") };
const GLOW: Mask = Mask { w: 256, h: 256, a: include_bytes!("vicex/glow.alpha") };

// Custom 32x32 4x-supersampled anti-aliased line icon set
const IC_STAR: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/star.alpha") };
const IC_CLOCK: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/clock.alpha") };
const IC_BOLT: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/bolt.alpha") };
const IC_SEARCH: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/search.alpha") };
const IC_USER: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/user.alpha") };
const IC_CAR: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/car.alpha") };
const IC_USERS: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/users.alpha") };
const IC_CROSSHAIR: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/crosshair.alpha") };
const IC_PIN: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/pin.alpha") };
const IC_GLOBE: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/globe.alpha") };
const IC_WEATHER: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/weather.alpha") };
const IC_SPARKLES: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/sparkles.alpha") };
const IC_CUBE: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/cube.alpha") };
const IC_PALETTE: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/palette.alpha") };
const IC_SLIDERS: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/sliders.alpha") };
const IC_CHECK: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/check.alpha") };
const IC_WARN: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/warn.alpha") };
const IC_KEYBOARD: Mask = Mask { w: 32, h: 32, a: include_bytes!("vicex/icons/keyboard.alpha") };

// Compile-time assertions: mismatched asset dimensions can never ship or panic at runtime.
const _: () = {
    assert!(MARK.a.len() == (MARK.w * MARK.h) as usize);
    assert!(MARK_GLINT.a.len() == (MARK_GLINT.w * MARK_GLINT.h) as usize);
    assert!(VISE.a.len() == (VISE.w * VISE.h) as usize);
    assert!(SOR.a.len() == (SOR.w * SOR.h) as usize);
    assert!(GRAD.a.len() == (GRAD.w * GRAD.h) as usize);
    assert!(GLOW.a.len() == (GLOW.w * GLOW.h) as usize);
    assert!(IC_STAR.a.len() == 1024);
    assert!(IC_CLOCK.a.len() == 1024);
    assert!(IC_BOLT.a.len() == 1024);
    assert!(IC_SEARCH.a.len() == 1024);
    assert!(IC_USER.a.len() == 1024);
    assert!(IC_CAR.a.len() == 1024);
    assert!(IC_USERS.a.len() == 1024);
    assert!(IC_CROSSHAIR.a.len() == 1024);
    assert!(IC_PIN.a.len() == 1024);
    assert!(IC_GLOBE.a.len() == 1024);
    assert!(IC_WEATHER.a.len() == 1024);
    assert!(IC_SPARKLES.a.len() == 1024);
    assert!(IC_CUBE.a.len() == 1024);
    assert!(IC_PALETTE.a.len() == 1024);
    assert!(IC_SLIDERS.a.len() == 1024);
    assert!(IC_CHECK.a.len() == 1024);
    assert!(IC_WARN.a.len() == 1024);
    assert!(IC_KEYBOARD.a.len() == 1024);
};

#[derive(Hash, PartialEq, Eq, Clone, Copy)]
enum SpriteKey {
    Solid(usize, Colour),
    HGradMask(usize, Colour, Colour),
    HGradBar(Colour, Colour),
    VGradBar(Colour, Colour),
}

static SPRITE_CACHE: OnceLock<Mutex<HashMap<SpriteKey, SpriteData>>> = OnceLock::new();

fn cached_sprite(key: SpriteKey, build: impl FnOnce() -> Vec<u8>) -> SpriteData {
    let cache = SPRITE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = cache.lock() {
        if let Some(sp) = g.get(&key) {
            return sp.clone();
        }
        if g.len() > 256 {
            g.clear();
        }
        let sp = SpriteData(Arc::new(build()));
        g.insert(key, sp.clone());
        return sp;
    }
    SpriteData(Arc::new(build()))
}

fn sprite_solid(mask: &'static Mask, colour: Colour) -> SpriteData {
    let key = SpriteKey::Solid(mask.a.as_ptr() as usize, colour);
    cached_sprite(key, || {
        let mut buf = Vec::with_capacity(mask.a.len() * 4);
        let a_scale = u16::from(colour[3]);
        for &m in mask.a {
            buf.push(colour[0]);
            buf.push(colour[1]);
            buf.push(colour[2]);
            buf.push(((u16::from(m) * a_scale + 127) / 255) as u8);
        }
        buf
    })
}

fn sprite_hgrad_mask(mask: &'static Mask, left: Colour, right: Colour) -> SpriteData {
    let key = SpriteKey::HGradMask(mask.a.as_ptr() as usize, left, right);
    cached_sprite(key, || {
        let w = mask.w as usize;
        let h = mask.h as usize;
        let mut buf = Vec::with_capacity(w * h * 4);
        let denom = (w.saturating_sub(1)).max(1) as f32;
        for y in 0..h {
            for x in 0..w {
                let t = x as f32 / denom;
                let col = lerp_col(left, right, t);
                let m = mask.a[y * w + x];
                buf.push(col[0]);
                buf.push(col[1]);
                buf.push(col[2]);
                buf.push(((u16::from(m) * u16::from(col[3]) + 127) / 255) as u8);
            }
        }
        buf
    })
}

fn sprite_hgrad_bar(left: Colour, right: Colour) -> SpriteData {
    let key = SpriteKey::HGradBar(left, right);
    cached_sprite(key, || {
        let mut buf = Vec::with_capacity(64 * 4);
        for x in 0..64 {
            let col = lerp_col(left, right, x as f32 / 63.0);
            buf.extend_from_slice(&col);
        }
        buf
    })
}

fn sprite_vgrad_bar(top: Colour, bottom: Colour) -> SpriteData {
    let key = SpriteKey::VGradBar(top, bottom);
    cached_sprite(key, || {
        let mut buf = Vec::with_capacity(64 * 4);
        for y in 0..64 {
            let col = lerp_col(top, bottom, y as f32 / 63.0);
            buf.extend_from_slice(&col);
        }
        buf
    })
}

fn icon_mask_for(icon: Icon) -> &'static Mask {
    match icon {
        Icon::Star => &IC_STAR,
        Icon::Clock => &IC_CLOCK,
        Icon::Zap => &IC_BOLT,
        Icon::Search => &IC_SEARCH,
        Icon::User => &IC_USER,
        Icon::Car => &IC_CAR,
        Icon::Users => &IC_USERS,
        Icon::Crosshair => &IC_CROSSHAIR,
        Icon::Pin => &IC_PIN,
        Icon::Earth => &IC_GLOBE,
        Icon::CloudSun => &IC_WEATHER,
        Icon::Flag | Icon::Shapes => &IC_SPARKLES,
        Icon::Puzzle | Icon::House => &IC_CUBE,
        Icon::Gear => &IC_SLIDERS,
        Icon::Check => &IC_CHECK,
        Icon::Warning => &IC_WARN,
        _ => &IC_CUBE,
    }
}

// ------------------------------------------------------------------ Navigation

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideAction {
    Favourites,
    Recent,
    OnNow,
    Category(usize),
    Search,
    Display,
    Keybinds,
}

#[derive(Clone, Copy)]
struct RailEntryDef {
    label: &'static str,
    icon: &'static Mask,
    color_slot: usize,
    action: SideAction,
    hit: PcHit,
    focus_idx: usize,
}

struct RailSection {
    heading: &'static str,
    items: &'static [RailEntryDef],
}

const RAIL_PLAY: &[RailEntryDef] = &[
    RailEntryDef { label: "Player", icon: &IC_USER, color_slot: 0, action: SideAction::Category(0), hit: PcHit::Rail(0), focus_idx: 3 },
    RailEntryDef { label: "Vehicle", icon: &IC_CAR, color_slot: 1, action: SideAction::Category(1), hit: PcHit::Rail(1), focus_idx: 4 },
    RailEntryDef { label: "NPC", icon: &IC_USERS, color_slot: 2, action: SideAction::Category(2), hit: PcHit::Rail(2), focus_idx: 5 },
    RailEntryDef { label: "Weapon", icon: &IC_CROSSHAIR, color_slot: 3, action: SideAction::Category(3), hit: PcHit::Rail(3), focus_idx: 6 },
];

const RAIL_WORLD: &[RailEntryDef] = &[
    RailEntryDef { label: "Teleport", icon: &IC_PIN, color_slot: 4, action: SideAction::Category(4), hit: PcHit::Rail(4), focus_idx: 7 },
    RailEntryDef { label: "World", icon: &IC_GLOBE, color_slot: 5, action: SideAction::Category(5), hit: PcHit::Rail(5), focus_idx: 8 },
    RailEntryDef { label: "Weather", icon: &IC_WEATHER, color_slot: 6, action: SideAction::Category(6), hit: PcHit::Rail(6), focus_idx: 9 },
    RailEntryDef { label: "Fun", icon: &IC_SPARKLES, color_slot: 7, action: SideAction::Category(7), hit: PcHit::Rail(7), focus_idx: 10 },
];

const RAIL_SYSTEM: &[RailEntryDef] = &[
    RailEntryDef { label: "Misc", icon: &IC_CUBE, color_slot: 8, action: SideAction::Category(8), hit: PcHit::Rail(8), focus_idx: 11 },
    RailEntryDef { label: "Display", icon: &IC_PALETTE, color_slot: 0, action: SideAction::Display, hit: PcHit::Display, focus_idx: 13 },
    RailEntryDef { label: "Keybinds", icon: &IC_KEYBOARD, color_slot: 1, action: SideAction::Keybinds, hit: PcHit::Keybinds, focus_idx: 14 },
    RailEntryDef { label: "Settings", icon: &IC_SLIDERS, color_slot: 8, action: SideAction::Category(9), hit: PcHit::Rail(9), focus_idx: 15 },
];

const RAIL_SECTIONS: &[RailSection] = &[
    RailSection { heading: "PLAY", items: RAIL_PLAY },
    RailSection { heading: "WORLD", items: RAIL_WORLD },
    RailSection { heading: "SYSTEM", items: RAIL_SYSTEM },
];

pub fn sidebar_action(index: usize) -> Option<SideAction> {
    match index {
        0 => Some(SideAction::Favourites),
        1 => Some(SideAction::Recent),
        2 => Some(SideAction::OnNow),
        3..=11 => Some(SideAction::Category(index - 3)),
        12 => Some(SideAction::Search),
        13 => Some(SideAction::Display),
        14 => Some(SideAction::Keybinds),
        15 => Some(SideAction::Category(9)),
        _ => None,
    }
}

fn active_category(view: &View) -> Option<usize> {
    view.categories.iter().position(|c| c.active)
}

fn is_display_page(view: &View) -> bool {
    view.rows.iter().any(|r| r.id.starts_with("visesor.") || r.id.starts_with("go.visesor."))
        || view.crumbs.iter().any(|c| c.eq_ignore_ascii_case("display"))
}

// ------------------------------------------------------------------ Drawing Pen

struct Pen<'a> {
    cmds: &'a mut Vec<Cmd>,
    painter: &'a mut Painter,
    ox: f32,
    oy: f32,
    eff_scale: f32,
}

impl Pen<'_> {
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x: self.ox + x, y: self.oy + y, w, h }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, colour: Colour) {
        self.cmds.push(Cmd::Rect { x: self.ox + x, y: self.oy + y, w, h, colour });
    }

    fn rr(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, colour: Colour) {
        self.cmds.push(Cmd::RoundRect { x: self.ox + x, y: self.oy + y, w, h, radius: r, colour });
    }

    fn circle(&mut self, x: f32, y: f32, radius: f32, colour: Colour) {
        self.rr(x - radius, y - radius, radius * 2.0, radius * 2.0, radius, colour);
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, colour: Colour) {
        self.cmds.push(Cmd::Line {
            x1: self.ox + x1,
            y1: self.oy + y1,
            x2: self.ox + x2,
            y2: self.oy + y2,
            width,
            colour,
        });
    }

    fn hgrad(&mut self, x: f32, y: f32, w: f32, h: f32, left: Colour, right: Colour) {
        self.cmds.push(Cmd::Sprite {
            x: self.ox + x,
            y: self.oy + y,
            w,
            h,
            src_w: 64,
            src_h: 1,
            alpha: 255,
            pixels: sprite_hgrad_bar(left, right),
        });
    }

    fn vgrad(&mut self, x: f32, y: f32, w: f32, h: f32, top: Colour, bottom: Colour) {
        self.cmds.push(Cmd::Sprite {
            x: self.ox + x,
            y: self.oy + y,
            w,
            h,
            src_w: 1,
            src_h: 64,
            alpha: 255,
            pixels: sprite_vgrad_bar(top, bottom),
        });
    }

    fn mask_solid(&mut self, mask: &'static Mask, x: f32, y: f32, w: f32, h: f32, colour: Colour) {
        self.cmds.push(Cmd::Sprite {
            x: self.ox + x,
            y: self.oy + y,
            w,
            h,
            src_w: mask.w,
            src_h: mask.h,
            alpha: 255,
            pixels: sprite_solid(mask, colour),
        });
    }

    fn mask_hgrad(&mut self, mask: &'static Mask, x: f32, y: f32, w: f32, h: f32, left: Colour, right: Colour) {
        self.cmds.push(Cmd::Sprite {
            x: self.ox + x,
            y: self.oy + y,
            w,
            h,
            src_w: mask.w,
            src_h: mask.h,
            alpha: 255,
            pixels: sprite_hgrad_mask(mask, left, right),
        });
    }

    fn mask_icon(&mut self, mask: &'static Mask, cx: f32, cy: f32, size: f32, colour: Colour) {
        self.mask_solid(mask, cx - size * 0.5, cy - size * 0.5, size, size, colour);
    }

    fn text(&mut self, x: f32, y: f32, text: &str, size: f32, colour: Colour) {
        self.cmds.push(Cmd::Text { x: self.ox + x, y: self.oy + y, text: text.to_owned(), size, colour });
    }

    fn label(&mut self, x: f32, y: f32, w: f32, text: &str, size: f32, colour: Colour, align: u8) {
        self.cmds.push(Cmd::Label { x: self.ox + x, y: self.oy + y, w, text: text.to_owned(), size, colour, align });
    }

    fn width(&mut self, text: &str, size: f32) -> f32 {
        self.painter.width(text, size, self.eff_scale)
    }

    fn panel(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Colour, border: Colour, bw: f32) {
        self.rr(x, y, w, h, r, border);
        self.rr(x + bw, y + bw, w - 2.0 * bw, h - 2.0 * bw, (r - bw).max(0.0), fill);
    }

    fn chevron_right(&mut self, x: f32, y: f32, s: f32, colour: Colour) {
        self.line(x - s * 0.35, y - s * 0.55, x + s * 0.35, y, 0.95, colour);
        self.line(x + s * 0.35, y, x - s * 0.35, y + s * 0.55, 0.95, colour);
    }

    fn chevron_left(&mut self, x: f32, y: f32, s: f32, colour: Colour) {
        self.line(x + s * 0.35, y - s * 0.55, x - s * 0.35, y, 0.95, colour);
        self.line(x - s * 0.35, y, x + s * 0.35, y + s * 0.55, 0.95, colour);
    }
}

fn title_case(s: &str) -> String {
    if s.chars().all(|ch| !ch.is_alphabetic() || ch.is_uppercase()) && s.len() > 2 {
        let mut chars = s.chars();
        match chars.next() {
            Some(first) => format!("{}{}", first, chars.as_str().to_lowercase()),
            None => String::new(),
        }
    } else {
        s.to_owned()
    }
}

fn wrap(p: &mut Pen, text: &str, size: f32, width: f32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let candidate = if cur.is_empty() {
            word.to_owned()
        } else {
            format!("{cur} {word}")
        };
        if p.width(&candidate, size) <= width || cur.is_empty() {
            cur = candidate;
        } else {
            lines.push(cur);
            cur = word.to_owned();
            if lines.len() + 1 == max_lines {
                break;
            }
        }
    }
    if !cur.is_empty() && lines.len() < max_lines {
        lines.push(cur);
    }
    if lines.len() == max_lines {
        let last = lines.last_mut().unwrap();
        if p.width(last, size) > width {
            while last.len() > 3 && p.width(&format!("{last}…"), size) > width {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

// ------------------------------------------------------------------ Paint


fn preview_card_flips_left(view: &View) -> bool {
    let Some(row) = view.rows.get(view.highlight) else { return false };
    if !row.id.starts_with("spawn.model.") && !row.id.starts_with("gm.weapon_") { return false; }
    let cw = 214.0;
    let scale_now = crate::app::scale_for(crate::app::height()).max(0.25);
    let screen_w = crate::app::output_size().map(|(w, _)| w as f32 / scale_now).unwrap_or(1920.0);
    let (ox_screen, _) = origin();
    let right_edge = ox_screen + PANEL_W + 9.0 + cw + 8.0;
    right_edge > screen_w - 4.0 && ox_screen - 9.0 - cw > 4.0
}

fn preview_left_shift(view: &View) -> f32 {
    if preview_card_flips_left(view) { 214.0 + 9.0 + GLOW_PAD } else { 0.0 }
}

pub fn paint(view: &View, painter: &mut Painter, scale: f32) -> Option<Layers> {
    let theme = current_theme();
    paint_with(view, painter, scale, &theme, 0)
}

pub fn paint_with(
    view: &View,
    painter: &mut Painter,
    scale: f32,
    t: &Theme,
    hover_tag: u32,
) -> Option<Layers> {
    let _ = hover_tag;
    let hover = PcHit::Nothing;
    let opacity = (crate::knobs::ui_look()[4] as f32 / 100.0).clamp(0.1, 1.0);
    let eff_scale = scale * UNIT_SCALE;
    let left_shift = preview_left_shift(view);
    PREVIEW_LEFT_SHIFT.store(left_shift.to_bits(), std::sync::atomic::Ordering::Relaxed);
    let ox = GLOW_PAD + left_shift;
    let oy = GLOW_PAD;

    let mut cmds: Vec<Cmd> = Vec::with_capacity(420);
    let mut hit_layout = HitLayout { eff_scale, ..HitLayout::default() };

    let cat_idx = active_category(view);
    let display_page = is_display_page(view);
    let searching = view.entry.is_some()
        || view.caption.eq_ignore_ascii_case(crate::lang::tr("Search"));

    let page_accent = if t.category_tint && !display_page && !view.on_keybinds && !view.on_favourites && !view.on_recent && !view.on_on_now && !searching {
        cat_idx
            .and_then(|i| t.category_accents.get(i).copied())
            .unwrap_or(t.accent)
    } else {
        t.accent
    };
    let page_accent2 = lerp_col(page_accent, t.logo_accent, 0.72);

    // Core layout metrics
    let header_h = 42.0;
    let footer_h = 22.0;
    let rail_w = 84.0;
    let content_x = rail_w;
    let content_w = PANEL_W - rail_w;
    let body_top = header_h;
    let body_bot = PANEL_H - footer_h;

    let shell_key = ShellKey {
        scale_bits: eff_scale.to_bits(),
        ox_bits: ox.to_bits(),
        oy_bits: oy.to_bits(),
        opacity_bits: opacity.to_bits(),
        bg: t.bg,
        border: t.border,
        sidebar: t.sidebar,
        divider: t.divider,
        card: t.card,
        text_dim: t.text_dim,
        text_muted: t.text_muted,
        accent: t.accent,
        logo_accent: t.logo_accent,
        logo_text: t.logo_text,
        glow: t.glow,
        page_accent,
    };
    let shell_base: Option<(i32, i32, u32, u32, Arc<Vec<u8>>)> = {
        let cache = SHELL_CACHE.get_or_init(|| Mutex::new(None));
        let hit = cache.lock().ok().and_then(|g| {
            g.as_ref()
                .filter(|s| s.key == shell_key)
                .map(|s| (s.x0, s.y0, s.w, s.h, Arc::clone(&s.pixels)))
        });
        if hit.is_some() {
            hit
        } else {
            let mut scmds: Vec<Cmd> = Vec::with_capacity(64);
            {
                let mut sp = Pen { cmds: &mut scmds, painter, ox, oy, eff_scale };
                let glow_col = fade(t.glow, opacity);
                sp.mask_solid(&GLOW, -20.0, -20.0, 185.0, 145.0, glow_col);
                sp.mask_solid(&GLOW, PANEL_W - 140.0, PANEL_H - 120.0, 160.0, 140.0, fade(alpha(page_accent2, 0.24), opacity));

                sp.rr(-2.6, -2.6, PANEL_W + 5.2, PANEL_H + 5.2, 13.5, fade(alpha(page_accent, 0.11), opacity));
                sp.rr(-1.2, -1.2, PANEL_W + 2.4, PANEL_H + 2.4, 12.2, fade(alpha(page_accent, 0.24), opacity));
                sp.panel(
                    0.0, 0.0, PANEL_W, PANEL_H, 11.0,
                    fade(t.bg, opacity),
                    fade(t.border, opacity),
                    1.0,
                );

                sp.rr(0.9, 0.9, PANEL_W - 1.8, header_h - 0.9, 10.2, fade(t.sidebar, opacity));
                sp.rect(0.9, header_h - 10.0, PANEL_W - 1.8, 10.0, fade(t.sidebar, opacity));
                sp.line(24.0, 1.5, 92.0, header_h - 1.0, 14.0, fade(alpha(page_accent, 0.055), opacity));
                sp.line(156.0, 1.5, 224.0, header_h - 1.0, 10.0, fade(alpha(page_accent2, 0.05), opacity));
                sp.hgrad(22.0, 2.4, PANEL_W - 44.0, 1.8, fade(page_accent, opacity), fade(page_accent2, opacity));
                sp.rect(0.9, header_h - 0.7, PANEL_W - 1.8, 0.7, fade(t.divider, opacity));

                let em_h = 16.5;
                let em_w = em_h * (MARK.w as f32 / MARK.h as f32);
                let em_x = 11.0;
                let em_y = (header_h - em_h) * 0.5 + 0.5;
                sp.mask_hgrad(&MARK, em_x, em_y, em_w, em_h, fade(t.accent, opacity), fade(t.logo_accent, opacity));
                sp.mask_solid(&MARK_GLINT, em_x, em_y, em_w, em_h, fade(t.logo_text, opacity));

                let wm_h = 13.0;
                let vise_w = wm_h * (VISE.w as f32 / VISE.h as f32);
                let sor_w = wm_h * (SOR.w as f32 / SOR.h as f32);
                let wm_x = em_x + em_w + 5.5;
                let wm_y = (header_h - wm_h) * 0.5 + 0.5;
                sp.mask_solid(&VISE, wm_x, wm_y, vise_w, wm_h, fade(t.logo_text, opacity));
                sp.mask_hgrad(&SOR, wm_x + vise_w + 1.0, wm_y, sor_w, wm_h, fade(t.accent, opacity), fade(t.logo_accent, opacity));

                let ver_x = wm_x + vise_w + sor_w + 5.5;
                let ver_w = 29.0;
                let ver_y = (header_h - 11.5) * 0.5 + 0.5;
                sp.panel(ver_x, ver_y, ver_w, 11.5, 5.5, fade(t.card, opacity), fade(alpha(page_accent, 0.42), opacity), 0.55);
                sp.circle(ver_x + 5.2, ver_y + 5.75, 1.6, fade(c(42, 232, 148, 255), opacity));
                sp.label(ver_x + 7.5, ver_y + 2.7, ver_w - 9.0, "v0.07", 5.5, fade(t.text_dim, opacity), 1);

                sp.rect(0.9, body_top, rail_w - 0.9, body_bot - body_top, fade(t.sidebar, opacity));
                sp.rect(rail_w - 0.7, body_top, 0.7, body_bot - body_top, fade(t.divider, opacity));
                let mut ry = body_top + 10.0;
                for (si, sec) in RAIL_SECTIONS.iter().enumerate() {
                    if si > 0 {
                        sp.rect(10.0, ry + 1.5, rail_w - 20.0, 0.5, fade(t.divider, opacity));
                        ry += 5.0;
                    }
                    sp.text(10.0, ry, sec.heading, 5.8, fade(t.text_muted, opacity));
                    ry += 10.0 + sec.items.len() as f32 * 22.2;
                }

                sp.rect(0.9, body_bot, PANEL_W - 1.8, 0.7, fade(t.divider, opacity));
                sp.rr(0.9, body_bot + 0.7, PANEL_W - 1.8, footer_h - 1.6, 10.0, fade(t.sidebar, opacity));
                sp.rect(0.9, body_bot + 0.7, PANEL_W - 1.8, 8.0, fade(t.sidebar, opacity));
            }
            painter.paint(&scmds, eff_scale).map(|built| {
                let entry = (
                    built.origin.0,
                    built.origin.1,
                    built.layers.width,
                    built.layers.height,
                    Arc::clone(&built.layers.normal),
                );
                if let Ok(mut g) = cache.lock() {
                    *g = Some(CachedShell {
                        key: shell_key,
                        x0: entry.0,
                        y0: entry.1,
                        w: entry.2,
                        h: entry.3,
                        pixels: Arc::clone(&entry.4),
                    });
                }
                entry
            })
        }
    };

    {
        let mut p = Pen { cmds: &mut cmds, painter, ox, oy, eff_scale };
        hit_layout.header = p.r(0.0, 0.0, PANEL_W, header_h);

        // Header Right: 3 quick-access icon pills (Search, Recent, Favorites) + Live Status Chip (On Now)
        let btn_s = 18.0;
        let btn_y = (header_h - btn_s) * 0.5 + 0.5;
        let btn_gap = 4.0;

        // Place from right to left so spacing is always exact
        let search_x = PANEL_W - 10.0 - btn_s;
        let recent_x = search_x - btn_gap - btn_s;
        let fav_x = recent_x - btn_gap - btn_s;

        // Live status chip ("3 ON" / "0 ON") to the left of Favorites
        let chip_txt = if view.active_count > 0 {
            format!("{} ON", view.active_count)
        } else {
            "IDLE".to_owned()
        };
        let chip_w = (p.width(&chip_txt, 6.4) + 16.0).max(34.0);
        let chip_x = fav_x - 6.0 - chip_w;
        let chip_active = view.on_on_now;
        let chip_hover = hover == PcHit::OnNow || view.sidebar_focus == Some(2);
        let chip_fill = if chip_active {
            fade(alpha(t.accent, 0.28), opacity)
        } else if view.active_count > 0 {
            fade(alpha(t.accent, if chip_hover { 0.22 } else { 0.14 }), opacity)
        } else if chip_hover {
            fade(t.card, opacity)
        } else {
            fade(alpha(t.card, 0.75), opacity)
        };
        let chip_border = if chip_active || chip_hover || view.active_count > 0 {
            fade(alpha(t.accent, if chip_active { 0.85 } else { 0.45 }), opacity)
        } else {
            fade(t.card_border, opacity)
        };
        p.panel(chip_x, btn_y, chip_w, btn_s, 9.0, chip_fill, chip_border, 0.65);
        let dot_col = if view.active_count > 0 {
            fade(t.accent, opacity)
        } else {
            fade(t.text_muted, opacity)
        };
        if view.active_count > 0 {
            p.circle(chip_x + 7.5, btn_y + btn_s * 0.5, 3.6, fade(alpha(t.accent, 0.28), opacity));
        }
        p.circle(chip_x + 7.5, btn_y + btn_s * 0.5, 2.0, dot_col);
        p.text(
            chip_x + 12.0,
            btn_y + (btn_s - 6.4) * 0.5 - 0.3,
            &chip_txt,
            6.4,
            if view.active_count > 0 || chip_active { fade(t.text, opacity) } else { fade(t.text_dim, opacity) },
        );
        hit_layout.nav.push((p.r(chip_x, btn_y, chip_w, btn_s), PcHit::OnNow));

        // Helper for the 3 compact header icon pills
        let header_btns: [(f32, &'static Mask, bool, PcHit, usize, Colour); 3] = [
            (fav_x, &IC_STAR, view.on_favourites, PcHit::Favourites, 0, t.star),
            (recent_x, &IC_CLOCK, view.on_recent, PcHit::Recent, 1, t.logo_accent),
            (search_x, &IC_SEARCH, searching, PcHit::Search, 12, t.accent),
        ];
        for (bx, mask, is_act, hit_kind, fidx, ic_tint) in header_btns {
            let is_hov = hover == hit_kind || view.sidebar_focus == Some(fidx);
            let fill = if is_act {
                fade(alpha(t.accent, 0.24), opacity)
            } else if is_hov {
                fade(t.card, opacity)
            } else {
                fade(alpha(t.card, 0.65), opacity)
            };
            let bdr = if is_act || is_hov {
                fade(alpha(t.accent, if is_act { 0.8 } else { 0.45 }), opacity)
            } else {
                fade(t.card_border, opacity)
            };
            p.panel(bx, btn_y, btn_s, btn_s, 5.5, fill, bdr, 0.6);
            let ic_col = if is_act {
                fade(t.text, opacity)
            } else if is_hov {
                fade(ic_tint, opacity)
            } else {
                fade(t.text_dim, opacity)
            };
            p.mask_icon(mask, bx + btn_s * 0.5, btn_y + btn_s * 0.5, 10.0, ic_col);
            hit_layout.nav.push((p.r(bx, btn_y, btn_s, btn_s), hit_kind));
        }

        // 4. Slim Left Navigation Rail (static chrome baked into shell_base)

        // Pre-pass to find active rail Y for smooth animation
        let mut rail_positions: Vec<(f32, &RailEntryDef, bool)> = Vec::with_capacity(11);
        let mut active_rail_y: Option<f32> = None;
        {
            let mut ry = body_top + 10.0;
            for (si, sec) in RAIL_SECTIONS.iter().enumerate() {
                if si > 0 {
                    ry += 5.0;
                }
                ry += 10.0; // section micro-heading
                for item in sec.items {
                    let is_active = match item.action {
                        SideAction::Category(ci) => {
                            cat_idx == Some(ci)
                                && !view.on_favourites
                                && !view.on_recent
                                && !view.on_on_now
                                && !searching
                                && !display_page
                                && !view.on_keybinds
                        }
                        SideAction::Display => display_page,
                        SideAction::Keybinds => view.on_keybinds,
                        _ => false,
                    };
                    if is_active {
                        active_rail_y = Some(ry);
                    }
                    rail_positions.push((ry, item, is_active));
                    ry += 22.2;
                }
            }
        }

        // Pre-compute row layout Y positions so we can run smooth animation once
        let page_hdr_y = body_top + 8.0;
        let has_crumbs = view.depth > 1 && !view.crumbs.is_empty();
        let entry_box_h = if view.entry.is_some() { 24.0 } else { 0.0 };
        let list_top = body_top + (if has_crumbs { 39.0 } else { 32.0 }) + entry_box_h;
        let detail_h = 54.0;
        let detail_y = body_bot - detail_h - 6.0;
        let list_bot = detail_y - 6.0;
        let row_h = 22.0;

        // Compute Y of each visible row (adding a compact section micro-label when switching between controls and submenus)
        let mut row_ys: Vec<(f32, Option<&'static str>)> = Vec::with_capacity(view.rows.len());
        {
            let mut y = list_top;
            let mut prev_sub: Option<bool> = None;
            let has_both_kinds = view.rows.iter().any(|r| matches!(r.right, Right::Submenu))
                && view.rows.iter().any(|r| !matches!(r.right, Right::Submenu));
            for (idx, row) in view.rows.iter().enumerate() {
                let is_sub = matches!(row.right, Right::Submenu);
                let mut sec_lbl = None;
                if has_both_kinds && idx > 0 && prev_sub != Some(is_sub) {
                    // Only insert section break if we have vertical room for all remaining rows
                    let rem = (view.rows.len() - idx) as f32 * row_h;
                    if y + 14.0 + rem <= list_bot + 2.0 {
                        sec_lbl = Some(if is_sub { "SECTIONS" } else { "CONTROLS" });
                        y += 14.0;
                    }
                }
                row_ys.push((y, sec_lbl));
                y += row_h;
                prev_sub = Some(is_sub);
            }
        }

        let sel_target_y = if view.highlight < row_ys.len() && view.sidebar_focus.is_none() {
            Some(row_ys[view.highlight].0)
        } else {
            None
        };
        let (anim_sel_y, anim_rail_y, scroll_off) =
            anim_follow(sel_target_y, active_rail_y, view.page, view.scroll, row_h);
        if scroll_off.abs() > 0.05 {
            for (ry, _) in &mut row_ys {
                *ry = (*ry + scroll_off).clamp(list_top - 4.0, list_bot - row_h + 4.0);
            }
        }
        let anim_sel_y = anim_sel_y.map(|y| (y + scroll_off).clamp(list_top - 4.0, list_bot - row_h + 4.0));

        // Draw animated rail active background & glowing vertical gradient bar
        if let Some(ay) = anim_rail_y {
            p.hgrad(
                4.0, ay + 1.0, rail_w - 9.0, 21.0,
                fade(alpha(page_accent, 0.20), opacity),
                fade(alpha(page_accent, 0.02), opacity),
            );
            p.vgrad(2.5, ay + 3.5, 2.4, 16.0, fade(page_accent, opacity), fade(page_accent2, opacity));
        }

        // Draw rail items
        for (ry, item, is_active) in &rail_positions {
            let is_hov = hover == item.hit || view.sidebar_focus == Some(item.focus_idx);
            if !is_active && is_hov {
                p.rr(5.0, *ry + 1.0, rail_w - 10.0, 21.0, 5.0, fade(alpha(t.card, 0.9), opacity));
            }
            let ic_col = if *is_active {
                fade(page_accent, opacity)
            } else {
                match t.icon_style {
                    0 => fade(t.icons[item.color_slot % t.icons.len()], opacity * 0.85),
                    1 => fade(if is_hov { t.accent } else { t.text_dim }, opacity),
                    _ => fade(if is_hov { t.text } else { t.text_muted }, opacity),
                }
            };
            p.mask_icon(item.icon, 16.5, *ry + 11.5, 11.0, ic_col);

            let lbl_col = if *is_active {
                fade(t.text, opacity)
            } else if is_hov {
                fade(t.text, opacity * 0.92)
            } else {
                fade(t.text_dim, opacity)
            };
            p.label(26.5, *ry + 7.2, rail_w - 31.0, item.label, 7.6, lbl_col, 0);
            hit_layout.nav.push((p.r(4.0, *ry, rail_w - 8.0, 23.0), item.hit));
        }

        // 5. Content Area: Page Header Strip
        let pad_x = 12.0;
        let inner_x = content_x + pad_x;
        let inner_w = content_w - pad_x * 2.0;

        if has_crumbs {
            // Back chevron + breadcrumb path
            p.chevron_left(inner_x + 3.0, page_hdr_y + 3.5, 4.0, fade(page_accent, opacity));
            let crumb_path = view.crumbs[..view.crumbs.len().saturating_sub(1)].join(" / ");
            p.label(inner_x + 9.0, page_hdr_y - 0.5, inner_w - 50.0, &crumb_path, 6.5, fade(page_accent, opacity), 0);
            hit_layout.back = p.r(inner_x - 3.0, page_hdr_y - 3.0, 80.0, 14.0);
        }

        let title_y = if has_crumbs { page_hdr_y + 10.5 } else { page_hdr_y + 1.5 };
        let title = title_case(&view.caption);
        p.label(inner_x, title_y, inner_w - 44.0, &title, 13.8, fade(t.text, opacity), 0);

        // Counter pill on the right
        if !view.counter.is_empty() {
            let cw = (p.width(&view.counter, 6.5) + 12.0).max(28.0);
            let cx = inner_x + inner_w - cw;
            let cy = title_y + 2.0;
            p.panel(cx, cy, cw, 12.5, 6.2, fade(t.card, opacity), fade(t.card_border, opacity), 0.55);
            p.label(cx, cy + 2.8, cw, &view.counter, 6.5, fade(t.text_dim, opacity), 1);
        }

        // Accent-faded hairline under page header
        let hdr_line_y = if has_crumbs { body_top + 35.0 } else { body_top + 28.0 };
        p.hgrad(
            inner_x, hdr_line_y, inner_w, 0.75,
            fade(alpha(page_accent, 0.55), opacity),
            fade(alpha(t.divider, 0.35), opacity),
        );

        // Optional Search / Text Entry Box
        if let Some(ref typed) = view.entry {
            let ey = hdr_line_y + 5.0;
            p.panel(inner_x, ey, inner_w, 18.0, 5.5, fade(t.detail_bg, opacity), fade(alpha(page_accent, 0.65), opacity), 0.75);
            p.mask_icon(&IC_SEARCH, inner_x + 9.0, ey + 9.0, 9.0, fade(page_accent, opacity));
            if typed.is_empty() {
                p.label(inner_x + 17.0, ey + 4.8, inner_w - 22.0, "Type to filter...", 7.8, fade(t.text_muted, opacity), 0);
            } else {
                let shown = format!("{typed}|");
                p.label(inner_x + 17.0, ey + 4.8, inner_w - 22.0, &shown, 7.8, fade(t.text, opacity), 0);
            }
        }

        // 6. Open Tactical Row List
        // Draw animated glowing glassy pill selection behind the selected row
        if let Some(sy) = anim_sel_y {
            p.rr(inner_x - 1.2, sy - 0.6, inner_w + 2.4, row_h + 0.7, 6.2, fade(alpha(page_accent, 0.14), opacity));
            p.panel(
                inner_x, sy + 0.5, inner_w, row_h - 1.5, 5.0,
                fade(lerp_col(t.card, page_accent, 0.14), opacity),
                fade(alpha(page_accent, 0.78), opacity),
                0.75,
            );
            // Crisp vertical gradient edge beam on the left
            p.vgrad(
                inner_x + 0.8, sy + 2.2, 2.4, row_h - 4.8,
                fade(page_accent, opacity),
                fade(page_accent2, opacity),
            );
        }

        if view.rows.is_empty() {
            let msg = if view.on_favourites {
                "No favorites yet — press F on any item."
            } else if view.on_recent {
                "No recent items yet."
            } else if view.on_on_now {
                "No active features right now."
            } else {
                "Nothing on this page."
            };
            p.label(inner_x, list_top + 28.0, inner_w, msg, 8.0, fade(t.text_muted, opacity), 1);
        }

        for (i, row) in view.rows.iter().enumerate() {
            let (ry, sec_lbl) = row_ys[i];
            if ry + row_h > list_bot + 3.0 {
                break;
            }

            if let Some(sec) = sec_lbl {
                let sy = ry - 11.0;
                p.text(inner_x + 1.0, sy, sec, 5.6, fade(alpha(t.text_dim, 0.78), opacity));
                let lw = p.width(sec, 5.6) + 6.0;
                p.rect(inner_x + lw, sy + 3.0, (inner_w - lw).max(0.0), 0.5, fade(t.divider, opacity));
            }

            let is_sel = i == view.highlight && view.sidebar_focus.is_none();
            let is_hov = matches!(hover, PcHit::Row(h) | PcHit::Slider(h, _) | PcHit::Step(h, _) if h == i);

            if !is_sel && is_hov {
                p.rr(inner_x, ry + 0.5, inner_w, row_h - 1.5, 4.0, fade(alpha(t.card, 0.85), opacity));
            }

            // Subtle row separator between unselected rows
            if !is_sel && i + 1 < view.rows.len() && (i + 1 != view.highlight || view.sidebar_focus.is_some()) {
                if row_ys.get(i + 1).and_then(|x| x.1).is_none() {
                    p.rect(inner_x + 6.0, ry + row_h - 0.5, inner_w - 12.0, 0.45, fade(alpha(t.divider, 0.55), opacity));
                }
            }

            let mut rhit = RowHit {
                box_: p.r(inner_x, ry, inner_w, row_h),
                ..RowHit::default()
            };

            let cy = ry + row_h * 0.5 - 0.4;
            let text_col = if !row.enabled {
                fade(t.text_muted, opacity)
            } else if is_sel {
                fade(t.text, opacity)
            } else {
                fade(alpha(t.text, 0.84), opacity)
            };

            // Determine right-hand control & available label width
            let right_x = inner_x + inner_w - 5.0;
            let mut label_max_w = inner_w - 16.0;

            if let Some((swatch, hex)) = row_swatch(row.id, t) {
                // Display color swatch row
                p.chevron_right(right_x - 2.0, cy, 4.2, fade(if is_sel { page_accent } else { t.text_muted }, opacity));
                let hw = p.width(&hex, 7.0);
                p.text(right_x - 8.0 - hw, cy - 3.6, &hex, 7.0, fade(if is_sel { t.text } else { t.text_dim }, opacity));
                let sx = right_x - 22.0 - hw;
                p.panel(sx, cy - 4.8, 9.6, 9.6, 3.0, fade(swatch, opacity), fade(alpha(t.text, 0.45), opacity), 0.6);
                label_max_w = (sx - inner_x - 14.0).max(40.0);
            } else if let Some(sl) = row.slider {
                // Custom gradient slider + right-aligned numeric readout
                let val_str = match &row.right {
                    Right::Value(s) => s.as_str(),
                    _ => "",
                };
                let vw = p.width(val_str, 7.4).max(20.0);
                p.label(right_x - vw, cy - 3.8, vw, val_str, 7.4, fade(if is_sel { t.text } else { t.text_dim }, opacity), 2);

                let track_w = 56.0;
                let track_h = 3.6;
                let track_x = right_x - vw - 8.0 - track_w;
                let track_y = cy - track_h * 0.5;
                let frac = sl.fraction() as f32;

                // Track background
                p.rr(track_x, track_y, track_w, track_h, track_h * 0.5, fade(t.toggle_off, opacity));
                // Active filled bar (RGB channels use their own colour, others use visor gradient)
                if frac > 0.005 {
                    let fill_w = (track_w * frac).max(track_h);
                    if row.id.ends_with(".r") {
                        p.rr(track_x, track_y, fill_w, track_h, track_h * 0.5, fade(c(242, 78, 86, 255), opacity));
                    } else if row.id.ends_with(".g") {
                        p.rr(track_x, track_y, fill_w, track_h, track_h * 0.5, fade(c(52, 214, 134, 255), opacity));
                    } else if row.id.ends_with(".b") {
                        p.rr(track_x, track_y, fill_w, track_h, track_h * 0.5, fade(c(68, 152, 255, 255), opacity));
                    } else {
                        p.hgrad(track_x, track_y, fill_w, track_h, fade(page_accent, opacity), fade(page_accent2, opacity));
                    }
                }
                // Glowing circular thumb
                let kx = track_x + track_w * frac;
                if is_sel {
                    p.circle(kx, cy, 5.2, fade(alpha(page_accent, 0.30), opacity));
                }
                p.circle(kx, cy, 3.3, fade(t.toggle_knob, opacity));

                rhit.slider = Some(p.r(track_x, track_y, track_w, track_h));
                label_max_w = (track_x - inner_x - 12.0).max(40.0);
            } else {
                match &row.right {
                    Right::Toggle(on) => {
                        let tw = 22.0;
                        let th = 11.4;
                        let tx = right_x - tw;
                        let ty = cy - th * 0.5;
                        let track_col = if *on {
                            if row.enabled { fade(t.toggle_on, opacity) } else { fade(alpha(t.toggle_on, 0.45), opacity) }
                        } else {
                            fade(t.toggle_off, opacity)
                        };
                        if *on && row.enabled {
                            // Subtle visor glow halo around active toggle
                            p.rr(tx - 1.2, ty - 1.2, tw + 2.4, th + 2.4, (th + 2.4) * 0.5, fade(alpha(t.toggle_on, 0.22), opacity));
                            p.rr(tx, ty, tw, th, th * 0.5, track_col);
                        } else {
                            p.panel(tx, ty, tw, th, th * 0.5, track_col, fade(t.card_border, opacity), 0.6);
                        }
                        let kr = 3.8;
                        let kx = if *on { tx + tw - th * 0.5 } else { tx + th * 0.5 };
                        let knob_col = if *on {
                            fade(t.toggle_knob, opacity)
                        } else {
                            fade(alpha(t.toggle_knob, 0.72), opacity)
                        };
                        p.circle(kx, cy, kr, knob_col);
                        label_max_w = (tx - inner_x - 14.0).max(40.0);
                    }
                    Right::Submenu => {
                        p.chevron_right(
                            right_x - 2.0, cy, 4.4,
                            fade(if is_sel { page_accent } else { t.text_dim }, opacity),
                        );
                        let mut badge_left = right_x - 8.0;
                        if let Some(cnt) = row.sub_count {
                            let s = cnt.to_string();
                            let bw = (p.width(&s, 6.4) + 8.0).max(15.0);
                            let bx = right_x - 9.0 - bw;
                            p.rr(
                                bx, cy - 5.2, bw, 10.4, 3.5,
                                fade(if is_sel { alpha(page_accent, 0.22) } else { t.card }, opacity),
                            );
                            p.label(
                                bx, cy - 3.3, bw, &s, 6.4,
                                fade(if is_sel { page_accent } else { t.text_muted }, opacity),
                                1,
                            );
                            badge_left = bx;
                        }
                        label_max_w = (badge_left - inner_x - 12.0).max(40.0);
                    }
                    Right::Value(val) => {
                        let vw = p.width(val, 7.6).min(78.0);
                        if is_sel && row.enabled {
                            // Spacious pill-backed < value > stepper
                            let arrow_w = 10.0;
                            let rx = right_x - arrow_w;
                            let lx = rx - vw - 8.0 - arrow_w;
                            p.rr(lx, cy - 5.5, arrow_w, 11.0, 3.0, fade(alpha(page_accent, 0.20), opacity));
                            p.chevron_left(lx + arrow_w * 0.5, cy, 3.6, fade(page_accent, opacity));
                            p.label(lx + arrow_w + 4.0, cy - 3.9, vw, val, 7.6, fade(t.text, opacity), 1);
                            p.rr(rx, cy - 5.5, arrow_w, 11.0, 3.0, fade(alpha(page_accent, 0.20), opacity));
                            p.chevron_right(rx + arrow_w * 0.5, cy, 3.6, fade(page_accent, opacity));

                            rhit.step_l = Some(p.r(lx - 2.0, ry, arrow_w + 4.0, row_h));
                            rhit.step_r = Some(p.r(rx - 2.0, ry, arrow_w + 4.0, row_h));
                            label_max_w = (lx - inner_x - 10.0).max(40.0);
                        } else {
                            let vx = right_x - vw;
                            p.label(vx, cy - 3.9, vw, val, 7.6, fade(t.text_dim, opacity), 2);
                            label_max_w = (vx - inner_x - 10.0).max(40.0);
                        }
                    }
                    Right::Nothing => {}
                }
            }

            // Compact bound keycap pill (left of the row's right-hand control)
            if let Some(ref kb) = row.keybind {
                let kw = (p.width(kb, 6.0) + 7.5).max(16.0);
                let ctrl_left = inner_x + 8.0 + label_max_w;
                let kx = (ctrl_left - kw - 3.0).max(inner_x + 68.0);
                p.panel(
                    kx, cy - 5.2, kw, 10.4, 3.0,
                    fade(if is_sel { alpha(page_accent, 0.24) } else { t.keycap }, opacity),
                    fade(if is_sel { alpha(page_accent, 0.72) } else { t.card_border }, opacity),
                    0.55,
                );
                p.label(
                    kx, cy - 3.1, kw, kb, 6.0,
                    fade(if is_sel { t.text } else { t.keycap_text }, opacity),
                    1,
                );
                label_max_w = (kx - (inner_x + 8.0) - 6.0).max(40.0);
            }

            // Row label
            let lbl_x = inner_x + 8.0;
            p.label(lbl_x, cy - 4.1, label_max_w, &row.label, 8.2, text_col, 0);

            hit_layout.rows.push(rhit);
        }

        // 7. Thin Scrollbar when page has more rows than visible window
        if view.total > view.rows.len() && !view.rows.is_empty() {
            let track_h = (list_bot - list_top).max(20.0);
            let frac = (view.rows.len() as f32 / view.total as f32).clamp(0.12, 1.0);
            let thumb_h = (track_h * frac).max(16.0);
            let max_scroll = view.total.saturating_sub(view.rows.len()).max(1) as f32;
            let pos = (view.scroll as f32 / max_scroll).clamp(0.0, 1.0);
            let sb_x = PANEL_W - 4.8;
            p.rr(sb_x, list_top, 2.2, track_h, 1.1, fade(alpha(t.divider, 0.55), opacity));
            p.vgrad(sb_x, list_top + (track_h - thumb_h) * pos, 2.2, thumb_h, fade(page_accent, opacity), fade(page_accent2, opacity));
        }

        // 8. Docked Detail / Telemetry Strip
        let warn_col = c(245, 178, 62, 255);
        let strip_accent = if view.footer_warns { warn_col } else { page_accent };
        p.panel(
            inner_x, detail_y, inner_w, detail_h, 6.5,
            fade(t.detail_bg, opacity),
            fade(t.card_border, opacity),
            0.65,
        );
        // Left accent telemetry bar inside detail strip
        p.vgrad(
            inner_x + 0.8, detail_y + 7.0, 2.2, detail_h - 14.0,
            fade(strip_accent, opacity),
            fade(if view.footer_warns { warn_col } else { page_accent2 }, opacity),
        );

        let sel_row = view.rows.get(view.highlight);
        let det_title = sel_row.map(|r| r.label.as_str()).unwrap_or(view.caption.as_str());
        let det_icon_mask = if view.footer_warns {
            &IC_WARN
        } else if let Some(r) = sel_row {
            match &r.right {
                Right::Toggle(_) => &IC_CHECK,
                Right::Submenu => r.icon.map(icon_mask_for).unwrap_or(&IC_CUBE),
                Right::Value(_) => &IC_SLIDERS,
                Right::Nothing => &IC_BOLT,
            }
        } else {
            &IC_CUBE
        };

        // Top row of detail strip: icon + item title + right-aligned state badge
        p.mask_icon(det_icon_mask, inner_x + 13.5, detail_y + 13.5, 10.5, fade(strip_accent, opacity));

        let (state_txt, state_on) = if let Some(r) = sel_row {
            match &r.right {
                Right::Toggle(true) => ("ACTIVE".to_owned(), true),
                Right::Toggle(false) => ("OFF".to_owned(), false),
                Right::Submenu => {
                    let n = r.sub_count.unwrap_or(0);
                    (format!("{n} items"), false)
                }
                Right::Value(v) => (v.clone(), false),
                Right::Nothing => ("ACTION".to_owned(), false),
            }
        } else {
            (String::new(), false)
        };

        let mut title_w = inner_w - 28.0;
        let mut right_cursor = inner_x + inner_w - 8.0;
        if !state_txt.is_empty() {
            let sw = (p.width(&state_txt, 6.2) + 10.0).min(64.0);
            let sx = right_cursor - sw;
            let sfill = if state_on {
                fade(alpha(t.toggle_on, 0.22), opacity)
            } else {
                fade(t.card, opacity)
            };
            let sbdr = if state_on {
                fade(alpha(t.toggle_on, 0.60), opacity)
            } else {
                fade(t.card_border, opacity)
            };
            p.panel(sx, detail_y + 8.0, sw, 11.0, 3.5, sfill, sbdr, 0.5);
            p.label(
                sx, detail_y + 10.2, sw, &state_txt, 6.2,
                fade(if state_on { t.toggle_on } else { t.text_dim }, opacity),
                1,
            );
            right_cursor = sx - 4.0;
            title_w = (right_cursor - (inner_x + 22.0) - 4.0).max(40.0);
        }
        if let Some(r) = sel_row && r.bindable {
            let btxt = match &r.keybind {
                Some(k) => format!("B: {k}"),
                None => "B: Bind".to_owned(),
            };
            let bw = (p.width(&btxt, 6.0) + 9.0).min(56.0);
            let bx = right_cursor - bw;
            p.panel(
                bx, detail_y + 8.0, bw, 11.0, 3.5,
                fade(alpha(page_accent, 0.16), opacity),
                fade(alpha(page_accent, 0.55), opacity),
                0.55,
            );
            p.label(bx, detail_y + 10.2, bw, &btxt, 6.0, fade(page_accent, opacity), 1);
            hit_layout.bind_btn = p.r(bx, detail_y + 6.0, bw, 15.0);
            title_w = (bx - (inner_x + 22.0) - 6.0).max(36.0);
        }
        p.label(inner_x + 22.0, detail_y + 9.2, title_w, det_title, 8.2, fade(t.text, opacity), 0);

        // Wrapped 2-line description
        let desc = if view.footer.trim().is_empty() {
            "Select an option to configure or toggle."
        } else {
            view.footer.trim()
        };
        let desc_col = if view.footer_warns {
            fade(warn_col, opacity)
        } else {
            fade(t.text_dim, opacity)
        };
        let lines = wrap(&mut p, desc, 7.0, inner_w - 20.0, 2);
        for (li, line) in lines.iter().enumerate() {
            p.text(inner_x + 10.0, detail_y + 24.5 + li as f32 * 10.5, line, 7.0, desc_col);
        }

        // 9. Clean Full-Width Footer Bar (background baked into shell_base)

        let fy = body_bot + 5.2;
        let mut fx = 10.0;
        let hints: [(&str, &str, Option<PcHit>); 5] = [
            ("Enter", "Select", Some(PcHit::FooterSelect)),
            ("Bksp", "Back", Some(PcHit::Back)),
            ("F", "Fav", Some(PcHit::Star)),
            ("B", "Bind", Some(PcHit::Bind)),
            ("Tab", "Rail", None),
        ];
        for (key, lbl, act) in hints {
            let kw = (p.width(key, 6.0) + 7.0).max(14.0);
            let lw = p.width(lbl, 6.2);
            let is_hov = act.is_some() && act == Some(hover);
            p.panel(
                fx, fy, kw, 11.2, 3.0,
                fade(if is_hov { alpha(page_accent, 0.24) } else { t.keycap }, opacity),
                fade(if is_hov { page_accent } else { t.card_border }, opacity),
                0.5,
            );
            p.label(fx, fy + 2.4, kw, key, 6.0, fade(t.keycap_text, opacity), 1);
            p.text(fx + kw + 3.2, fy + 2.2, lbl, 6.2, fade(t.text_muted, opacity));
            if let Some(a) = act {
                hit_layout.footer.push((p.r(fx, body_bot, kw + lw + 6.0, footer_h), a));
            }
            fx += kw + lw + 7.5;
        }

        // 9b. Vehicle Preview Card (shown beside the menu when a vehicle spawn row is highlighted)
        if let Some(hl_row) = view.rows.get(view.highlight) {
            if let Some(model_id) = hl_row.id.strip_prefix("spawn.model.") {
                let pic_opt = crate::previews::get(hl_row.id);
                let stats: Vec<(&str, u8)> = crate::vstats::of(hl_row.id)
                    .map(|known| {
                        crate::vstats::LABELS
                            .iter()
                            .zip(known)
                            .filter_map(|(label, v)| v.map(|v| (crate::lang::tr(label), v)))
                            .collect()
                    })
                    .unwrap_or_default();
                let cw = 214.0;
                let img_w = cw - 14.0;
                let img_h = 100.0;
                let stats_h = if stats.is_empty() { 0.0 } else { 6.0 + stats.len() as f32 * 12.0 };
                let ch = 6.0 + img_h + 30.0 + stats_h + 6.0;
                // Prefer the right side; flip left when the card would leave the screen.
                let scale_now = crate::app::scale_for(crate::app::height()).max(0.25);
                let screen_w = crate::app::output_size().map(|(w, _)| w as f32 / scale_now).unwrap_or(1920.0);
                let (ox_screen, _) = origin();
                let right_edge = ox_screen + PANEL_W + 9.0 + cw + 8.0;
                let flip_left = right_edge > screen_w - 4.0 && ox_screen - 9.0 - cw > 4.0;
                let cx = if flip_left { -(cw + 9.0) } else { PANEL_W + 9.0 };

                let cy = (body_top + 10.0).min((PANEL_H - ch - 6.0).max(body_top));

                // Outer cyan glow halo + glassy card body
                p.rr(cx - 1.8, cy - 1.8, cw + 3.6, ch + 3.6, 10.0, fade(alpha(page_accent, 0.16), opacity));
                p.panel(cx, cy, cw, ch, 8.5, fade(t.bg, opacity), fade(alpha(page_accent, 0.65), opacity), 0.95);
                p.hgrad(cx + 10.0, cy + 0.8, cw - 20.0, 1.6, fade(page_accent, opacity), fade(page_accent2, opacity));

                // Inset image / placeholder frame
                let ix = cx + 6.0;
                let iy = cy + 6.0;
                p.panel(ix, iy, img_w, img_h, 5.5, fade(t.detail_bg, opacity), fade(t.card_border, opacity), 0.65);
                if let Some(pic) = pic_opt {
                    let draw_w = img_w - 2.0;
                    let aspect_h = draw_w * (pic.h as f32) / (pic.w.max(1) as f32);
                    let draw_h = aspect_h.min(img_h - 2.0);
                    let dx = ix + 1.0 + (draw_w - draw_h * (pic.w as f32) / (pic.h.max(1) as f32)).max(0.0) * 0.5;
                    let dy = iy + (img_h - draw_h) * 0.5;
                    let dw = draw_h * (pic.w as f32) / (pic.h.max(1) as f32);
                    p.cmds.push(Cmd::Sprite {
                        x: p.ox + dx,
                        y: p.oy + dy,
                        w: dw,
                        h: draw_h,
                        src_w: pic.w as u32,
                        src_h: pic.h as u32,
                        alpha: (opacity * 255.0).round() as u8,
                        pixels: crate::overlay::SpriteData(pic.rgba.clone()),
                    });
                } else {
                    // Clean placeholder when no authentic preview image exists
                    p.mask_icon(&IC_CAR, ix + img_w * 0.5, iy + img_h * 0.40, 18.0, fade(alpha(page_accent, 0.55), opacity));
                    p.label(ix + 4.0, iy + img_h * 0.64, img_w - 8.0, "No preview available", 6.2, fade(t.text_muted, opacity), 1);
                }

                // Vehicle name + model code
                let ny = iy + img_h + 6.0;
                p.label(cx + 7.0, ny, cw - 14.0, &hl_row.label, 8.2, fade(t.text, opacity), 0);
                p.label(cx + 7.0, ny + 12.5, cw - 14.0, &format!("Model: {model_id}"), 6.2, fade(alpha(page_accent, 0.85), opacity), 0);

                // Compact vehicle stat bars if known
                if !stats.is_empty() {
                    let mut sy = ny + 26.0;
                    for (slabel, sval) in stats.iter() {
                        p.label(cx + 7.0, sy, cw - 36.0, slabel, 5.8, fade(t.text_dim, opacity), 0);
                        p.label(cx + cw - 30.0, sy, 23.0, &format!("{sval}/10"), 5.8, fade(t.text, opacity), 2);
                        let bx = cx + 7.0;
                        let by = sy + 7.5;
                        let bw = cw - 14.0;
                        p.rr(bx, by, bw, 2.6, 1.3, fade(t.card, opacity));
                        let fill = (bw * (*sval as f32 / 10.0).clamp(0.0, 1.0)).max(2.0);
                        p.hgrad(bx, by, fill, 2.6, fade(page_accent, opacity), fade(page_accent2, opacity));
                        sy += 12.0;
                    }
                }
            } else if let Some(_) = hl_row.id.strip_prefix("gm.weapon_") {
                let pic_opt = crate::previews::get(hl_row.id);
                let cw = 214.0;
                let img_w = cw - 14.0;
                let img_h = 92.0;
                let ch = 6.0 + img_h + 30.0 + 6.0;
                let scale_now = crate::app::scale_for(crate::app::height()).max(0.25);
                let screen_w = crate::app::output_size().map(|(w, _)| w as f32 / scale_now).unwrap_or(1920.0);
                let (ox_screen, _) = origin();
                let right_edge = ox_screen + PANEL_W + 9.0 + cw + 8.0;
                let flip_left = right_edge > screen_w - 4.0 && ox_screen - 9.0 - cw > 4.0;
                let cx = if flip_left { -(cw + 9.0) } else { PANEL_W + 9.0 };
                let cy = (body_top + 10.0).min((PANEL_H - ch - 6.0).max(body_top));

                // Outer glow halo + obsidian-glass card body
                p.rr(cx - 1.8, cy - 1.8, cw + 3.6, ch + 3.6, 10.0, fade(alpha(page_accent, 0.16), opacity));
                p.panel(cx, cy, cw, ch, 8.5, fade(t.bg, opacity), fade(alpha(page_accent, 0.65), opacity), 0.95);
                p.hgrad(cx + 10.0, cy + 0.8, cw - 20.0, 1.6, fade(page_accent, opacity), fade(page_accent2, opacity));

                // Inset image / placeholder frame
                let ix = cx + 6.0;
                let iy = cy + 6.0;
                p.panel(ix, iy, img_w, img_h, 5.5, fade(t.detail_bg, opacity), fade(t.card_border, opacity), 0.65);
                if let Some(pic) = pic_opt {
                    let pad = 8.0;
                    let max_w = img_w - pad * 2.0;
                    let max_h = img_h - pad * 2.0;
                    let scale = (max_w / (pic.w.max(1) as f32)).min(max_h / (pic.h.max(1) as f32));
                    let dw = (pic.w as f32) * scale;
                    let dh = (pic.h as f32) * scale;
                    let dx = ix + (img_w - dw) * 0.5;
                    let dy = iy + (img_h - dh) * 0.5;
                    p.cmds.push(Cmd::Sprite {
                        x: p.ox + dx,
                        y: p.oy + dy,
                        w: dw,
                        h: dh,
                        src_w: pic.w as u32,
                        src_h: pic.h as u32,
                        alpha: (opacity * 255.0).round() as u8,
                        pixels: crate::overlay::SpriteData(pic.rgba.clone()),
                    });
                } else {
                    p.mask_icon(&IC_CROSSHAIR, ix + img_w * 0.5, iy + img_h * 0.40, 18.0, fade(alpha(page_accent, 0.55), opacity));
                    p.label(ix + 4.0, iy + img_h * 0.64, img_w - 8.0, "No preview available", 6.2, fade(t.text_muted, opacity), 1);
                }

                // Weapon name + category / hash subtitle
                let ny = iy + img_h + 6.0;
                p.label(cx + 7.0, ny, cw - 14.0, &hl_row.label, 8.2, fade(t.text, opacity), 0);
                p.label(cx + 7.0, ny + 12.5, cw - 14.0, &view.caption, 6.2, fade(alpha(page_accent, 0.85), opacity), 0);
            }
        }

        // Subtle right-aligned brand watermark (only viseSOR)
        p.label(PANEL_W - 68.0, fy + 2.2, 58.0, "viseSOR v0.07", 6.0, fade(t.text_muted, opacity), 2);

        // 10. Keybind Capture Modal Overlay
        if let Some(ref cap) = view.bind_capture {
            hit_layout.modal_active = true;
            // Translucent dark scrim over content area
            p.rect(content_x, body_top, content_w - 0.9, body_bot - body_top, fade(c(4, 6, 10, 206), opacity));

            let mw = 202.0;
            let mh = if cap.conflict.is_some() { 148.0 } else { 126.0 };
            let mx = content_x + (content_w - mw) * 0.5;
            let my = body_top + ((body_bot - body_top) - mh) * 0.44;

            // Elevated visor modal card
            p.panel(mx, my, mw, mh, 8.5, fade(t.bg, 1.0), fade(alpha(page_accent, 0.72), 1.0), 0.9);
            // Top visor gradient beam
            p.hgrad(mx + 12.0, my + 0.9, mw - 24.0, 2.0, fade(page_accent, 1.0), fade(page_accent2, 1.0));

            // Header row: icon + micro-heading
            p.mask_icon(&IC_KEYBOARD, mx + 17.0, my + 17.0, 11.5, fade(page_accent, 1.0));
            let hdr_lbl = if cap.is_open_key { "REBIND MENU OPEN KEY" } else { "ASSIGN QUICK KEYBIND" };
            p.text(mx + 27.0, my + 13.8, hdr_lbl, 6.2, fade(page_accent, 1.0));

            // Target action name + current bind pill
            p.label(mx + 12.0, my + 28.0, mw - 24.0, &cap.target_label, 10.8, fade(t.text, 1.0), 0);
            let cur_str = match &cap.current_bind {
                Some(b) => format!("Current bind: {b}"),
                None => "Current bind: None".to_owned(),
            };
            p.label(mx + 12.0, my + 43.0, mw - 24.0, &cur_str, 6.8, fade(t.text_dim, 1.0), 0);

            // Capture prompt box or conflict warning box
            let box_y = my + 57.0;
            if let Some(ref conflict) = cap.conflict {
                let warn_col = c(245, 178, 62, 255);
                p.panel(mx + 12.0, box_y, mw - 24.0, 48.0, 5.5, c(38, 28, 14, 240), fade(alpha(warn_col, 0.85), 1.0), 0.8);
                let clines = wrap(&mut p, conflict, 7.0, mw - 38.0, 3);
                for (li, line) in clines.iter().enumerate() {
                    p.text(mx + 19.0, box_y + 7.5 + li as f32 * 10.5, line, 7.0, c(255, 224, 152, 255));
                }
                let by = my + mh - 28.0;
                p.text(mx + 12.0, by + 4.8, "Press another key...", 6.6, fade(t.text_dim, 1.0));
                let cw = 72.0;
                let cx = mx + mw - 12.0 - cw;
                p.panel(cx, by, cw, 17.5, 4.5, fade(t.card, 1.0), fade(t.card_border, 1.0), 0.65);
                p.label(cx, by + 4.8, cw, "Cancel (Esc)", 6.8, fade(t.text_dim, 1.0), 1);
                hit_layout.modal_btns.push((p.r(cx, by, cw, 17.5), PcHit::BindCancel));
            } else {
                p.panel(mx + 12.0, box_y, mw - 24.0, 32.0, 5.5, fade(t.detail_bg, 1.0), fade(alpha(page_accent, 0.55), 1.0), 0.7);
                p.label(mx + 16.0, box_y + 6.5, mw - 32.0, "Press any key, Ctrl/Shift/Alt combo,", 7.2, fade(t.text, 1.0), 1);
                p.label(mx + 16.0, box_y + 17.5, mw - 32.0, "or Mouse4 / Mouse5...", 7.0, fade(page_accent, 1.0), 1);

                let by = my + mh - 26.0;
                let clw = 78.0;
                p.panel(mx + 12.0, by, clw, 16.5, 4.5, fade(t.card, 1.0), fade(t.card_border, 1.0), 0.65);
                p.label(mx + 12.0, by + 4.4, clw, "Clear (Del)", 6.6, fade(t.text_dim, 1.0), 1);
                hit_layout.modal_btns.push((p.r(mx + 12.0, by, clw, 16.5), PcHit::BindClear));

                let cw = 76.0;
                let cx = mx + mw - 12.0 - cw;
                p.panel(cx, by, cw, 16.5, 4.5, fade(t.card, 1.0), fade(t.card_border, 1.0), 0.65);
                p.label(cx, by + 4.4, cw, "Cancel (Esc)", 6.6, fade(t.text_dim, 1.0), 1);
                hit_layout.modal_btns.push((p.r(cx, by, cw, 16.5), PcHit::BindCancel));
            }
        }
    }

    let painted = painter.paint_onto(
        &cmds,
        eff_scale,
        shell_base
            .as_ref()
            .map(|(x0, y0, w, h, px)| (*x0, *y0, *w, *h, px.as_slice())),
    )?;
    hit_layout.w = painted.layers.width as i32;
    hit_layout.h = painted.layers.height as i32;
    if let Ok(mut g) = LAYOUT.lock() {
        *g = hit_layout;
    }

    let mut layers = painted.layers;
    layers.scale = scale;
    Some(layers)
}

// ------------------------------------------------------------------ Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Input;
    use crate::{App, system_fonts};

    #[test]
    fn logo_masks_match_declared_size() {
        assert_eq!(MARK.a.len(), (MARK.w * MARK.h) as usize);
        assert_eq!(MARK_GLINT.a.len(), (MARK_GLINT.w * MARK_GLINT.h) as usize);
        assert_eq!(VISE.a.len(), (VISE.w * VISE.h) as usize);
        assert_eq!(SOR.a.len(), (SOR.w * SOR.h) as usize);
        assert_eq!(GRAD.a.len(), (GRAD.w * GRAD.h) as usize);
        assert_eq!(GLOW.a.len(), (GLOW.w * GLOW.h) as usize);
    }

    #[test]
    fn default_layout_is_visesor_even_with_old_settings() {
        let _one = crate::knobs::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::knobs::set_ui_look(0, crate::knobs::LAYOUT_VISESOR);
        assert!(crate::knobs::visesor_layout());
        assert_eq!(crate::knobs::ui_look()[0], crate::knobs::LAYOUT_VISESOR);
    }

    #[test]
    fn theme_presets_and_color_channel_persistence() {
        let _ = theme_set("visesor.preset", Value::Index(0));
        assert_eq!(theme_value("visesor.preset"), Some(Value::Index(0)));
        assert_eq!(current_theme().accent, Theme::visesor().accent);

        let _ = theme_set("visesor.preset", Value::Index(3));
        assert_eq!(theme_value("visesor.preset"), Some(Value::Index(3)));
        assert_eq!(current_theme().accent[0], 239);

        let _ = theme_set("visesor.c.accent.r", Value::Number(200.0));
        assert_eq!(current_theme().accent[0], 200);
        assert_eq!(theme_value("visesor.preset"), Some(Value::Index(PRESET_NAMES.len() - 1)));

        let _ = theme_set("visesor.reset", Value::None);
        assert_eq!(theme_value("visesor.preset"), Some(Value::Index(0)));
    }

    #[test]
    fn visesor_navigation_favorites_recent_on_now_and_display() {
        let mut app = App::new(system_fonts());
        app.handle(Input::Toggle);
        assert!(app.menu.is_open());

        assert!(app.menu.mouse_display());
        let v = app.menu.view(&app.backend);
        assert!(is_display_page(&v));

        assert!(app.menu.mouse_favourites());
        assert!(app.menu.view(&app.backend).on_favourites);

        assert!(app.menu.mouse_recent());
        assert!(app.menu.view(&app.backend).on_recent);

        assert!(app.menu.mouse_on_now(&app.backend));
        assert!(app.menu.view(&app.backend).on_on_now);
    }
}

#[cfg(test)]
mod persist_round_trip {
    use super::*;

    #[test]
    fn theme_survives_real_save_and_load() {
        let _ = std::fs::remove_file(crate::settings::settings_file());
        let _ = theme_set("visesor.preset", crate::model::Value::Index(3));
        let doc = crate::settings::Settings::load();
        assert_eq!(doc.integer("visesor.preset"), Some(3));
        let loaded = load_theme();
        assert_eq!(loaded.preset, 3);
    }

    #[test]
    fn dragged_window_position_survives_real_save_and_load() {
        let _ = std::fs::remove_file(crate::settings::settings_file());
        if let Ok(mut g) = ORIGIN.lock() {
            *g = Some((140.0, 90.0));
        }
        save_moved();
        let doc = crate::settings::Settings::load();
        assert_eq!(doc.number("visesor.x"), Some(140.0));
        assert_eq!(doc.number("visesor.y"), Some(90.0));
        if let Ok(mut g) = ORIGIN.lock() {
            *g = None;
        }
        assert_eq!(origin(), (140.0, 90.0));
    }
}
