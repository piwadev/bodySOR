//! Signature-checked GTA VI 1.0.2.1 MetaPed integration ported from ACDevkit/Kerosene (MIT License).
//! Uses the game's temporary look inventory (0x01AD8D40 / 0x02772770 / 0x027993D0) and
//! RemoveMetaPedItem (0x019E50C0) so bodySOR NEVER mass-adds items to the game's own wardrobe pool.
//! Every routine's opening bytes are verified before any direct call is permitted.

use crate::debug_report;
use crate::game::mem;

// GTA VI 1.0.2.1 RVAs & byte signatures (from ACDevkit/Kerosene src/metaped.cpp)
const RVA_RESOLVE: usize = 0x0526E340;
const RVA_META: usize = 0x00FE83B0;
const RVA_REMOVE: usize = 0x027AB720;
const RVA_REMOVE_ITEM: usize = 0x019E50C0;
const RVA_NEW_INV: usize = 0x01AD8D40;
const RVA_ATTACH: usize = 0x01AD8A60;
const RVA_FILL: usize = 0x02772770;
const RVA_BUILD: usize = 0x027993D0;
const RVA_KEY: usize = 0x01A67930;
const RVA_RESIDENT: usize = 0x019E4DD0;
const RVA_REQUEST: usize = 0x007A0E80;
const RVA_RELEASE: usize = 0x00C3C670;

const SIG_RESOLVE: &[u8] = &[0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x86, 0x8F, 0x1C, 0xFB, 0x48, 0x85];
const SIG_META: &[u8] = &[0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00];
const SIG_REMOVE: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x85, 0xC9];
const SIG_REMOVE_ITEM: &[u8] = &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x44, 0x89, 0xC3, 0x89, 0xD6, 0x89, 0xCD, 0xE8];
const SIG_NEW_INV: &[u8] = &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE];
const SIG_ATTACH: &[u8] = &[0x41, 0xB0, 0x02, 0xE9, 0xA8, 0x03, 0x00, 0x00];
const SIG_FILL: &[u8] = &[0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xA8];
const SIG_BUILD: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x98, 0x00, 0x00, 0x00, 0x89, 0xCE];
const SIG_KEY: &[u8] = &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x44, 0x89, 0xC0, 0x44, 0x89, 0xC5];
const SIG_RESIDENT: &[u8] = &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE];
const SIG_REQUEST: &[u8] = &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x78, 0x4C, 0x89, 0xC8];
const SIG_RELEASE: &[u8] = &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x39, 0x00];

#[derive(Debug, Clone, Copy)]
pub struct MetaPedCaps {
    pub base: usize,
    pub resolve_ok: bool,
    pub meta_ok: bool,
    pub remove_ok: bool,
    pub remove_item_ok: bool,
    pub dress_ok: bool,
    pub streaming_ok: bool,
}

impl MetaPedCaps {
    pub fn probe(base: usize) -> Self {
        let resolve_ok = mem::matches_sig(base, RVA_RESOLVE, SIG_RESOLVE);
        let meta_ok = mem::matches_sig(base, RVA_META, SIG_META);
        let remove_ok = mem::matches_sig_or_detour(base, RVA_REMOVE, SIG_REMOVE, 10);
        let remove_item_ok = mem::matches_sig(base, RVA_REMOVE_ITEM, SIG_REMOVE_ITEM);
        let dress_ok = mem::matches_sig(base, RVA_NEW_INV, SIG_NEW_INV)
            && mem::matches_sig(base, RVA_ATTACH, SIG_ATTACH)
            && mem::matches_sig(base, RVA_FILL, SIG_FILL)
            && mem::matches_sig(base, RVA_BUILD, SIG_BUILD);
        let streaming_ok = mem::matches_sig(base, RVA_KEY, SIG_KEY)
            && mem::matches_sig(base, RVA_RESIDENT, SIG_RESIDENT)
            && mem::matches_sig(base, RVA_REQUEST, SIG_REQUEST)
            && mem::matches_sig(base, RVA_RELEASE, SIG_RELEASE);

        debug_report::log(&format!(
            "metaped probe: resolve={resolve_ok} meta={meta_ok} remove={remove_ok} remove_item={remove_item_ok} dress={dress_ok} streaming={streaming_ok}"
        ));
        Self {
            base,
            resolve_ok,
            meta_ok,
            remove_ok,
            remove_item_ok,
            dress_ok,
            streaming_ok,
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "MetaPed(1.0.2.1): resolve={} meta={} remove={} dress={} stream={}",
            self.resolve_ok, self.meta_ok, self.remove_ok, self.dress_ok, self.streaming_ok
        )
    }
}
