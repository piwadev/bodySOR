//! Standalone left navigation panel. Background, glow, highlights and icons are
//! rasterised once per size and then composited from a small cache.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use bodysor_core::ui::MainTab;
use crate::font::Atlas;
use crate::paint::{Canvas, Colour};
use super::BodySorStudio;
use super::theme::*;

pub const SIDEBAR_SLIDE_MS: u64 = 140;

#[derive(Default)]
pub struct SidebarAnim {
    target: Option<usize>,
    from: f32,
    started: Option<Instant>,
    position: f32,
}

impl SidebarAnim {
    fn evaluate(&self, now: Instant) -> (f32, bool) {
        let to = self.target.unwrap_or(0) as f32;
        match self.started {
            Some(st) => {
                let t = (now.saturating_duration_since(st).as_secs_f32() * 1000.0 / SIDEBAR_SLIDE_MS as f32).clamp(0.0, 1.0);
                let e = 1.0 - (1.0 - t).powi(3);
                (self.from + (to - self.from) * e, t >= 1.0)
            }
            None => (to, true),
        }
    }

    /// Detects a page change at paint time without starting a frame-driven loop
    /// when the caller has not enabled animation.
    fn observe(&mut self, idx: usize, now: Instant) {
        match self.target {
            None => {
                self.target = Some(idx);
                self.position = idx as f32;
            }
            Some(prev) if prev != idx => {
                self.from = self.evaluate(now).0;
                self.position = self.from;
                self.target = Some(idx);
                self.started = Some(now);
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        if self.started.is_none() {
            return false;
        }
        let (p, done) = self.evaluate(now);
        self.position = p;
        if done {
            self.started = None;
        }
        true
    }

    pub fn settle(&mut self, idx: usize) {
        self.target = Some(idx);
        self.from = idx as f32;
        self.position = idx as f32;
        self.started = None;
    }
}

struct Sprite {
    w: i32,
    h: i32,
    // Premultiplied RGBA.
    px: Vec<u8>,
}

impl Sprite {
    fn new(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        Self { w, h, px: vec![0; (w * h * 4) as usize] }
    }

    #[inline]
    fn put(&mut self, x: i32, y: i32, c: Colour, cover: f32) {
        let a = c[3] as f32 / 255.0 * cover.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let at = ((y * self.w + x) * 4) as usize;
        let p = &mut self.px[at..at + 4];
        for k in 0..3 {
            p[k] = (c[k] as f32 * a + p[k] as f32 * (1.0 - a)).round().min(255.0) as u8;
        }
        p[3] = (255.0 * a + p[3] as f32 * (1.0 - a)).round().min(255.0) as u8;
    }
}

fn blit(cv: &mut Canvas, sp: &Sprite, x: i32, y: i32) {
    let x0 = x.max(0);
    let x1 = (x + sp.w).min(cv.w);
    let mut y0 = y.max(0);
    let mut y1 = (y + sp.h).min(cv.h);
    if let Some((a, b)) = cv.clip_y {
        y0 = y0.max(a);
        y1 = y1.min(b);
    }
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let fade = cv.fade as u32;
    for yy in y0..y1 {
        let src = (((yy - y) * sp.w + (x0 - x)) * 4) as usize;
        let dst = ((yy * cv.w + x0) * 4) as usize;
        let n = ((x1 - x0) * 4) as usize;
        let srow = &sp.px[src..src + n];
        let drow = &mut cv.px[dst..dst + n];
        for (s, d) in srow.chunks_exact(4).zip(drow.chunks_exact_mut(4)) {
            if s[3] == 0 {
                continue;
            }
            if fade == 255 && s[3] == 255 {
                d.copy_from_slice(s);
                continue;
            }
            let a = s[3] as u32 * fade / 255;
            let inv = 255 - a;
            for k in 0..4 {
                d[k] = ((s[k] as u32 * fade / 255) + (d[k] as u32 * inv + 127) / 255).min(255) as u8;
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Background(i32, i32, u32),
    Active(i32, i32, u32),
    Hover(i32, i32, u32),
}

struct Icon {
    w: i32,
    alpha: Vec<u8>,
}

#[derive(Default)]
struct Cache {
    sprites: HashMap<Key, Rc<Sprite>>,
    icons: HashMap<(usize, i32), Rc<Icon>>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

fn cached(key: Key, make: impl FnOnce() -> Sprite) -> Rc<Sprite> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(s) = c.sprites.get(&key) {
            return s.clone();
        }
        if c.sprites.len() >= 8 {
            c.sprites.clear();
        }
        let s = Rc::new(make());
        c.sprites.insert(key, s.clone());
        s
    })
}

#[inline]
fn sdf(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let hx = (x1 - x0) * 0.5;
    let hy = (y1 - y0) * 0.5;
    let r = r.min(hx).min(hy).max(0.0);
    let qx = (px - (x0 + hx)).abs() - (hx - r);
    let qy = (py - (y0 + hy)).abs() - (hy - r);
    if qx <= 0.0 || qy <= 0.0 {
        qx.max(qy) - r
    } else {
        (qx * qx + qy * qy).sqrt() - r
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] + (b[0] - a[0]) * t).round() as u8,
        (a[1] + (b[1] - a[1]) * t).round() as u8,
        (a[2] + (b[2] - a[2]) * t).round() as u8,
    ]
}

fn background(w: i32, h: i32, s: f32, pad: i32) -> Sprite {
    let mut sp = Sprite::new(w + pad * 2, h + pad * 2);
    let (x0, y0) = (pad as f32, pad as f32);
    let (x1, y1) = ((pad + w) as f32, (pad + h) as f32);
    let r = 14.0 * s;
    let deco_h = (230.0 * s).min(h as f32 * 0.30);
    for y in 0..sp.h {
        for x in 0..sp.w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let d = sdf(fx, fy, x0, y0, x1, y1, r);
            let lx = fx - x0;
            let ly = fy - y0;
            let nx = lx / w as f32;
            let ny = ly / h as f32;

            // Brighter glow along the left edge, especially near the top.
            let edge_strength = if lx < 0.0 {
                0.55 + 0.45 * (-((ny - 0.12) / 0.16).powi(2)).exp()
            } else {
                0.55
            };
            if d > -1.0 && d < pad as f32 {
                let g = (-d.max(0.0) / (3.6 * s)).exp() * (1.0 - d.max(0.0) / pad as f32);
                sp.put(x, y, [235, 24, 49, (150.0 * g * edge_strength) as u8], 1.0);
            }
            let inside = (0.5 - d).clamp(0.0, 1.0);
            if inside <= 0.0 {
                continue;
            }
            let top = (1.0 - ny * 2.2).max(0.0);
            let left = (1.0 - nx).clamp(0.0, 1.0);
            let c = mix([11.0, 11.0, 14.0], [22.0, 10.0, 14.0], top * (0.35 + 0.65 * left));
            sp.put(x, y, [c[0], c[1], c[2], 252], inside);

            if d > -12.0 * s {
                let inner = (-(-d).max(0.0) / (3.0 * s)).exp();
                sp.put(x, y, [220, 22, 46, (36.0 * inner * edge_strength) as u8], inside);
            }

            // Angled accent streaks, contained entirely in the bottom-left corner.
            let from_bottom = h as f32 - ly;
            if from_bottom < deco_h {
                // "/" diagonals: moving right moves the line upward.
                let v = from_bottom - lx * 0.95;
                let fade_x = (1.0 - lx / (w as f32 * 0.78)).clamp(0.0, 1.0);
                let fade_y = (1.0 - from_bottom / deco_h).clamp(0.0, 1.0);
                let glow = fade_x * fade_x * fade_y;
                if glow > 0.0 {
                    sp.put(x, y, [180, 12, 32, (70.0 * glow) as u8], inside);
                }
                let bands: [(f32, f32, f32, Colour); 5] = [
                    (-150.0, -30.0, 0.0, [190, 16, 38, 0]),
                    (-30.0, 44.0, 210.0, [226, 20, 43, 255]),
                    (54.0, 83.0, 145.0, [206, 18, 40, 255]),
                    (94.0, 108.0, 100.0, [190, 16, 36, 255]),
                    (120.0, 121.4, 95.0, [235, 65, 82, 255]),
                ];
                let vv = v / s - 0.0;
                for &(a, b, alpha, col) in bands.iter() {
                    if alpha <= 0.0 {
                        continue;
                    }
                    let cover = ((vv - a) * s / 1.38 + 0.5).clamp(0.0, 1.0)
                        * ((b - vv) * s / 1.38 + 0.5).clamp(0.0, 1.0);
                    if cover > 0.0 {
                        let fade = (fade_x.sqrt() * (0.35 + 0.65 * fade_y)).clamp(0.0, 1.0);
                        sp.put(x, y, [col[0], col[1], col[2], (alpha * fade) as u8], cover * inside);
                    }
                }
            }

            let border_w = (1.35 * s).max(1.1);
            let border = (0.5 - d).clamp(0.0, 1.0) - (0.5 - (d + border_w)).clamp(0.0, 1.0);
            if border > 0.0 {
                let b = if lx < w as f32 * 0.5 || ly < r || ly > h as f32 - r {
                    [232, 42, 64, 245]
                } else {
                    [170, 35, 52, 225]
                };
                sp.put(x, y, b, border);
            }
        }
    }
    sp
}

