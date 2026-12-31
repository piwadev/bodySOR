//! Stable focus tracking across repaints and scrollable lists.

use bodysor_core::nav::{ListScroll, NavDir, move_focus};
use bodysor_core::ui::MainTab;

use super::theme::*;
use super::{BodySorStudio, FaceSubTab};

#[derive(Clone, Debug, Default)]
pub struct FocusRow {
    pub row: usize,
    pub hits: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct FocusState {
    pub rows: Vec<FocusRow>,
    pub context: String,
    pub content_start: usize,
    pub content_end: usize,
    pub modal_start: usize,
    pub pending_row: Option<(usize, usize)>,
    pub reset: bool,
    before_action: Option<HitAction>,
    before_row: Option<(usize, usize)>,
    active: bool,
}

fn same_control(a: &HitAction, b: &HitAction) -> bool {
    match (a, b) {
        (HitAction::DragSlider { target: x, .. }, HitAction::DragSlider { target: y, .. }) => {
            x == y
        }
        _ => format!("{a:?}") == format!("{b:?}"),
    }
}

impl BodySorStudio {
    pub fn focus_context(&self) -> String {
        format!("{:?}|{:?}|{}", self.tab, self.modal, self.open)
    }

    pub fn begin_focus_paint(&mut self) {
        let mut before_row = None;
        let mut before_action = None;
        if let Some(fi) = self.focused_hit {
            before_row = self.list_position(fi);
            before_action = self.hits.get(fi).map(|h| h.action.clone());
        }
        if self.focus_state.pending_row.is_some() {
            before_row = self.focus_state.pending_row.take();
            self.scroll_focus_row = before_row;
        } else if self.scroll_focus_row.is_some() {
            before_row = self.scroll_focus_row;
        }
        self.focus_state.before_row = before_row;
        self.focus_state.before_action = before_action;
        self.focus_state.rows.clear();
        self.focus_state.active = false;
    }

    pub fn begin_list_row(&mut self, row: usize) {
        self.end_list_rows();
        self.focus_state.rows.push(FocusRow {
            row,
            hits: vec![self.hits.len()],
        });
        self.focus_state.active = true;
    }

    pub fn end_list_rows(&mut self) {
        if !self.focus_state.active {
            return;
        }
        self.focus_state.active = false;
        if let Some(r) = self.focus_state.rows.last_mut() {
            let start = r.hits.first().copied().unwrap_or(0);
            let end = self.hits.len();
            let hits = &self.hits;
            r.hits = (start..end).collect();
            r.hits.sort_by_key(|&i| (hits[i].x0, hits[i].y0));
        }
        if self
            .focus_state
            .rows
            .last()
            .is_some_and(|r| r.hits.is_empty())
        {
            self.focus_state.rows.pop();
        }
    }

    /// Absolute list row and horizontal column of a focusable control.
    fn list_position(&self, fi: usize) -> Option<(usize, usize)> {
        self.focus_state
            .rows
            .iter()
            .find_map(|r| r.hits.iter().position(|&i| i == fi).map(|col| (r.row, col)))
    }

    fn hit_for_row(&self, row: usize, col: usize) -> Option<usize> {
        self.focus_state
            .rows
            .iter()
            .find(|r| r.row == row)
            .and_then(|r| r.hits.get(col.min(r.hits.len().saturating_sub(1))).copied())
    }

    pub fn default_content_focus(&self) -> Option<usize> {
        if self.modal != ModalKind::None {
            return self
                .hits
                .iter()
                .position(|h| matches!(h.action, HitAction::ConfirmModal));
        }
        let start = self.focus_state.content_start;
        let end = self.focus_state.content_end.min(self.hits.len());
        (start..end).next()
    }

