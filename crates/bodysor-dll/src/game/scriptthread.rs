//! Coexistence-safe PLAYER_PED_ID script-thread hook with 0xE9 detour chaining.
//! Works cleanly whether viseSOR loads before bodySOR or after bodySOR.

use crate::debug_report;
use crate::game::mem;
use std::sync::atomic::{AtomicBool, Ordering};

const EXPECT_PROLOGUE: u64 = u64::from_le_bytes([0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83]);

static CHAINED: AtomicBool = AtomicBool::new(false);

pub fn detect_existing_chain(handler_addr: usize) -> &'static str {
    if !mem::readable(handler_addr, 8) {
        return "unreadable";
    }
    let first8 = unsafe { core::ptr::read_unaligned(handler_addr as *const u64) };
    if first8 == EXPECT_PROLOGUE {
        CHAINED.store(false, Ordering::Relaxed);
        debug_report::log("scriptthread: stock PLAYER_PED_ID prologue detected (first hook)");
        "stock"
    } else if (first8 & 0xFF) == 0xE9 {
        CHAINED.store(true, Ordering::Relaxed);
        debug_report::log("scriptthread: existing 0xE9 detour detected (chaining alongside viseSOR/ViceHook)");
        "chained"
    } else {
        debug_report::log("scriptthread: unrecognized prologue; staying passive");
        "unknown"
    }
}

pub fn is_chained() -> bool {
    CHAINED.load(Ordering::Relaxed)
}
