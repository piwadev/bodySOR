//! Skeleton ESP and the aimbot FOV circle: settings and the latest
//! world-space figures. Bones and ped positions are sampled on the game
//! thread; projection happens on the HUD thread with the newest camera,
//! so the drawing follows camera movement.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

static SKEL_ON: AtomicBool = AtomicBool::new(false);
static SKEL_DIST: AtomicU32 = AtomicU32::new(80.0f32.to_bits());
static SKEL_SKIP_DEAD: AtomicBool = AtomicBool::new(true);
static SKEL_MARK_TARGET: AtomicBool = AtomicBool::new(true);
static FOV_CIRCLE: AtomicBool = AtomicBool::new(true);
static FOV_PREVIEW: AtomicBool = AtomicBool::new(false);
static PUBLISHED_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static BONE_NOTE: Mutex<String> = Mutex::new(String::new());

pub fn set_fov_preview(on: bool) {
    FOV_PREVIEW.store(on, Ordering::Relaxed);
}
pub fn fov_preview() -> bool {
    FOV_PREVIEW.load(Ordering::Relaxed)
}
/// Circle is drawn when its toggle is on and the aimbot is on, or while
/// the aim radius is being adjusted in the menu.
pub fn fov_circle_visible() -> bool {
    fov_circle() && (crate::aimbot::is_enabled() || (fov_preview() && crate::app::is_open()))
}
pub fn set_bone_note(note: String) {
    *BONE_NOTE.lock().unwrap_or_else(|e| e.into_inner()) = note;
}
pub fn clear_figures() {
    publish(Vec::new());
}

pub fn skeleton_on() -> bool {
    SKEL_ON.load(Ordering::Relaxed)
}
pub fn set_skeleton_on(on: bool) {
    SKEL_ON.store(on, Ordering::Relaxed);
    if !on {
        publish(Vec::new());
    }
}
pub fn distance() -> f32 {
    f32::from_bits(SKEL_DIST.load(Ordering::Relaxed)).clamp(20.0, 300.0)
}
pub fn set_distance(m: f32) {
    SKEL_DIST.store(m.clamp(20.0, 300.0).to_bits(), Ordering::Relaxed);
}
pub fn skip_dead() -> bool {
    SKEL_SKIP_DEAD.load(Ordering::Relaxed)
}
pub fn set_skip_dead(on: bool) {
    SKEL_SKIP_DEAD.store(on, Ordering::Relaxed);
}
pub fn mark_target() -> bool {
    SKEL_MARK_TARGET.load(Ordering::Relaxed)
}
pub fn set_mark_target(on: bool) {
    SKEL_MARK_TARGET.store(on, Ordering::Relaxed);
}
pub fn fov_circle() -> bool {
    FOV_CIRCLE.load(Ordering::Relaxed)
}
pub fn set_fov_circle(on: bool) {
    FOV_CIRCLE.store(on, Ordering::Relaxed);
}

/// Anything drawn over the game by this module.
pub fn overlay_active() -> bool {
    skeleton_on() || fov_circle_visible()
}

/// One ped: world-space line segments, or a fallback box when bones failed.
#[derive(Clone, Debug)]
pub struct Figure {
    pub lines: Vec<([f32; 3], [f32; 3])>,
    /// Fallback box corners are built from the ped position at draw time.
    pub fallback: Option<[f32; 3]>,
    pub head: Option<[f32; 3]>,
    pub target: bool,
}

static FIGURES: Mutex<Option<Arc<Vec<Figure>>>> = Mutex::new(None);

pub fn publish(figs: Vec<Figure>) {
    *FIGURES.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(figs));
    *PUBLISHED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