    pub fn end_focus_paint(&mut self, cv: &mut crate::paint::Canvas) {
        let context = self.focus_context();
        let changed = context != self.focus_state.context;
        let previous = if !changed {
            let rows = &self.focus_state.rows;
            let before_row = self.focus_state.before_row;
            let same_list = self.focus_state_list_compatible();
            let _ = rows;
            if let Some((row, col)) = before_row.filter(|_| same_list) {
                self.hit_for_row(row, col).or_else(|| {
                    // The mouse wheel may have scrolled the focused row away.
                    let rows = &self.focus_state.rows;
                    let first = rows.first()?.row;
                    let last = rows.last()?.row;
                    self.hit_for_row(row.clamp(first, last), col)
                })
            } else {
                self.focus_state
                    .before_action
                    .as_ref()
                    .and_then(|a| self.hits.iter().position(|h| same_control(&h.action, a)))
            }
        } else {
            None
        };
        self.focused_hit = if self.focus_state.reset || changed {
            self.default_content_focus()
        } else {
            previous.or_else(|| self.default_content_focus())
        };
        if changed || self.focus_state.reset {
            self.scroll_focus_row = None;
        }
        if let Some((row, col)) = self.scroll_focus_row
            && let Some(hit) = self.hit_for_row(row, col)
        {
            self.focused_hit = Some(hit);
            self.scroll_focus_row = None;
            if self.modal == ModalKind::None {
                self.focus_changed_preview(hit);
            }
        }
        self.focus_state.reset = false;
        self.focus_state.context = context;
        self.focus_state.before_action = None;
        self.focus_state.before_row = None;
        self.list_context = self.current_list_context();

        if self.category_menu_open
            && let Some(next) = self.dropdown_focus
        {
            self.focused_hit = (self.focus_state.content_end..self.hits.len())
                .find(|&i| self.hits[i].action == HitAction::SelectCategory(next))
                .or(self.focused_hit);
        }

        if self.keyboard_focus_visible
            && let Some(fi) = self.focused_hit
            && let Some(hb) = self.hits.get(fi)
            && hb.x1 > hb.x0
            && hb.y1 > hb.y0
        {
            let prev_clip = cv.clip_y;
            if let Some((top, bottom, start, end)) = self.painted_list_clip
                && fi >= start
                && fi < end
            {
                cv.clip_y = Some((top, bottom));
            } else if self.category_menu_open
                && matches!(hb.action, HitAction::SelectCategory(_))
                && fi >= self.focus_state.content_end
                && let Some(clip) = self.category_clip
            {
                cv.clip_y = Some(clip);
            }
            let fw = (hb.x1 - hb.x0).max(1);
            let fh = (hb.y1 - hb.y0).max(1);
            let rad = (fh as f32 * 0.28).clamp(4.0, 12.0);
            if matches!(hb.action, HitAction::SelectTab(_)) {
                self.draw_sidebar_focus(cv, hb);
            } else {
                stroke_round(cv, hb.x0, hb.y0, fw, fh, rad, 1.2, [242, 240, 236, 120]);
            }
            cv.clip_y = prev_clip;
        }
    }

    fn current_list_context(&self) -> String {
        format!(
            "{:?}|{}|{:?}|{}|{:?}|{}|{:?}|{:?}",
            self.tab,
            self.category_idx,
            self.slider_subtab,
            self.body_group,
            self.face_subtab,
            self.face_section,
            self.outfits_subtab,
            self.admin_subtab
        )
    }

    fn focus_state_list_compatible(&self) -> bool {
        self.list_context == self.current_list_context()
    }

    pub fn active_scroll_mut(&mut self) -> Option<&mut ListScroll> {
        match self.tab {
            MainTab::Wardrobe
            | MainTab::Store
            | MainTab::Hairstyles
            | MainTab::Makeup
            | MainTab::Accessories => Some(&mut self.item_scroll),
            MainTab::FaceDetails => {
                if self.face_subtab == FaceSubTab::Morphs {
                    Some(&mut self.slider_scroll)
                } else {
                    Some(&mut self.item_scroll)
                }
            }
            MainTab::Outfits => Some(&mut self.outfit_scroll),
            MainTab::Body => Some(&mut self.slider_scroll),
            MainTab::SavedCharacters => Some(&mut self.saved_scroll),
            MainTab::Admin => Some(&mut self.admin_scroll),
            MainTab::Settings => Some(&mut self.settings_scroll),
            _ => None,
        }
    }

    fn move_to_list_row(&mut self, row: usize, col: usize) {
        let total = self.last_list_total;
        let visible = self.last_list_visible.max(1);
        // Always bring the whole focused row into view, including rows that are
        // only partly visible at the top or bottom edge.
        if let Some(sc) = self.active_scroll_mut() {
            bodysor_core::nav::focus_scroll(sc, row, total, visible);
        }
        if let Some(hit) = self.hit_for_row(row, col) {
            if self.focus_state.pending_row.is_none() {
                self.focused_hit = Some(hit);
                self.focus_changed_preview(hit);
                self.version = self.version.wrapping_add(1);
                return;
            }
        }
        self.focus_state.pending_row = Some((row, col));
        self.version = self.version.wrapping_add(1);
    }

    fn focus_changed_preview(&mut self, fi: usize) {
        let Some(hb) = self.hits.get(fi).cloned() else {
            return;
        };
        match hb.action {
            HitAction::SelectItemRow(idx) => {
                self.item_cursor = idx;
                let items = self.filtered_items_cached();
                if let Some(&id) = items.get(idx) {
                    self.trigger_focus_preview(id);
                }
            }
            HitAction::SelectOutfitRow(idx) => self.outfit_cursor = idx,
            _ => {}
        }
    }

    pub fn resolve_pending_list_preview(&mut self) {
        if let Some(fi) = self.focused_hit {
            self.focus_changed_preview(fi);
        }
    }

