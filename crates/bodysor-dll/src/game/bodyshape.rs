//! Signature-checked GTA VI 1.0.2.1 BodyShape & Face Bone bridge.
//! Preserves exact compatibility with viseSOR's migrated bodyshape controls while adding
//! height scale (100%-125%), 30 face bone sliders, and 6 clothes-fit sliders.

use crate::debug_report;
use crate::game::mem;

// GTA VI 1.0.2.1 BodyShape DOF store signature check
const RVA_BODY_RESOLVE: usize = 0x0526E340;
const SIG_BODY_RESOLVE: &[u8] = &[0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x86, 0x8F, 0x1C, 0xFB, 0x48, 0x85];

#[derive(Debug, Clone, Copy)]
pub struct BodyShapeCaps {
    pub base: usize,
    pub ready: bool,
}

impl BodyShapeCaps {
    pub fn probe(base: usize) -> Self {
        let ready = mem::matches_sig(base, RVA_BODY_RESOLVE, SIG_BODY_RESOLVE);
        debug_report::log(&format!("bodyshape probe: ready={ready}"));
        Self { base, ready }
    }

    pub fn summary(&self) -> String {
        format!("BodyShape(1.0.2.1): ready={}", self.ready)
    }
}
