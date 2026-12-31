/// Decoupled list scroll state. Once a renderer registers its geometry, the wheel,
/// trackpad and keyboard focus move a pixel target, and the drawn offset eases to it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ListScroll {
    /// Target position in whole rows, kept for callers that reset or inspect the list.
    pub offset: usize,
    pub row_h: i32,
    pub view_h: i32,
    pub total: usize,
    pub current_px: f32,
    pub target_px: f32,
    from_px: f32,
    started: Option<std::time::Instant>,
    synced: usize,
}

/// Smooth scrolling reaches its target in this many milliseconds.
pub const SCROLL_SETTLE_MS: f32 = 90.0;

impl ListScroll {
    /// Maximum valid scroll offset for `total` items and `visible` rows.
    #[inline]
    pub fn max_offset(total: usize, visible: usize) -> usize {
        if visible == 0 {
            return 0;
        }
        total.saturating_sub(visible)
    }

    pub fn max_px(&self) -> f32 {
        (self.total as f32 * self.row_h as f32 - self.view_h as f32).max(0.0)
    }

    pub fn is_animating(&self) -> bool {
        self.started.is_some()
    }

    /// Immediately returns to the top (switching pages, categories or filters).
    pub fn reset(&mut self) {
        self.offset = 0;
        self.synced = 0;
        self.current_px = 0.0;
        self.target_px = 0.0;
        self.from_px = 0.0;
        self.started = None;
    }

    fn sync_legacy(&mut self) {
        if self.row_h > 0 && self.offset != self.synced {
            let p = self.offset as f32 * self.row_h as f32;
            if self.offset == 0 {
                self.reset();
            } else {
                self.current_px = p;
                self.target_px = p;
                self.from_px = p;
                self.started = None;
                self.synced = self.offset;
            }
        }
    }

    fn store_target(&mut self, p: f32) {
        let p = p.clamp(0.0, self.max_px());
        if (p - self.target_px).abs() >= 0.01 {
            self.from_px = self.current_px;
            self.target_px = p;
            self.started = Some(std::time::Instant::now());
        }
        if self.row_h > 0 {
            self.offset = (self.target_px / self.row_h as f32).floor().max(0.0) as usize;
        }
        self.synced = self.offset;
    }

    /// Registers the geometry of the list about to be drawn.
    pub fn configure(&mut self, total: usize, row_h: i32, view_h: i32) {
        let row_h = row_h.max(1);
        let view_h = view_h.max(1);
        self.sync_legacy();
        if self.row_h == 0 {
            let p = self.offset as f32 * row_h as f32;
            self.current_px = p;
            self.target_px = p;
            self.from_px = p;
        } else if self.row_h != row_h {
            let k = row_h as f32 / self.row_h as f32;
            self.current_px *= k;
            self.target_px *= k;
            self.from_px *= k;
        }
        self.row_h = row_h;
        self.view_h = view_h;
        self.total = total;
        let max = self.max_px();
        self.target_px = self.target_px.clamp(0.0, max);
        self.current_px = self.current_px.clamp(0.0, max);
        self.from_px = self.from_px.clamp(0.0, max);
        self.offset = (self.target_px / row_h as f32).floor().max(0.0) as usize;
        self.synced = self.offset;
    }

    /// Moves the target by a pixel distance (positive = down). Returns true if it changed.
    pub fn wheel_px(&mut self, delta_px: f32) -> bool {
        self.sync_legacy();
        if self.row_h <= 0 {
            return false;
        }
        let prev = self.target_px;
        self.store_target(prev + delta_px);
        (self.target_px - prev).abs() >= 0.01
    }