    pub fn step_focus(&mut self, dir: NavDir) {
        if self.modal == ModalKind::None && self.category_menu_open {
            let total = self.categories_for_tab().len() + 1;
            let cols = if total > 12 { 2 } else { 1 };
            let rows = total.div_ceil(cols);
            let current = self.dropdown_focus.or_else(|| {
                self.focused_hit.and_then(|fi| {
                    if fi < self.focus_state.content_end {
                        return None;
                    }
                    match self.hits.get(fi).map(|h| &h.action) {
                        Some(HitAction::SelectCategory(i)) => Some(*i),
                        _ => None,
                    }
                })
            });
            let next = match current {
                None => self.category_idx.min(total - 1),
                Some(cur) => {
                    let c = cur / rows;
                    let r = cur % rows;
                    match dir {
                        NavDir::Up => c * rows + r.saturating_sub(1),
                        NavDir::Down => (c * rows + (r + 1).min(rows - 1)).min(total - 1),
                        NavDir::Left => if c > 0 { (c - 1) * rows + r } else { cur },
                        NavDir::Right => if c + 1 < cols { ((c + 1) * rows + r).min(total - 1) } else { cur },
                        NavDir::Next => (cur + 1).min(total - 1),
                        NavDir::Prev => cur.saturating_sub(1),
                    }
                }
            };
            self.dropdown_focus = Some(next);
            self.category_scroll.ensure_visible(next % rows, rows, 1);
            if let Some(fi) = (self.focus_state.content_end..self.hits.len())
                .find(|&i| self.hits[i].action == HitAction::SelectCategory(next))
            {
                self.focused_hit = Some(fi);
            }
            self.version = self.version.wrapping_add(1);
            return;
        }
        if self.modal == ModalKind::None {
            let position = self
                .focus_state
                .pending_row
                .or(self.scroll_focus_row)
                .or_else(|| self.focused_hit.and_then(|fi| self.list_position(fi)));
            if let Some((row, col)) = position {
                let total = self.last_list_total;
                let vertical = match dir {
                    NavDir::Up => Some(false),
                    NavDir::Down => Some(true),
                    NavDir::Next => {
                        let last_col = self
                            .focus_state
                            .rows
                            .iter()
                            .find(|r| r.row == row)
                            .map_or(0, |r| r.hits.len().saturating_sub(1));
                        if row + 1 < total
                            && row == self.focus_state.rows.last().map_or(row, |r| r.row)
                            && col >= last_col
                        {
                            Some(true)
                        } else {
                            None
                        }
                    }
                    NavDir::Prev => {
                        if row > 0
                            && row == self.focus_state.rows.first().map_or(row, |r| r.row)
                            && col == 0
                        {
                            Some(false)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(down) = vertical {
                    if down && row + 1 < total {
                        let c = if dir == NavDir::Next { 0 } else { col };
                        self.move_to_list_row(row + 1, c);
                        return;
                    }
                    if !down && row > 0 {
                        let c = if dir == NavDir::Prev {
                            self.focus_state
                                .rows
                                .first()
                                .map_or(0, |r| r.hits.len().saturating_sub(1))
                        } else {
                            col
                        };
                        self.move_to_list_row(row - 1, c);
                        return;
                    }
                    // At a real end, leave the list instead of wrapping back into it.
                    if matches!(dir, NavDir::Up | NavDir::Down) {
                        let current = self.focused_hit;
                        let candidates: Vec<usize> = (0..self.hits.len())
                            .filter(|&i| self.list_position(i).is_none())
                            .collect();
                        let rects: Vec<_> = candidates
                            .iter()
                            .map(|&i| {
                                let h = &self.hits[i];
                                bodysor_core::nav::FocusRect {
                                    x0: h.x0,
                                    y0: h.y0,
                                    x1: h.x1,
                                    y1: h.y1,
                                }
                            })
                            .collect();
                        if let Some(cur) = current.and_then(|i| self.hits.get(i)) {
                            let mut all = rects;
                            all.push(bodysor_core::nav::FocusRect {
                                x0: cur.x0,
                                y0: cur.y0,
                                x1: cur.x1,
                                y1: cur.y1,
                            });
                            let idx = all.len() - 1;
                            let chosen = bodysor_core::nav::move_focus_directional(&all, idx, dir);
                            if let Some(c) = chosen {
                                self.focused_hit = Some(candidates[c]);
                                self.version = self.version.wrapping_add(1);
                            }
                        }
                        return;
                    }
                }
            }
        }

        // Modal navigation is confined to the modal's own controls.
        let indices: Vec<usize> = (0..self.hits.len())
            .filter(|&i| self.modal == ModalKind::None || i >= self.focus_state.modal_start)
            .collect();
        let rects: Vec<_> = indices
            .iter()
            .map(|&i| {
                let h = &self.hits[i];
                bodysor_core::nav::FocusRect {
                    x0: h.x0,
                    y0: h.y0,
                    x1: h.x1,
                    y1: h.y1,
                }
            })
            .collect();
        let current = self
            .focused_hit
            .and_then(|f| indices.iter().position(|&i| i == f));
        let next = move_focus(&rects, current, dir).map(|i| indices[i]);
        if next != self.focused_hit {
            self.focused_hit = next;
            if let Some(fi) = next {
                self.focus_changed_preview(fi);
            }
            self.version = self.version.wrapping_add(1);
        }
    }
}
