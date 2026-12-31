//! Shared clipped viewport for every smoothly scrolling list.

use bodysor_core::nav::ListScroll;
use crate::paint::Canvas;
use super::BodySorStudio;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListId {
    Items,
    Outfits,
    Sliders,
    Saved,
    Admin,
    Settings,
    Categories,
}

#[derive(Clone, Copy, Debug)]
pub struct ScrollView {
    pub first: usize,
    pub count: usize,
    pub top: i32,
    pub bottom: i32,
    pub pixel: i32,
    pub row_h: i32,
    pub position: f32,
    pub max: f32,
    pub fraction: f32,
    hit_start: usize,
    prev_clip: Option<(i32, i32)>,
}

impl ScrollView {
    pub fn y(&self, slot: usize) -> i32 {
        self.top + ((self.first + slot) as i32) * self.row_h - self.pixel
    }

    pub fn mouse_y(&self, my: i32) -> i32 {
        if my >= self.top && my < self.bottom { my } else { -100_000 }
    }
}

impl BodySorStudio {
    pub fn list_scroll_mut(&mut self, id: ListId) -> &mut ListScroll {
        match id {
            ListId::Items => &mut self.item_scroll,
            ListId::Outfits => &mut self.outfit_scroll,
            ListId::Sliders => &mut self.slider_scroll,
            ListId::Saved => &mut self.saved_scroll,
            ListId::Admin => &mut self.admin_scroll,
            ListId::Settings => &mut self.settings_scroll,
            ListId::Categories => &mut self.category_scroll,
        }
    }

    /// Starts drawing a list: only rows intersecting the viewport are returned,
    /// and all drawing is clipped to the viewport until `end_scroll_list`.
    pub fn begin_scroll_list(
        &mut self,
        cv: &mut Canvas,
        id: ListId,
        total: usize,
        row_h: i32,
        top: i32,
        height: i32,
    ) -> ScrollView {
        let row_h = row_h.max(1);
        let height = height.max(1);
        let hit_start = self.hits.len();
        let sc = self.list_scroll_mut(id);
        sc.configure(total, row_h, height);
        let pixel = sc.current_px.round() as i32;
        let first = if total == 0 { 0 } else { ((pixel / row_h).max(0) as usize).min(total) };
        let end = (((pixel + height + row_h - 1) / row_h).max(0) as usize).min(total);
        let max = sc.max_px();
        let view = ScrollView {
            first,
            count: end.saturating_sub(first),
            top,
            bottom: top + height,
            pixel,
            row_h,
            position: sc.current_px,
            max,
            fraction: if max > 0.0 { (sc.current_px / max).clamp(0.0, 1.0) } else { 0.0 },
            hit_start,
            prev_clip: cv.clip_y,
        };
        cv.clip_y = Some(match cv.clip_y {
            Some((a, b)) => (a.max(top), b.min(top + height)),
            None => (top, top + height),
        });
        if id != ListId::Categories {
            self.painted_list_clip = Some((top, top + height, hit_start, hit_start));
        }
        view
    }

    /// Ends the clipped list and trims its hit areas to what is actually visible.
    pub fn end_scroll_list(&mut self, cv: &mut Canvas, view: &ScrollView) {
        cv.clip_y = view.prev_clip;
        for h in &mut self.hits[view.hit_start..] {
            h.y0 = h.y0.max(view.top);
            h.y1 = h.y1.min(view.bottom);
            if h.y1 <= h.y0 {
                // Keep the control for keyboard focus bookkeeping, but make it unclickable.
                h.y0 = view.top;
                h.y1 = view.top;
            }
        }
        if let Some(c) = self.painted_list_clip.as_mut()
            && c.2 == view.hit_start
        {
            c.3 = self.hits.len();
        }
    }

    pub fn tick_smooth_scroll(&mut self, now: std::time::Instant) -> bool {
        let mut changed = false;
        for sc in [
            &mut self.item_scroll,
            &mut self.outfit_scroll,
            &mut self.slider_scroll,
            &mut self.saved_scroll,
            &mut self.admin_scroll,
            &mut self.settings_scroll,
            &mut self.category_scroll,
        ] {
            changed |= sc.tick(now);
        }
        changed
    }

    pub fn any_scroll_animating(&self) -> bool {
        [
            &self.item_scroll,
            &self.outfit_scroll,
            &self.slider_scroll,
            &self.saved_scroll,
            &self.admin_scroll,
            &self.settings_scroll,
            &self.category_scroll,
        ]
        .iter()
        .any(|s| s.is_animating())
    }
}

/// Vertical position of a scrollbar thumb for the current eased offset.
pub fn thumb_y(y: i32, h: i32, thumb_h: i32, offset: f32, max: f32) -> i32 {
    if max <= 0.0 {
        return y;
    }
    y + (((h - thumb_h).max(0) as f32) * (offset / max).clamp(0.0, 1.0)).round() as i32
}