    /// Advances the eased position. Returns true when a repaint is needed.
    pub fn tick(&mut self, now: std::time::Instant) -> bool {
        self.sync_legacy();
        let Some(start) = self.started else { return false };
        let t = now.saturating_duration_since(start).as_secs_f32() * 1000.0 / SCROLL_SETTLE_MS;
        if t >= 1.0 {
            self.current_px = self.target_px;
            self.started = None;
        } else {
            let t = t.max(0.0);
            let e = 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t);
            self.current_px = self.from_px + (self.target_px - self.from_px) * e;
        }
        true
    }

    /// Clamps `offset` to the list end without coupling it to any cursor.
    #[inline]
    pub fn clamp(&mut self, total: usize, visible: usize) -> usize {
        if self.row_h > 0 {
            self.configure(total, self.row_h, self.view_h);
            return self.offset;
        }
        let max = Self::max_offset(total, visible);
        if self.offset > max {
            self.offset = max;
        }
        self.offset
    }

    /// Applies a signed wheel delta (positive = scroll up, negative = scroll down).
    #[inline]
    pub fn wheel(&mut self, delta_rows: i32, total: usize, visible: usize) -> bool {
        if self.row_h > 0 {
            return self.wheel_px(-(delta_rows as f32) * self.row_h as f32);
        }
        let prev = self.offset;
        let max = Self::max_offset(total, visible);
        if delta_rows > 0 {
            self.offset = self.offset.saturating_sub(delta_rows as usize);
        } else if delta_rows < 0 {
            self.offset = self.offset.saturating_add((-delta_rows) as usize).min(max);
        }
        if self.offset > max {
            self.offset = max;
        }
        self.offset != prev
    }

    /// Scrolls minimally so `cursor` is fully inside the viewport.
    /// Call this ONLY when keyboard/controller explicitly moves `cursor`,
    /// never during passive `paint()`.
    #[inline]
    pub fn ensure_visible(&mut self, cursor: usize, total: usize, visible: usize) {
        if self.row_h > 0 {
            self.sync_legacy();
            if total == 0 {
                self.reset();
                return;
            }
            let c = cursor.min(total - 1);
            let top = c as f32 * self.row_h as f32;
            let bottom = top + self.row_h as f32;
            let mut p = self.target_px;
            if top < p {
                p = top;
            } else if bottom > p + self.view_h as f32 {
                p = bottom - self.view_h as f32;
            }
            self.store_target(p);
            return;
        }
        if visible == 0 || total == 0 {
            self.offset = 0;
            return;
        }
        let max = Self::max_offset(total, visible);
        let c = cursor.min(total - 1);
        if c < self.offset {
            self.offset = c;
        } else if c >= self.offset + visible {
            self.offset = (c + 1).saturating_sub(visible);
        }
        if self.offset > max {
            self.offset = max;
        }
    }
}