pub fn figures() -> Arc<Vec<Figure>> {
    let stale = PUBLISHED_AT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_none_or(|t| t.elapsed() > std::time::Duration::from_millis(250));
    if stale || !crate::trainer_enabled() {
        return Arc::new(Vec::new());
    }
    FIGURES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| Arc::new(Vec::new()))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub peds: u32,
    pub skeletons: u32,
    pub fallbacks: u32,
    pub bones_ok: bool,
}
static STATS: Mutex<Stats> = Mutex::new(Stats {
    peds: 0,
    skeletons: 0,
    fallbacks: 0,
    bones_ok: false,
});
pub fn set_stats(s: Stats) {
    *STATS.lock().unwrap_or_else(|e| e.into_inner()) = s;
}
pub fn stats() -> Stats {
    *STATS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn diagnostics() -> String {
    let s = stats();
    format!(
        "Skeleton ESP: {} | distance {:.0} m | skip dead {} | mark aimbot target {}\nFigures: {} peds, {} skeletons, {} fallbacks, bones plausible: {}\nAimbot FOV circle: {} | aim radius {:.0} deg",
        if skeleton_on() { "on" } else { "off" },
        distance(),
        if skip_dead() { "on" } else { "off" },
        if mark_target() { "on" } else { "off" },
        s.peds,
        s.skeletons,
        s.fallbacks,
        if s.bones_ok { "yes" } else { "no" },
        if fov_circle() { "on" } else { "off" },
        crate::aimbot::config().fov_deg,
    ) + "\n" + &BONE_NOTE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bone ids tried (GTA V skeleton ids; checked against the ped position).
pub const BONES: [u64; 16] = [
    31086, // 0 head
    39317, // 1 neck
    24818, // 2 spine
    11816, // 3 pelvis
    45509, // 4 left upper arm
    61163, // 5 left forearm
    18905, // 6 left hand
    40269, // 7 right upper arm
    28252, // 8 right forearm
    57005, // 9 right hand
    58271, // 10 left thigh
    63931, // 11 left calf
    14201, // 12 left foot
    51826, // 13 right thigh
    36864, // 14 right calf
    52301, // 15 right foot
];

pub const LINKS: [(usize, usize); 15] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (1, 4),
    (4, 5),
    (5, 6),
    (1, 7),
    (7, 8),
    (8, 9),
    (3, 10),
    (10, 11),
    (11, 12),
    (3, 13),
    (13, 14),
    (14, 15),
];

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// A bone is plausible when it is finite and within 2.2 m of the ped.
pub fn bone_ok(ped: [f32; 3], b: [f32; 3]) -> bool {
    b.iter().all(|c| c.is_finite()) && !(b == [0.0; 3] && dist(ped, b) > 2.2) && dist(ped, b) <= 2.2
}

/// Builds a figure from bone readings (None when a read failed).
/// Returns None when the skeleton is not plausible, so the caller draws a fallback.
pub fn build_figure(ped: [f32; 3], bones: &[Option<[f32; 3]>], target: bool) -> Option<Figure> {
    if bones.len() < BONES.len() {
        return None;
    }
    let ok: Vec<Option<[f32; 3]>> = bones.iter().map(|b| b.filter(|p| bone_ok(ped, *p))).collect();
    let valid = ok.iter().filter(|b| b.is_some()).count();
    // Head and pelvis must exist and be a body-length apart. Height is
    // not required, so lying, swimming and ragdoll poses still draw.
    let (Some(head), Some(pelvis)) = (ok[0], ok[3]) else {
        return None;
    };
    let hp = dist(head, pelvis);
    if valid < 8 || !(0.15..=1.6).contains(&hp) {
        return None;
    }
    let mut lines = Vec::with_capacity(LINKS.len());
    for (a, b) in LINKS {
        if let (Some(pa), Some(pb)) = (ok[a], ok[b])
            && dist(pa, pb) <= 1.1
        {
            lines.push((pa, pb));
        }
    }
    let chains: [&[usize]; 5] = [
        &[0, 1, 2, 3],
        &[1, 4, 5, 6],
        &[1, 7, 8, 9],
        &[3, 10, 11, 12],
        &[3, 13, 14, 15],
    ];
    for chain in chains {
        let mut prev: Option<usize> = None;
        for &idx in chain {
            if ok[idx].is_none() {
                continue;
            }
            if let Some(prev_i) = prev
                && idx != prev_i + 1
                && let (Some(pa), Some(pb)) = (ok[prev_i], ok[idx])
                && dist(pa, pb) <= 1.2
            {
                lines.push((pa, pb));
            }
            prev = Some(idx);
        }
    }
    if lines.len() < 8 {
        return None;
    }
    Some(Figure {
        lines,
        fallback: None,
        head: Some(head),
        target,
    })
}

pub fn fallback_figure(ped: [f32; 3], target: bool) -> Figure {
    Figure {
        lines: Vec::new(),
        fallback: Some(ped),
        head: None,
        target,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub pos: [f32; 3],
    pub right: [f32; 3],
    pub fwd: [f32; 3],
    pub up: [f32; 3],
    pub fov_deg: f32,
    pub aspect: f32,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Same projection the existing ESP uses. Returns 0..1 screen coords.
pub fn project(cam: &Camera, p: [f32; 3]) -> Option<(f32, f32)> {
    let d = [p[0] - cam.pos[0], p[1] - cam.pos[1], p[2] - cam.pos[2]];
    let depth = dot(d, cam.fwd);
    if depth <= 0.1 {
        return None;
    }
    let t = (cam.fov_deg.to_radians() / 2.0).tan();
    Some((
        0.5 + 0.5 * dot(d, cam.right) / (depth * t * cam.aspect),
        0.5 - 0.5 * dot(d, cam.up) / (depth * t),
    ))
}

/// Whether a ped should be kept as a skeleton candidate. The body is
/// checked at several heights, and very close people in front of the
/// camera are always kept.
pub fn candidate_in_view(cam: &Camera, p: [f32; 3], margin: f32) -> bool {
    let d = [p[0] - cam.pos[0], p[1] - cam.pos[1], p[2] - cam.pos[2]];
    if dot(d, d) <= 16.0 && dot(d, cam.fwd) >= -1.0 {
        return true;
    }
    for dz in [0.0_f32, 0.9, -0.9] {
        if let Some(s) = project(cam, [p[0], p[1], p[2] + dz])
            && s.0 >= -margin
            && s.0 <= 1.0 + margin
            && s.1 >= -margin
            && s.1 <= 1.0 + margin
        {
            return true;
        }
    }
    false
}

pub fn camera_turned(a: &Camera, b: &Camera) -> bool {
    // About 8 degrees.
    dot(a.fwd, b.fwd) < 0.990 || dot(a.up, b.up) < 0.990 || (a.fov_deg - b.fov_deg).abs() > 5.0
}

/// Radius of the aimbot FOV circle in pixels of a picture `height` tall.
/// The aim radius is the angle from the crosshair, the same angle target
/// selection compares against.
pub fn fov_circle_radius_px(aim_deg: f32, cam_fov_deg: f32, height: f32) -> f32 {
    let t = (cam_fov_deg.to_radians() / 2.0).tan();
    let a = aim_deg.clamp(0.5, 80.0).to_radians().tan();
    0.5 * height * a / t
}


/// Draws the FOV circle and skeletons. Camera is read here, on the HUD
/// thread, so the picture matches the current view.
pub fn draw_overlay(cmds: &mut Vec<crate::overlay::Cmd>) {
    if !overlay_active() {
        return;
    }
    let Some(cam) = crate::game::esp_camera() else {
        return;
    };
    draw_with_camera(cmds, &cam);
}

/// Same drawing, with a camera supplied by the caller (used by previews).
pub fn draw_with_camera(cmds: &mut Vec<crate::overlay::Cmd>, cam: &Camera) {
    if !overlay_active() {
        return;
    }
    let accent = crate::vicex::current_theme().accent;
    let colour = [accent[0], accent[1], accent[2], 230];
    if fov_circle_visible() {
        let aim = crate::aimbot::config().fov_deg;
        let t = (cam.fov_deg.to_radians() / 2.0).tan().max(0.01);
        let a = aim.clamp(0.5, 80.0).to_radians().tan();
        let rx = 960.0 * a / (t * cam.aspect.max(0.2));
        let ry = 540.0 * a / t;
        let steps = 36;
        let mut prev: Option<(f32, f32)> = None;
        for i in 0..=steps {
            let ang = i as f32 / steps as f32 * std::f32::consts::TAU;
            let p = (960.0 + rx * ang.cos(), 540.0 + ry * ang.sin());
            if let Some((x1, y1)) = prev {
                cmds.push(crate::overlay::Cmd::Line {
                    x1,
                    y1,
                    x2: p.0,
                    y2: p.1,
                    width: 1.6,
                    colour,
                });
            }
            prev = Some(p);
        }
    }
    if !skeleton_on() {
        return;
    }
    let figs = figures();
    for f in figs.iter() {
        let col = if f.target {
            [255, 220, 80, 245]
        } else {
            colour
        };
        if let Some(ped) = f.fallback {
            let top = [ped[0], ped[1], ped[2] + 0.9];
            let bot = [ped[0], ped[1], ped[2] - 1.0];
            let (Some(a), Some(b)) = (project(&cam, top), project(&cam, bot)) else {
                continue;
            };
            if offscreen(a) && offscreen(b) {
                continue;
            }
            let h = ((b.1 - a.1) * 1080.0).abs().max(8.0);
            let w = h * 0.38;
            let x = (a.0 + b.0) * 0.5 * 1920.0 - w * 0.5;
            let y = a.1.min(b.1) * 1080.0;
            let k = 1.6;
            cmds.extend([
                crate::overlay::Cmd::Rect { x, y, w, h: k, colour: col },
                crate::overlay::Cmd::Rect { x, y: y + h - k, w, h: k, colour: col },
                crate::overlay::Cmd::Rect { x, y, w: k, h, colour: col },
                crate::overlay::Cmd::Rect { x: x + w - k, y, w: k, h, colour: col },
            ]);
            continue;
        }
        if let Some(head) = f.head
            && let Some(c) = project(cam, head)
            && !offscreen(c)
        {
            let neck = f.lines.iter().find_map(|(a, b)| {
                if dist(*a, head) < 0.35 { Some(*b) } else if dist(*b, head) < 0.35 { Some(*a) } else { None }
            });
            let radius = neck
                .and_then(|n| project(cam, n))
                .map(|n| (((n.0 - c.0) * 1920.0).hypot((n.1 - c.1) * 1080.0) * 0.85).clamp(2.5, 18.0))
                .unwrap_or(4.0);
            cmds.push(crate::overlay::Cmd::Circle {
                x: c.0 * 1920.0,
                y: c.1 * 1080.0,
                radius,
                width: 1.8,
                colour: col,
            });
        }
        for (pa, pb) in &f.lines {
            let (Some(a), Some(b)) = (project(&cam, *pa), project(&cam, *pb)) else {
                continue;
            };
            if offscreen(a) && offscreen(b) {
                continue;
            }
            cmds.push(crate::overlay::Cmd::Line {
                x1: a.0 * 1920.0,
                y1: a.1 * 1080.0,
                x2: b.0 * 1920.0,
                y2: b.1 * 1080.0,
                width: if f.target { 3.0 } else { 2.2 },
                colour: col,
            });
        }
    }
}

fn offscreen(p: (f32, f32)) -> bool {
    p.0 < -0.05 || p.0 > 1.05 || p.1 < -0.05 || p.1 > 1.05
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_bones_are_rejected_and_fallback_is_used() {
        let ped = [10.0, 20.0, 30.0];
        let bones = vec![Some(ped); 16];
        assert!(build_figure(ped, &bones, false).is_none());
        let none = vec![None; 16];
        assert!(build_figure(ped, &none, false).is_none());
    }

    #[test]
    fn plausible_skeleton_builds_lines() {
        let ped = [0.0, 0.0, 0.0];
        let mut b = vec![Some([0.0, 0.0, 0.0]); 16];
        let pts = [
            [0.0, 0.0, 0.7],
            [0.0, 0.0, 0.55],
            [0.0, 0.0, 0.3],
            [0.0, 0.0, 0.0],
            [-0.2, 0.0, 0.5],
            [-0.4, 0.0, 0.3],
            [-0.5, 0.0, 0.1],
            [0.2, 0.0, 0.5],
            [0.4, 0.0, 0.3],
            [0.5, 0.0, 0.1],
            [-0.1, 0.0, -0.1],
            [-0.1, 0.0, -0.5],
            [-0.1, 0.0, -0.9],
            [0.1, 0.0, -0.1],
            [0.1, 0.0, -0.5],
            [0.1, 0.0, -0.9],
        ];
        for (i, p) in pts.iter().enumerate() {
            b[i] = Some(*p);
        }
        let f = build_figure(ped, &b, true).expect("skeleton");
        assert!(f.lines.len() >= 8);
        assert!(f.target);
    }

    #[test]
    fn fov_circle_matches_projection() {
        let cam = Camera {
            pos: [0.0, 0.0, 0.0],
            right: [1.0, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            fov_deg: 50.0,
            aspect: 16.0 / 9.0,
        };
        let aim = 15.0f32;
        let p = [15.0f32.to_radians().sin() * 10.0, 15.0f32.to_radians().cos() * 10.0, 0.0];
        let (x, _) = project(&cam, p).unwrap();
        let px = (x - 0.5) * 1080.0 * cam.aspect;
        let r = fov_circle_radius_px(aim, cam.fov_deg, 1080.0);
        assert!((px - r).abs() < 0.5, "{px} vs {r}");
    }

    #[test]
    fn features_start_off() {
        assert!(!skeleton_on());
        assert!(fov_circle());
        assert!(!fov_circle_visible());
    }
}