fn pill(w: i32, h: i32, s: f32, pad: i32, active: bool) -> Sprite {
    let mut sp = Sprite::new(w + pad * 2, h + pad * 2);
    let (x0, y0, x1, y1) = (pad as f32, pad as f32, (pad + w) as f32, (pad + h) as f32);
    let r = 10.0 * s;
    for y in 0..sp.h {
        for x in 0..sp.w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let d = sdf(fx, fy, x0, y0, x1, y1, r);
            let t = ((fx - x0) / w as f32).clamp(0.0, 1.0);
            if active && pad > 0 && d > -1.0 {
                let g = (-d.max(0.0) / (3.5 * s)).exp() * (1.0 - d.max(0.0) / pad as f32).max(0.0);
                sp.put(x, y, [230, 24, 48, (100.0 * g * (1.0 - 0.55 * t)) as u8], 1.0);
            }
            let inside = (0.5 - d).clamp(0.0, 1.0);
            if inside <= 0.0 {
                continue;
            }
            if active {
                let c = if t < 0.48 {
                    mix([205.0, 22.0, 43.0], [139.0, 13.0, 29.0], t / 0.48)
                } else {
                    mix([139.0, 13.0, 29.0], [61.0, 12.0, 22.0], (t - 0.48) / 0.52)
                };
                let shade = 1.0 - 0.10 * ((fy - y0) / h as f32).clamp(0.0, 1.0);
                sp.put(x, y, [(c[0] as f32 * shade) as u8, (c[1] as f32 * shade) as u8, (c[2] as f32 * shade) as u8, 255], inside);
                let bw = (1.1 * s).max(1.0);
                let border = inside - (0.5 - (d + bw)).clamp(0.0, 1.0);
                sp.put(x, y, [255, 75, 94, (190.0 - 100.0 * t) as u8], border);
            } else {
                sp.put(x, y, [48, 48, 54, 220], inside);
            }
        }
    }
    sp
}

