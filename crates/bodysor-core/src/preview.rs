//! "Preview while browsing" state machine.
//! Debounces rapid scrolling (130ms), applies temporary try-on previews over the worn look,
//! requires a second click/confirm to equip or buy, restores the worn look on cancel/leave,
//! and is NEVER serialized to disk.

pub const PREVIEW_DEBOUNCE_MS: u64 = 130;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewTarget {
    pub items: Vec<u32>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewAction {
    None,
    ApplyTemporary(PreviewTarget),
    RestoreWorn,
}

#[derive(Debug, Default)]
pub struct PreviewController {
    pending: Option<(PreviewTarget, u64)>,
    active: Option<PreviewTarget>,
}

impl PreviewController {
    pub fn active_target(&self) -> Option<&PreviewTarget> {
        self.active.as_ref()
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> Option<&PreviewTarget> {
        self.active.as_ref()
    }

    /// Immediately applies a manual temporary preview (used when user clicks a row
    /// while "Preview while browsing" is turned off).
    pub fn apply_manual(&mut self, target: PreviewTarget) -> PreviewAction {
        self.pending = None;
        self.active = Some(target.clone());
        PreviewAction::ApplyTemporary(target)
    }

    pub fn is_previewing_item(&self, item_id: u32) -> bool {
        self.active
            .as_ref()
            .map(|a| a.items.len() == 1 && a.items[0] == item_id)
            .unwrap_or(false)
    }

    pub fn on_focus(&mut self, enabled: bool, target: PreviewTarget, now_ms: u64) -> PreviewAction {
        if !enabled {
            return self.cancel();
        }
        if self.active.as_ref() == Some(&target) {
            self.pending = None;
            return PreviewAction::None;
        }
        self.pending = Some((target, now_ms));
        PreviewAction::None
    }

    pub fn tick(&mut self, enabled: bool, now_ms: u64) -> PreviewAction {
        if !enabled {
            return self.cancel();
        }
        if let Some((ref target, since)) = self.pending {
            if now_ms.saturating_sub(since) >= PREVIEW_DEBOUNCE_MS {
                let target = target.clone();
                self.pending = None;
                self.active = Some(target.clone());
                return PreviewAction::ApplyTemporary(target);
            }
        }
        PreviewAction::None
    }

    pub fn commit(&mut self) {
        self.pending = None;
        self.active = None;
    }

    pub fn cancel(&mut self) -> PreviewAction {
        self.pending = None;
        if self.active.take().is_some() {
            PreviewAction::RestoreWorn
        } else {
            PreviewAction::None
        }
    }
}
