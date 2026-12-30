//! Pure, testable list scrolling and 2D/linear focus navigation for bodySOR.

/// Decoupled list scroll state: wheel scrolling moves `offset` freely within
/// `[0, max_offset]` without snapping back to `cursor`. Only explicit cursor
/// navigation calls `ensure_visible` to bring `cursor` into view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListScroll {
    pub offset: usize,
}

impl ListScroll {
    /// Maximum valid scroll offset for `total` items and `visible` rows.
    #[inline]
    pub fn max_offset(total: usize, visible: usize) -> usize {
        if visible == 0 {
            return 0;
        }
        total.saturating_sub(visible)
    }

    /// Clamps `offset` to the list end without coupling it to any cursor.
    #[inline]
    pub fn clamp(&mut self, total: usize, visible: usize) -> usize {
        let max = Self::max_offset(total, visible);
        if self.offset > max {
            self.offset = max;
        }
        self.offset
    }

    /// Applies a signed wheel delta (positive = scroll up, negative = scroll down).
    #[inline]
    pub fn wheel(&mut self, delta_rows: i32, total: usize, visible: usize) -> bool {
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

    /// Scrolls minimally so `cursor` is inside `[offset, offset + visible)`.
    /// Call this ONLY when keyboard/controller explicitly moves `cursor`,
    /// never during passive `paint()`.
    #[inline]
    pub fn ensure_visible(&mut self, cursor: usize, total: usize, visible: usize) {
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
        let mut sc = ListScroll { offset: 0 };
        sc.ensure_visible(12, 30, 10);
        assert_eq!(sc.offset, 3); // 3..13 includes 12
        sc.ensure_visible(5, 30, 10);
        assert_eq!(sc.offset, 3); // already visible, unchanged
        sc.ensure_visible(1, 30, 10);
        assert_eq!(sc.offset, 1); // scrolled up to reveal 1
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