// ---- Filled icons on a consistent 24 x 24 grid ----
#[inline]
fn circ(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> bool {
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}
#[inline]
fn seg(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> bool {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(0.0001)).clamp(0.0, 1.0);
    circ(x, y, ax + dx * t, ay + dy * t, r)
}
fn poly(x: f32, y: f32, p: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = p.len() - 1;
    for i in 0..p.len() {
        let (xi, yi) = p[i];
        let (xj, yj) = p[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}
fn rect(x: f32, y: f32, a: f32, b: f32, c: f32, d: f32, r: f32) -> bool {
    sdf(x, y, a, b, c, d, r) <= 0.0
}

fn icon_inside(i: usize, x: f32, y: f32) -> bool {
    match i {
        0 => {
            rect(x, y, 2.5, 2.5, 10.8, 10.8, 1.4)
                || rect(x, y, 13.2, 2.5, 21.5, 10.8, 1.4)
                || rect(x, y, 2.5, 13.2, 10.8, 21.5, 1.4)
                || rect(x, y, 13.2, 13.2, 21.5, 21.5, 1.4)
        }
        1 => {
            // Hanger: closed hook, thick shoulders and a solid base.
            let d = ((x - 12.0).powi(2) + (y - 5.8).powi(2)).sqrt();
            let ang = (y - 5.8).atan2(x - 12.0);
            let hook = (d - 2.7).abs() <= 1.25 && !(ang > 1.7 && ang < 3.1);
            hook || (y > 8.0 && seg(x, y, 12.0, 8.5, 12.0, 11.0, 1.3))
                || seg(x, y, 12.0, 10.8, 2.8, 17.8, 1.55)
                || seg(x, y, 12.0, 10.8, 21.2, 17.8, 1.55)
                || seg(x, y, 2.8, 18.0, 21.2, 18.0, 1.75)
        }
        2 => {
            // Shopping bag with a handle and cut-out handle holes.
            let handle = {
                let d = ((x - 12.0).powi(2) + (y - 8.0).powi(2)).sqrt();
                y <= 8.5 && (d - 4.3).abs() <= 1.25
            };
            let bag = poly(x, y, &[(4.0, 7.5), (20.0, 7.5), (21.5, 21.5), (2.5, 21.5)]);
            let holes = circ(x, y, 8.0, 11.0, 1.25) || circ(x, y, 16.0, 11.0, 1.25);
            (handle && y < 7.5) || (bag && !holes)
        }
        3 => poly(x, y, &[
            (8.5, 2.5), (10.0, 4.6), (12.0, 5.3), (14.0, 4.6), (15.5, 2.5),
            (22.5, 6.6), (20.0, 11.8), (17.3, 10.4), (17.3, 21.5),
            (6.7, 21.5), (6.7, 10.4), (4.0, 11.8), (1.5, 6.6),
        ]),
        4 => {
            circ(x, y, 12.0, 4.4, 3.0)
                || poly(x, y, &[
                    (9.4, 8.5), (14.6, 8.5), (21.0, 10.0), (20.5, 13.0),
                    (15.2, 12.1), (14.8, 15.3), (16.6, 22.0), (13.4, 22.0),
                    (12.0, 16.8), (10.6, 22.0), (7.4, 22.0), (9.2, 15.3),
                    (8.8, 12.1), (3.5, 13.0), (3.0, 10.0),
                ])
        }
        5 => {
            // Scissors: two tapered blades crossing at a pivot, with finger loops.
            let blade_a = poly(x, y, &[(16.8, 1.8), (19.7, 3.0), (10.5, 15.8), (8.0, 14.0)]);
            let blade_b = poly(x, y, &[(7.2, 1.8), (4.3, 3.0), (13.5, 15.8), (16.0, 14.0)]);
            let arm_a = seg(x, y, 11.8, 12.3, 7.5, 15.8, 1.65);
            let arm_b = seg(x, y, 12.2, 12.3, 16.5, 15.8, 1.65);
            let ring = |cx: f32| {
                let d = ((x - cx).powi(2) + (y - 18.3).powi(2)).sqrt();
                d <= 4.1 && d >= 1.9
            };
            let pivot_hole = circ(x, y, 12.0, 11.8, 1.05);
            (((blade_a || blade_b) && y < 14.8) || arm_a || arm_b || ring(6.0) || ring(18.0))
                && !pivot_hole
                && !circ(x, y, 6.0, 18.3, 1.9)
                && !circ(x, y, 18.0, 18.3, 1.9)
        }
        6 => {
            // Lipstick in three separated filled parts.
            poly(x, y, &[(9.0, 10.0), (9.0, 4.5), (15.0, 1.8), (15.0, 10.0)])
                || rect(x, y, 7.5, 11.2, 16.5, 13.5, 0.5)
                || rect(x, y, 6.8, 14.7, 17.2, 22.0, 1.4)
        }
        7 => {
            if !circ(x, y, 12.0, 12.0, 10.0) {
                return false;
            }
            let eyes = circ(x, y, 8.4, 9.7, 1.5) || circ(x, y, 15.6, 9.7, 1.5);
            let d = ((x - 12.0).powi(2) + (y - 11.3).powi(2)).sqrt();
            let smile = y > 13.4 && (d - 5.5).abs() < 1.0;
            !eyes && !smile
        }
        8 => {
            // Sunglasses: filled lenses joined by a bridge.
            let left = poly(x, y, &[(1.8, 8.0), (10.9, 8.0), (10.5, 14.0), (8.7, 16.6), (4.5, 16.6), (2.5, 14.0)]);
            let right = poly(x, y, &[(22.2, 8.0), (13.1, 8.0), (13.5, 14.0), (15.3, 16.6), (19.5, 16.6), (21.5, 14.0)]);
            let bridge = seg(x, y, 10.5, 9.2, 13.5, 9.2, 1.1);
            let temples = seg(x, y, 2.3, 8.5, 3.4, 5.7, 1.0) || seg(x, y, 21.7, 8.5, 20.6, 5.7, 1.0);
            left || right || bridge || temples
        }
        9 => poly(x, y, &[(5.5, 2.5), (18.5, 2.5), (18.5, 21.5), (12.0, 16.8), (5.5, 21.5)]),
        10 => {
            let (dx, dy) = (x - 12.0, y - 12.0);
            let d = (dx * dx + dy * dy).sqrt();
            let a = dy.atan2(dx);
            let tooth = (a * 8.0).cos() > -0.15;
            let outer = if tooth { 10.4 } else { 7.9 };
            d <= outer && d >= 3.5
        }
        _ => {
            // Adjustment sliders with separated solid knobs.
            let rows = [(5.0, 8.0), (12.0, 16.0), (19.0, 10.5)];
            rows.iter().any(|&(yy, kx)| {
                circ(x, y, kx, yy, 2.9)
                    || ((y - yy).abs() <= 1.15 && x >= 2.0 && x <= 22.0 && (x - kx).abs() > 4.1)
            })
        }
    }
}

fn icon_mask(i: usize, size: i32) -> Rc<Icon> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(m) = c.icons.get(&(i, size)) {
            return m.clone();
        }
        if c.icons.len() > 96 {
            c.icons.clear();
        }
        // 4x4 supersampling for smooth, consistent edges.
        let mut alpha = vec![0u8; (size * size) as usize];
        for y in 0..size {
            for x in 0..size {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let u = (x as f32 + (sx as f32 + 0.5) / 4.0) * 24.0 / size as f32;
                        let v = (y as f32 + (sy as f32 + 0.5) / 4.0) * 24.0 / size as f32;
                        if icon_inside(i, u, v) {
                            n += 1;
                        }
                    }
                }
                alpha[(y * size + x) as usize] = ((n * 255 + 8) / 16) as u8;
            }
        }
        let m = Rc::new(Icon { w: size, alpha });
        c.icons.insert((i, size), m.clone());
        m
    })
}

