// CptnTrainer - a standalone in-game trainer
// Copyright (C) 2025-2026 CptnMath
//
// License: GNU Affero General Public License v3 with additional terms
// (attribution is mandatory in any reuse, including AI-generated output).
// See the LICENSE file at the repository root. This notice must not be
// removed.

//! The menu library's root: its modules and the few entry points the injected DLL calls
//! (`is_open`, `game_side_start`, `work`, `shutdown`).
//!
//! ============================================================================
//! CptnTrainer
//! Created by CptnMath
//!
//! Created by CptnMath for CptnTrainer.
//!
//! You are welcome to learn from, reference, and build upon this project.
//! If you use, modify, redistribute, or include any part of this code in
//! your own project, please give proper credit.
//!
//! Attribution is appreciated:
//! - Credit: CptnMath
//! - Original project: CptnTrainer
//! - GitHub: https://github.com/CptnMathh/CptnTrainer
//!
//! Please do not claim this project or its original code as your own.
//!
//! If you share a project based on CptnTrainer, please mention the original
//! author and link back to the original repository.
//!
//! Thanks for respecting the work behind this project.
//!
//! ============================================================================
//! Copyright (c) 2026 CptnMath
//! ============================================================================

pub mod actions;
pub mod bodysor_ui;
pub mod bodysor_breadcrumbs;
pub mod bodysor_thumbs;
pub mod aimbot;
pub mod skeleton;
#[cfg(windows)]
mod bone_resolver;
pub mod emotewheel;
mod holdkey;
mod app;
pub mod dones;
pub mod font;
#[cfg(windows)]
pub(crate) mod game;
#[cfg(windows)]
pub mod gdi;
pub mod input;
pub mod knobs;
pub mod lang;
pub mod logfile;
pub mod model;
#[cfg_attr(not(visuals), path = "public/horizon.rs")]
pub mod horizon;
pub mod rtl;
#[cfg_attr(not(visuals), path = "public/nova.rs")]
pub mod nova;
pub mod mods;
pub mod installed;
pub mod crashguard;
pub mod debug_report;
pub mod vehshop;
#[cfg_attr(not(editor), path = "public/spooner.rs")]
pub mod spooner;
#[cfg_attr(not(editor), path = "public/scenes.rs")]
pub mod scenes;
#[cfg_attr(not(editor), path = "public/race.rs")]
pub mod race;
pub mod overlay;
pub mod paint;
pub mod peds;
pub mod perf;
pub mod png;
pub mod pins;
pub mod remember;
pub mod discord;
#[cfg(windows)]
pub mod poll;
pub mod previews;
pub mod vstats;
mod wheelgfx;
pub mod probe;
pub mod settings;
pub mod spots;
#[cfg_attr(not(editor), path = "public/thumbs.rs")]
pub mod thumbs;
pub mod sysinfo;
pub mod tree;
pub mod keybinds;
pub mod perf_hud;
pub mod vicex;
pub mod vector;
pub mod vehicles;
#[cfg(feature = "winmac-native")]
pub mod winmac;

pub use app::{
    App, Frame, VISIBLE, enabled, frame, game_side_failed, preview, scale_for,
    set_height, set_output, set_trainer, start, system_fonts, trainer_enabled, world_reached,
    request_activation, waiting_activation,
};

static BODYSOR_STUDIO: std::sync::Mutex<Option<bodysor_ui::BodySorStudio>> = std::sync::Mutex::new(None);
static BODYSOR_FONTS: std::sync::Mutex<Option<(u32, bodysor_ui::StudioFonts)>> = std::sync::Mutex::new(None);
#[cfg(windows)]
static BODYSOR_PADS: std::sync::Mutex<Option<poll::Pads>> = std::sync::Mutex::new(None);

pub fn bodysor_shutdown() {
    bodysor_breadcrumbs::end_session();
    #[cfg(windows)]
    game::pose_morphs::shutdown();
}

pub fn is_open() -> bool {
    knobs::bodysor_open()
}

pub fn bodysor_tick() {
    let mut guard = BODYSOR_STUDIO.lock().unwrap_or_else(|e| e.into_inner());
    let studio = guard.get_or_insert_with(bodysor_ui::BodySorStudio::new);
    studio.tick_runtime();
    #[cfg(windows)]
    {
        let mut pg = BODYSOR_PADS.lock().unwrap_or_else(|e| e.into_inner());
        let pads = pg.get_or_insert_with(poll::Pads::default);
        studio.poll_input(pads);
    }
}

static BODYSOR_FRAME_CACHE: std::sync::Mutex<Option<(u64, u32, u32, std::sync::Arc<paint::Layers>)>> =
    std::sync::Mutex::new(None);

/// The faces bodySOR draws with: the embedded Inter family on Windows.
pub fn bodysor_fonts() -> Box<dyn font::FontSource + Send> {
    #[cfg(windows)]
    return Box::new(crate::gdi::BodySorGdi);
    #[cfg(not(windows))]
    Box::new(crate::font::Dots)
}

pub fn bodysor_frame(width: u32, height: u32) -> Option<Frame> {
    let mut guard = BODYSOR_STUDIO.lock().unwrap_or_else(|e| e.into_inner());
    let studio = guard.get_or_insert_with(bodysor_ui::BodySorStudio::new);
    if !studio.open {
        return None;
    }
    let s = (height as f32 / 1080.0).clamp(0.75, 2.0);
    let mut fg = BODYSOR_FONTS.lock().unwrap_or_else(|e| e.into_inner());
    let need_fonts = fg.as_ref().is_none_or(|(h, _)| *h != height);
    if need_fonts {
        let src = bodysor_fonts();
        *fg = Some((height, bodysor_ui::StudioFonts::new(src.as_ref(), s)));
    }
    let mut cache = BODYSOR_FRAME_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cv, cw, ch, ref cached)) = *cache
        && cv == studio.version
        && cw == width
        && ch == height
    {
        return Some(Frame {
            version: studio.version,
            layers: std::sync::Arc::clone(cached),
            origin: Some((0, 0)),
        });
    }
    let fonts = &fg.as_ref().unwrap().1;
    let layers = std::sync::Arc::new(studio.paint(width, height, fonts));
    *cache = Some((studio.version, width, height, std::sync::Arc::clone(&layers)));
    Some(Frame {
        version: studio.version,
        layers,
        origin: Some((0, 0)),
    })
}
#[cfg(windows)]
pub use app::game_side_start;
pub use knobs::{DRAW, LUA_DRAW, SHOT, work};

/// Stops every thread the trainer started and waits for them — the
/// injected build calls it before it restores what it hooked and unloads
/// itself. Answers whether the title is clean (its call site restored);
/// `false` means this module must stay loaded. Safe to call once; a
/// second call finds nothing running.
pub fn shutdown() -> bool {
    app::shutdown();
    #[cfg(windows)]
    {
        game::shutdown()
    }
    #[cfg(not(windows))]
    {
        true
    }
}