/// Axis-aligned rectangle for a focusable UI control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl FocusRect {
    #[inline]
    pub fn cx(self) -> i32 {
        (self.x0 + self.x1) / 2
    }

    #[inline]
    pub fn cy(self) -> i32 {
        (self.y0 + self.y1) / 2
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDir {
    Up,
    Down,
    Left,
    Right,
    Next,
    Prev,
}

/// Moves focus across `rects` in direction `dir`.
/// - `Next`/`Prev` walk linearly with wrap-around.
/// - `Up`/`Down`/`Left`/`Right` pick the nearest control in the requested
///   half-plane, strongly preferring aligned controls along the cross-axis.
///   Falls back to linear step for Up/Down if no spatial candidate exists.
pub fn move_focus(rects: &[FocusRect], current: Option<usize>, dir: NavDir) -> Option<usize> {
    let n = rects.len();
    if n == 0 {
        return None;
    }
    let cur = match current {
        Some(i) if i < n => i,
        _ => {
            return Some(match dir {
                NavDir::Prev | NavDir::Up => n - 1,
                _ => 0,
            });
        }
    };

    match dir {
        NavDir::Next => return Some((cur + 1) % n),
        NavDir::Prev => return Some((cur + n - 1) % n),
        _ => {}
    }

    let r = rects[cur];
    let rcx = r.cx();
    let rcy = r.cy();

    let mut best: Option<(i64, usize)> = None;
    for (i, c) in rects.iter().enumerate() {
        if i == cur {
            continue;
        }
        let dx = c.cx() - rcx;
        let dy = c.cy() - rcy;
        let (primary, cross) = match dir {
            NavDir::Up if dy < -2 => (-dy, dx.abs()),
            NavDir::Down if dy > 2 => (dy, dx.abs()),
            NavDir::Left if dx < -2 => (-dx, dy.abs()),
            NavDir::Right if dx > 2 => (dx, dy.abs()),
            _ => continue,
        };
        // Prefer same-row / same-column alignment (cross penalty x3).
        let score = i64::from(primary) + i64::from(cross) * 3;
        if best.is_none_or(|(bs, _)| score < bs) {
            best = Some((score, i));
        }
    }

    if let Some((_, idx)) = best {
        return Some(idx);
    }

    // Wrap fallback for Up/Down so keyboard lists always feel responsive.
    match dir {
        NavDir::Down => Some((cur + 1) % n),
        NavDir::Up => Some((cur + n - 1) % n),
        _ => Some(cur),
    }
}

/// Scroll minimally so a keyboard/controller focus target becomes visible.
pub fn focus_scroll(sc: &mut ListScroll, row: usize, total: usize, visible: usize) {
    sc.ensure_visible(row, total, visible);
}

/// Directional movement that does not wrap, used when leaving a list.
pub fn move_focus_directional(rects: &[FocusRect], current: usize, dir: NavDir) -> Option<usize> {
    let r = *rects.get(current)?;
    let mut best: Option<(i64, usize)> = None;
    for (i, c) in rects.iter().enumerate() {
        if i == current { continue; }
        let dy = c.cy() - r.cy();
        let primary = match dir {
            NavDir::Up if dy < 0 => -dy,
            NavDir::Down if dy > 0 => dy,
            _ => continue,
        };
        let score = i64::from(primary) + i64::from((c.cx() - r.cx()).abs()) * 3;
        if best.is_none_or(|(b, _)| score < b) {
            best = Some((score, i));
        }
    }
    best.map(|(_, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_scroll_does_not_snap_back_to_cursor() {
        let mut sc = ListScroll::default();
        let cursor = 0usize;
        // Wheel down 4 rows in a 30-item list with 10 visible rows
        assert!(sc.wheel(-4, 30, 10));
        assert_eq!(sc.offset, 4);
        // Passive clamp during paint must keep offset at 4 even though cursor is 0
        assert_eq!(sc.clamp(30, 10), 4);
        assert_eq!(cursor, 0);
        // Scrolling past end clamps cleanly to 20
        sc.wheel(-50, 30, 10);
        assert_eq!(sc.offset, 20);
        // Scrolling up past start clamps cleanly to 0
        sc.wheel(50, 30, 10);
        assert_eq!(sc.offset, 0);
    }

    #[test]
    fn ensure_visible_tracks_keyboard_cursor() {
        let mut sc = ListScroll::default();
        sc.ensure_visible(12, 30, 10);
        assert_eq!(sc.offset, 3); // 3..13 includes 12
        sc.ensure_visible(5, 30, 10);
        assert_eq!(sc.offset, 3); // already visible, unchanged
        sc.ensure_visible(1, 30, 10);
        assert_eq!(sc.offset, 1); // scrolled up to reveal 1
    }

    #[test]
    fn pixel_scroll_eases_and_reveals_partial_rows() {
        let mut sc = ListScroll::default();
        sc.configure(30, 50, 510);
        assert!(sc.wheel_px(23.0));
        assert_eq!(sc.target_px, 23.0);
        let start = sc.started.unwrap();
        sc.tick(start + std::time::Duration::from_millis(30));
        assert!(sc.current_px > 0.0 && sc.current_px < 23.0);
        sc.tick(start + std::time::Duration::from_millis(90));
        assert_eq!(sc.current_px, 23.0);
        assert!(!sc.is_animating());
        // Row 0 is partially hidden at the top: focusing it reveals its top edge.
        sc.ensure_visible(0, 30, 10);
        assert_eq!(sc.target_px, 0.0);
        sc.ensure_visible(10, 30, 10);
        assert_eq!(sc.target_px, 40.0);
        sc.wheel_px(100000.0);
        assert_eq!(sc.target_px, 30.0 * 50.0 - 510.0);
        sc.reset();
        assert_eq!(sc.current_px, 0.0);
    }

    #[test]
    fn focus_nav_spatial_and_linear() {
        let grid = [
            FocusRect { x0: 0, y0: 0, x1: 100, y1: 30 },   // 0: top-left
            FocusRect { x0: 110, y0: 0, x1: 210, y1: 30 }, // 1: top-right
            FocusRect { x0: 0, y0: 40, x1: 100, y1: 70 },  // 2: bottom-left
            FocusRect { x0: 110, y0: 40, x1: 210, y1: 70 },// 3: bottom-right
        ];
        assert_eq!(move_focus(&grid, None, NavDir::Down), Some(0));
        assert_eq!(move_focus(&grid, Some(0), NavDir::Right), Some(1));
        assert_eq!(move_focus(&grid, Some(1), NavDir::Down), Some(3));
        assert_eq!(move_focus(&grid, Some(3), NavDir::Left), Some(2));
        assert_eq!(move_focus(&grid, Some(2), NavDir::Up), Some(0));
        assert_eq!(move_focus(&grid, Some(3), NavDir::Next), Some(0));
        assert_eq!(move_focus(&grid, Some(0), NavDir::Prev), Some(3));
    }
}