pub(crate) fn draw_shared_icon(cv: &mut Canvas, tab: MainTab, x: i32, y: i32, size: i32, col: Colour) {
    draw_icon(cv, tab_index(tab), x, y, size.max(1), col);
}

fn draw_icon(cv: &mut Canvas, i: usize, x: i32, y: i32, size: i32, col: Colour) {
    let m = icon_mask(i, size);
    let mut sp = Sprite::new(m.w, m.w);
    for yy in 0..m.w {
        for xx in 0..m.w {
            let a = m.alpha[(yy * m.w + xx) as usize];
            if a > 0 {
                sp.put(xx, yy, col, a as f32 / 255.0);
            }
        }
    }
    blit(cv, &sp, x, y);
}

/// Baseline that optically centres capital letters in a row. All sidebar labels
/// share this same offset, whether active or not.
pub fn text_baseline(y: i32, h: i32, f: &Atlas) -> i32 {
    let cap = f.glyph('H').map(|g| g.top).filter(|&v| v > 0).unwrap_or(f.ascent * 3 / 4);
    y + ((h + cap) as f32 / 2.0).round() as i32
}

pub fn collapsed(width: u32, height: u32, s: f32, panel_w: i32) -> bool {
    let logical_h = height as f32 / s;
    (s <= 0.85 && (width <= 1280 || logical_h < 900.0))
        || panel_w < sc(600.0, s)
        || logical_h < 700.0
}

