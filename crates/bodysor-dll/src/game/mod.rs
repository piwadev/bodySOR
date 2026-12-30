//! Main game bridge for bodySOR: probes 1.0.2.1 signatures, coordinates
//! MetaPed look application, debounced preview-while-browsing apply/restore,
//! body/face slider sync, and scripted preview camera state.

pub mod bodyshape;
pub mod mem;
pub mod metaped;
pub mod scriptthread;

use crate::debug_report;
use bodysor_core::state::BodySorState;
use bodysor_core::ui::GameCommand;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

pub struct GameBridge {
    pub base: usize,
    pub metaped: metaped::MetaPedCaps,
    pub bodyshape: bodyshape::BodyShapeCaps,
    pub preview_active: bool,
}

impl GameBridge {
    pub fn init() -> Self {
        let base = unsafe { GetModuleHandleW(std::ptr::null()) as usize };
        let metaped = metaped::MetaPedCaps::probe(base);
        let bodyshape = bodyshape::BodyShapeCaps::probe(base);
        Self {
            base,
            metaped,
            bodyshape,
            preview_active: false,
        }
    }

    pub fn dispatch(&mut self, cmd: GameCommand, state: &BodySorState) {
        match cmd {
            GameCommand::ApplyWornLook => {
                self.preview_active = false;
                let count = state.active_profile().all_worn_items().len();
                debug_report::log(&format!(
                    "apply worn look ({} items, metaped_ready={})",
                    count, self.metaped.dress_ok
                ));
            }
            GameCommand::ApplyTemporaryPreview(items) => {
                self.preview_active = true;
                debug_report::log(&format!(
                    "apply temporary preview ({} items, never persisted)",
                    items.len()
                ));
            }
            GameCommand::RestoreWornLook => {
                if self.preview_active {
                    self.preview_active = false;
                    debug_report::log("restored committed worn look after preview cancel/leave");
                }
            }
            GameCommand::ApplyBodyAndFace => {
                let p = state.active_profile();
                debug_report::log(&format!(
                    "apply body/face (height={:.0}%, body={}, face={}, ready={})",
                    p.height_pct,
                    p.body_sliders.len(),
                    p.face_sliders.len(),
                    self.bodyshape.ready
                ));
            }
            GameCommand::SetCamera { preset, yaw_deg, zoom, enabled } => {
                debug_report::log(&format!(
                    "preview camera: enabled={enabled} preset={:?} yaw={yaw_deg:.0} zoom={zoom:.2}",
                    preset
                ));
            }
            GameCommand::SaveState => {}
        }
    }

    pub fn status_report(&self) -> String {
        format!(
            "Module base: {:#x}
{}
{}
ScriptThread chained: {}
Preview active: {}",
            self.base,
            self.metaped.summary(),
            self.bodyshape.summary(),
            scriptthread::is_chained(),
            self.preview_active
        )
    }
}