pub fn width(width: u32, height: u32, s: f32, panel_w: i32) -> i32 {
    if collapsed(width, height, s, panel_w) {
        sc(72.0, s)
    } else {
        // Slightly wider than before to fit the larger icons, labels and brand.
        sc(216.0, s)
    }
}

fn tab_index(tab: MainTab) -> usize {
    MainTab::ALL.iter().position(|&t| t == tab).unwrap_or(0)
}

impl BodySorStudio {
    pub fn settle_sidebar(&mut self) {
        self.sidebar_anim.settle(tab_index(self.tab));
    }

    pub(crate) fn paint_sidebar(&mut self, cv: &mut Canvas, width: u32, height: u32, px: i32, py: i32, panel_w: i32, panel_h: i32, fonts: &StudioFonts) {
        let s = fonts.scale;
        let compact = collapsed(width, height, s, panel_w);
        let w = super::sidebar::width(width, height, s, panel_w);
        let ext = sc(6.0, s);
        let x = px;
        let y = (py - ext).max(0);
        let h = (panel_h + ext * 2).min(height as i32 - y).max(1);
        let pad = sc(12.0, s).max(6);
        let scale_key = (s * 1000.0).round() as u32;

        let bg = cached(Key::Background(w, h, scale_key), || background(w, h, s, pad));
        blit(cv, &bg, x - pad, y - pad);

        // Brand: large standalone red "b" and the wordmark.
        let header_h = if compact { sc(76.0, s) } else { sc(88.0, s) };
        let logo = &fonts.logo;
        let lg = logo.glyph('b');
        let (logo_left, logo_w, logo_top, logo_h) = lg
            .map(|g| (g.left, g.width as i32, g.top, g.height as i32))
            .unwrap_or((0, sc(24.0, s), sc(32.0, s), sc(32.0, s)));
        let logo_base = y + (header_h - logo_h) / 2 + logo_top;
        if compact {
            cv.text(logo, x + (w - logo_w) / 2 - logo_left, logo_base, "b", RED_BRIGHT);
        } else {
            let brand_x = x + sc(24.0, s);
            cv.text(logo, brand_x - logo_left, logo_base, "b", RED_BRIGHT);
            let text_x = brand_x + logo_w + sc(10.0, s);
            let avail = x + w - sc(14.0, s) - text_x;
            let f = if fonts.title.measure("bodySOR") <= avail { &fonts.title } else { &fonts.nav_bold };
            let base = text_baseline(y, header_h, f);
            cv.text(f, text_x, base, "body", [255, 255, 255, 255]);
            cv.text(f, text_x + f.measure("body"), base, "SOR", RED_BRIGHT);
        }
        fill_rect(cv, x + sc(16.0, s), y + header_h, w - sc(32.0, s), sc(1.0, s).max(1), [255, 255, 255, 16]);

        let n = MainTab::ALL.len() as i32;
        let top = y + header_h + sc(if compact { 12.0 } else { 16.0 }, s);
        let footer_h = sc(64.0, s);
        let available = (y + h - footer_h - sc(12.0, s) - top).max(n);
        let pitch = (available / n).clamp(1, sc(58.0, s));
        let gap = sc(if pitch as f32 / s > 44.0 { 6.0 } else { 4.0 }, s);
        let rh = (pitch - gap).max(1);
        let inset = sc(10.0, s);
        let rx = x + inset;
        let rw = w - inset * 2;

        let active = tab_index(self.tab);
        if self.sidebar_animate {
            self.sidebar_anim.observe(active, Instant::now());
        } else {
            self.sidebar_anim.settle(active);
        }
        let pos = if self.sidebar_anim.started.is_some() { self.sidebar_anim.position } else { active as f32 };
        let hy = top + (pos * pitch as f32).round() as i32;

        let (mx, my) = self.last_mouse;
        let interactive = self.modal == ModalKind::None && !self.category_menu_open && self.item_menu.is_none();
        let hovered = if interactive {
            (0..n).find(|&i| {
                let ty = top + i * pitch;
                mx >= rx && mx < rx + rw && my >= ty && my < ty + rh
            })
        } else {
            None
        };

        // Hairlines sit in the middle of the gap between neighbouring rows.
        for i in 0..n - 1 {
            let line_y = top + i * pitch + rh + gap / 2;
            let near_active = (pos - i as f32).abs() < 0.55 || (pos - (i + 1) as f32).abs() < 0.55;
            if near_active || hovered == Some(i) || hovered == Some(i + 1) {
                continue;
            }
            fill_rect(cv, x + sc(24.0, s), line_y, w - sc(48.0, s), 1, [255, 255, 255, 17]);
        }

        if let Some(i) = hovered
            && i as usize != active
        {
            let hover = cached(Key::Hover(rw, rh, scale_key), || pill(rw, rh, s, 0, false));
            blit(cv, &hover, rx, top + i * pitch);
        }

        let hl_pad = sc(9.0, s).max(4);
        let active_pill = cached(Key::Active(rw, rh, scale_key), || pill(rw, rh, s, hl_pad, true));
        let prev_clip = cv.clip_y;
        cv.clip_y = Some((y + 1, y + h - 1));
        blit(cv, &active_pill, rx - hl_pad, hy - hl_pad);
        cv.clip_y = prev_clip;

        let icon = sc(20.0, s).max(16);
        for (i, &tab) in MainTab::ALL.iter().enumerate() {
            let ty = top + i as i32 * pitch;
            let is_active = i == active;
            let is_hover = hovered == Some(i as i32);
            let col = if is_active {
                [255, 255, 255, 255]
            } else if is_hover {
                [255, 255, 255, 255]
            } else {
                [226, 225, 222, 255]
            };
            let ix = if compact { x + (w - icon) / 2 } else { rx + sc(16.0, s) };
            let iy = ty + (rh - icon) / 2;
            draw_icon(cv, i, ix, iy, icon, col);
            if !compact {
                let label_x = ix + icon + sc(14.0, s);
                let f = if is_active { &fonts.nav_bold } else { &fonts.nav };
                let label_col = if is_active || is_hover { [255, 255, 255, 255] } else { [218, 216, 212, 255] };
                draw_text_clipped(cv, f, label_x, text_baseline(ty, rh, f), rx + rw - sc(10.0, s) - label_x, tab_display_label(tab), label_col);
            }
            self.hits.push(HitBox {
                x0: rx,
                y0: ty,
                x1: rx + rw,
                y1: ty + rh,
                action: HitAction::SelectTab(tab),
            });
        }

        // Footer wordmark, separated by a subtle hairline.
        let fy = y + h - footer_h;
        fill_rect(cv, x + sc(16.0, s), fy, w - sc(32.0, s), 1, [255, 255, 255, 14]);
        let f = &fonts.nav_bold;
        let text = "bodySOR";
        let tw = f.measure(text);
        let fx = if compact { x + (w - tw) / 2 } else { x + w - sc(24.0, s) - tw };
        let base = text_baseline(fy, footer_h, f);
        if compact {
            let logo = &fonts.logo;
            if let Some(g) = logo.glyph('b') {
                cv.text(logo, x + (w - g.width as i32) / 2 - g.left,
                    fy + (footer_h - g.height as i32) / 2 + g.top, "b", RED_BRIGHT);
            }
        } else {
            cv.text(f, fx, base, "body", [235, 233, 229, 255]);
            cv.text(f, fx + f.measure("body"), base, "SOR", RED_BRIGHT);
        }

        self.sidebar_rect = (x, y, x + w, y + h);
        let focused = if self.keyboard_focus_visible {
            self.focused_hit.and_then(|i| match self.hits.get(i).map(|h| &h.action) {
                Some(HitAction::SelectTab(t)) => Some(tab_index(*t) as i32),
                _ => None,
            })
        } else {
            None
        };
        self.sidebar_tooltip = if compact && interactive {
            hovered.or(focused).map(|i| (i as usize, x + w + sc(8.0, s), top + i * pitch + rh / 2))
        } else {
            None
        };
    }

    /// Tooltip for the collapsed sidebar, drawn above the page content.
    pub(crate) fn paint_sidebar_tooltip(&mut self, cv: &mut Canvas, fonts: &StudioFonts) {
        if let Some((i, x, cy)) = self.sidebar_tooltip.take() {
            let s = fonts.scale;
            let label = tab_display_label(MainTab::ALL[i]);
            let w = fonts.body.measure(label) + sc(24.0, s);
            let h = sc(34.0, s);
            let y = cy - h / 2;
            fill_round(cv, x, y, w, h, sc(8.0, s) as f32, [35, 35, 40, 255]);
            stroke_round(cv, x, y, w, h, sc(8.0, s) as f32, 1.0, [255, 255, 255, 35]);
            cv.text(&fonts.body, x + sc(12.0, s), text_baseline(y, h, &fonts.body), label, TEXT_PRI);
        }
    }

    pub(crate) fn draw_sidebar_focus(&self, cv: &mut Canvas, hb: &HitBox) {
        let s = self.last_scale;
        let e = sc(2.0, s).max(1);
        // A crisp ivory outline outside the row, separated by a dark gap.
        stroke_round(cv, hb.x0 - e, hb.y0 - e, hb.x1 - hb.x0 + e * 2, hb.y1 - hb.y0 + e * 2,
            12.0 * s, (2.0 * s).max(1.6), [255, 248, 225, 255]);
    }
}

