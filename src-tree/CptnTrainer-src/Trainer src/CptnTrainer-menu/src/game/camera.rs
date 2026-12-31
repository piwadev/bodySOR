//! Scripted character preview camera for bodySOR on GTA VI 1.0.2.1.
//!
//! Ported from ACDevkit/Kerosene `src/here_camera.cpp` (MIT License) and
//! verified against GTA VI 1.0.2.1 native cell layouts:
//! - `Cam` handles are a single `int` cell (`i32`), NOT two cells.
//! - `Vector3` arguments and returns are packed into two `u64` cells:
//!   `[pack_f32_pair(x, y), z.to_bits() as u64]`.
//! - `SET_CAM_COORD` takes 4 cells: `(int, vec3, bool)`.
//! - `SET_CAM_ROT` takes 5 cells: `(int, vec3, int, bool)`.
//! - Camera rotations and entity heading in GTA VI 1.0.2.1 are in radians.
//! - The character is framed in the free viewport area to the right of the
//!   left-hand bodySOR studio panel.

use bodysor_core::ui::{CameraFocus, CameraPreset};

/// `CAM::CREATE_CAMERA(uint typeHash, bool active) -> int` (2 cells).
pub const CREATE_CAMERA: u64 = 0x15B9_93B9_A832_0786;
/// `CAM::SET_CAM_ACTIVE(int cam, bool active)` (2 cells).
pub const SET_CAM_ACTIVE: u64 = 0x9EC7_FF37_78D6_A435;
/// `CAM::SET_CAM_COORD(int cam, vector3 pos, bool unknown)` (4 cells).
pub const SET_CAM_COORD: u64 = 0x611B_6219_0611_82BE;
/// `CAM::SET_CAM_ROT(int cam, vector3 rotRad, int order, bool unknown)` (5 cells).
pub const SET_CAM_ROT: u64 = 0xF528_78E6_9C20_597E;
/// `CAM::SET_CAM_FOV(int cam, float fovDeg)` (2 cells).
pub const SET_CAM_FOV: u64 = 0x7726_2BD6_D899_91A6;
/// `CAM::DESTROY_CAM(int cam, bool thisScriptCheck)` (2 cells).
pub const DESTROY_CAM: u64 = 0x2802_AEBA_B198_1F49;
/// `CAM::DOES_CAM_EXIST(int cam) -> bool` (1 cell).
pub const DOES_CAM_EXIST: u64 = 0x89B0_28FB_EAC5_2BA8;
/// `CAM::IS_CAM_RENDERING(int cam) -> bool` (1 cell).
pub const IS_CAM_RENDERING: u64 = 0x3AC9_2C60_BBEA_0759;
/// `CAM::RENDER_SCRIPT_CAMS(bool render, bool ease, int easeTimeMs, bool p3, bool p4, int p5)` (6 cells).
pub const RENDER_SCRIPT_CAMS: u64 = 0x1B6B_D1B0_CCD7_EE98;

/// `ENTITY::GET_ENTITY_COORDS(entity, bool alive) -> vector3` (3 cells).
pub const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
/// `ENTITY::GET_ENTITY_HEADING(entity) -> float` (2 cells).
pub const GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
/// `PED::GET_PED_BONE_COORDS(entity, int boneId, vector3 offset) -> vector3` (5 cells).
pub const GET_PED_BONE_COORDS: u64 = 0xBF17_94B1_E83F_8039;

/// `joaat("DEFAULT_SCRIPTED_CAMERA")` = `0x019286A9`.
pub const DEFAULT_SCRIPTED_CAMERA: u32 = 0x0192_86A9;
/// Head bone ID used by Kerosene's `here_camera.cpp`.
pub const HEAD_BONE_ID: u32 = 21030;

/// Packs a 3D vector into two 64-bit script VM cells:
/// cell 0 = `(x.to_bits() as u64) | ((y.to_bits() as u64) << 32)`,
/// cell 1 = `z.to_bits() as u64`.
#[inline]
pub fn pack_vec3(x: f32, y: f32, z: f32) -> [u64; 2] {
    let xy = u64::from(x.to_bits()) | (u64::from(y.to_bits()) << 32);
    let zw = u64::from(z.to_bits());
    [xy, zw]
}

/// Unpacks a 3D vector returned in the first two 64-bit script VM result cells.
#[inline]
pub fn unpack_vec3(ret: [u64; 4]) -> [f32; 3] {
    [
        f32::from_bits(ret[0] as u32),
        f32::from_bits((ret[0] >> 32) as u32),
        f32::from_bits(ret[1] as u32),
    ]
}

/// Packs a single `f32` into a 64-bit script VM cell.
#[inline]
pub fn pack_f32(v: f32) -> u64 {
    u64::from(v.to_bits())
}

/// Packs a signed `i32` camera handle into a single 64-bit script VM cell.
#[inline]
pub fn pack_cam(handle: i32) -> u64 {
    u64::from(handle as u32)
}

/// Builds the 2-cell argument list for `CAM::CREATE_CAMERA(typeHash, active)`.
#[inline]
pub fn args_create_camera(active: bool) -> [u64; 2] {
    [u64::from(DEFAULT_SCRIPTED_CAMERA), u64::from(active)]
}

/// Builds the 4-cell argument list for `CAM::SET_CAM_COORD(cam, pos, false)`.
#[inline]
pub fn args_set_cam_coord(cam: i32, x: f32, y: f32, z: f32) -> [u64; 4] {
    let v = pack_vec3(x, y, z);
    [pack_cam(cam), v[0], v[1], 0]
}

/// Builds the 5-cell argument list for `CAM::SET_CAM_ROT(cam, rotRad, order=2, false)`.
#[inline]
pub fn args_set_cam_rot(cam: i32, pitch_rad: f32, roll_rad: f32, yaw_rad: f32) -> [u64; 5] {
    let v = pack_vec3(pitch_rad, roll_rad, yaw_rad);
    [pack_cam(cam), v[0], v[1], 2, 0]
}

/// Builds the 2-cell argument list for `CAM::SET_CAM_FOV(cam, fovDeg)`.
#[inline]
pub fn args_set_cam_fov(cam: i32, fov_deg: f32) -> [u64; 2] {
    [pack_cam(cam), pack_f32(fov_deg)]
}

/// Builds the 5-cell argument list for `PED::GET_PED_BONE_COORDS(ped, boneId, 0)`.
#[inline]
pub fn args_get_ped_bone_coords(ped_ref: [u64; 2], bone_id: u32) -> [u64; 5] {
    let zero = pack_vec3(0.0, 0.0, 0.0);
    [ped_ref[0], ped_ref[1], u64::from(bone_id), zero[0], zero[1]]
}

#[derive(Clone, Debug)]
pub struct PreviewCamState {
    pub active: bool,
    pub preset: CameraPreset,
    pub focus: CameraFocus,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub zoom: f32,
    /// Single-int GTA VI script camera handle (`-1` when not created).
    pub cam_handle: i32,
    /// Smoothed anchor position for jitter-free focus transitions.
    pub smooth_target: Option<[f32; 3]>,
    pub smooth_dist: Option<f32>,
    pub smooth_fov: Option<f32>,
    pub smooth_yaw_deg: Option<f32>,
    pub smooth_pitch_deg: Option<f32>,
    pub smooth_cam_z_off: Option<f32>,
    /// True once the focus transition has finished (smoothed values reached their targets).
    pub settled: bool,
    /// True when the camera is rendering a scripted preview view.
    pub rendering: bool,
}

impl Default for PreviewCamState {
    fn default() -> Self {
        Self {
            active: false,
            preset: CameraPreset::FullBody,
            focus: CameraFocus::Auto,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            zoom: 1.0,
            cam_handle: -1,
            smooth_target: None,
            smooth_dist: None,
            smooth_fov: None,
            smooth_yaw_deg: None,
            smooth_pitch_deg: None,
            smooth_cam_z_off: None,
            settled: false,
            rendering: false,
        }
    }
}

impl PreviewCamState {
    /// Updates or destroys the scripted preview camera on GTA VI's script thread.
    ///
    /// # Safety
    /// Must only be called on GTA VI's script thread.
    pub unsafe fn tick<F>(&mut self, ped_ref: [u64; 2], call: &mut F)
    where
        F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
    {
        if !self.active || ped_ref[0] == 0 {
            self.settled = false;
            self.rendering = false;
            if self.cam_handle >= 0 {
                unsafe { self.destroy(call) };
            }
            return;
        }

        // Verify existing camera handle still exists in the game.
        if self.cam_handle >= 0 {
            let exists = call(DOES_CAM_EXIST, &[pack_cam(self.cam_handle)])
                .is_ok_and(|r| r[0] & 0xff != 0);
            if !exists {
                self.cam_handle = -1;
            }
        }

        if self.cam_handle < 0 {
            match call(CREATE_CAMERA, &args_create_camera(false)) {
                Ok(res) => {
                    let h = res[0] as i32;
                    if h >= 0 {
                        self.cam_handle = h;
                        let _ = call(SET_CAM_ACTIVE, &[pack_cam(h), 1]);
                        let _ = call(RENDER_SCRIPT_CAMS, &[1, 1, 220, 1, 0, 0]);
                        super::bodysor_bridge::diag_log(format!(
                            "camera: created preview camera handle {h}"
                        ));
                    } else {
                        super::bodysor_bridge::diag_log(format!(
                            "camera: CREATE_CAMERA returned invalid handle {h}"
                        ));
                        return;
                    }
                }
                Err(e) => {
                    super::bodysor_bridge::diag_log(format!(
                        "camera: CREATE_CAMERA failed: {e}"
                    ));
                    return;
                }
            }
        }

        // Read player ped coordinates (world) and heading (radians in GTA VI 1.0.2.1).
        let Ok(coords_ret) = call(GET_ENTITY_COORDS, &[ped_ref[0], ped_ref[1], 1]) else {
            return;
        };
        let [px, py, pz] = unpack_vec3(coords_ret);
        if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
            return;
        }

        let heading_raw = call(GET_ENTITY_HEADING, &[ped_ref[0], ped_ref[1]])
            .map(|r| f32::from_bits(r[0] as u32))
            .unwrap_or(0.0);
        // GTA VI 1.0.2.1 returns heading in radians (-PI..PI or 0..2PI).
        // If a build ever returns degrees (> 2*PI + eps), convert safely.
        let heading_rad = if heading_raw.abs() > std::f32::consts::TAU + 0.1 {
            heading_raw.to_radians()
        } else {
            heading_raw
        };

        // Read head bone for face close-up framing (matching Kerosene's here_camera.cpp).
        let head_pos = call(
            GET_PED_BONE_COORDS,
            &args_get_ped_bone_coords(ped_ref, HEAD_BONE_ID),
        )
        .ok()
        .map(unpack_vec3)
        .filter(|p| p[0].is_finite() && p[1].is_finite() && p[2].is_finite() && (p[0] != 0.0 || p[1] != 0.0));

        let (preset_yaw_deg, base_dist, z_cam_off, z_target_off, target_fov, use_head_bone) = match self.focus {
            CameraFocus::Head => (0.0f32, 1.05f32, 0.04f32, 0.68f32, 30.0f32, true),
            CameraFocus::Face => (0.0, 0.85, 0.02, 0.64, 28.0, true),
            CameraFocus::Torso => (0.0, 1.55, 0.34, 0.28, 34.0, false),
            CameraFocus::Hands => (20.0, 1.32, 0.14, 0.04, 32.0, false),
            CameraFocus::Legs => (0.0, 1.65, -0.22, -0.36, 34.0, false),
            CameraFocus::Feet => (12.0, 1.18, -0.56, -0.76, 30.0, false),
            CameraFocus::FullBody => (0.0, 2.75, 0.25, 0.08, 38.0, false),
            CameraFocus::Auto => match self.preset {
                CameraPreset::FullBody => (0.0, 2.75, 0.25, 0.08, 38.0, false),
                CameraPreset::Front => (0.0, 2.15, 0.35, 0.22, 35.0, false),
                CameraPreset::Side => (90.0, 2.35, 0.25, 0.12, 36.0, false),
                CameraPreset::Back => (180.0, 2.45, 0.25, 0.10, 38.0, false),
                CameraPreset::FaceCloseUp => (0.0, 0.88, 0.03, 0.62, 28.0, true),
            },
        };

        let zoom = self.zoom.clamp(0.45, 2.6);
        let target_dist = (base_dist / zoom).clamp(0.45, 5.2);
        let target_yaw_deg = preset_yaw_deg + self.yaw_deg;
        let target_pitch_deg = self.pitch_deg.clamp(-35.0, 35.0);

        // Smoothly interpolate distance, FOV, yaw, pitch, and camera Z offset.
        let lerp_rate = 0.18f32;
        let dist = match self.smooth_dist {
            Some(prev) => prev + (target_dist - prev) * lerp_rate,
            None => target_dist,
        };
        self.smooth_dist = Some(dist);

        let fov_deg = match self.smooth_fov {
            Some(prev) => prev + (target_fov - prev) * lerp_rate,
            None => target_fov,
        };
        self.smooth_fov = Some(fov_deg);

        let yaw_deg_s = match self.smooth_yaw_deg {
            Some(prev) => {
                let mut d = (target_yaw_deg - prev) % 360.0;
                if d > 180.0 { d -= 360.0; }
                if d < -180.0 { d += 360.0; }
                prev + d * 0.22
            }
            None => target_yaw_deg,
        };
        self.smooth_yaw_deg = Some(yaw_deg_s);

        let pitch_deg_s = match self.smooth_pitch_deg {
            Some(prev) => prev + (target_pitch_deg - prev) * 0.22,
            None => target_pitch_deg,
        };
        self.smooth_pitch_deg = Some(pitch_deg_s);

        let raw_anchor = if use_head_bone {
            head_pos.unwrap_or([px, py, pz + z_target_off])
        } else {
            [px, py, pz + z_target_off]
        };

        let anchor = match self.smooth_target {
            Some(prev) => {
                let d2 = (raw_anchor[0] - prev[0]).powi(2)
                    + (raw_anchor[1] - prev[1]).powi(2)
                    + (raw_anchor[2] - prev[2]).powi(2);
                if d2 > 4.0 {
                    raw_anchor
                } else {
                    let a = 0.18;
                    [
                        prev[0] + (raw_anchor[0] - prev[0]) * a,
                        prev[1] + (raw_anchor[1] - prev[1]) * a,
                        prev[2] + (raw_anchor[2] - prev[2]) * a,
                    ]
                }
            }
            None => raw_anchor,
        };
        self.smooth_target = Some(anchor);

        let raw_cam_z = if use_head_bone { anchor[2] + z_cam_off } else { pz + z_cam_off };
        let cam_z_base = match self.smooth_cam_z_off {
            Some(prev) if (raw_cam_z - prev).abs() < 2.0 => prev + (raw_cam_z - prev) * lerp_rate,
            _ => raw_cam_z,
        };
        self.smooth_cam_z_off = Some(cam_z_base);

        let total_yaw_rad = heading_rad + yaw_deg_s.to_radians();
        let pitch_orbit_rad = pitch_deg_s.to_radians();
        let horiz_dist = dist * pitch_orbit_rad.cos();
        let vert_off = dist * pitch_orbit_rad.sin();

        // Forward direction from ped to camera (in GTA coordinates, heading 0 faces +Y).
        let fwd_x = -total_yaw_rad.sin();
        let fwd_y = total_yaw_rad.cos();
        let left_x = fwd_y;
        let left_y = -fwd_x;

        // Shift look target to camera-left so ped is framed in the free right viewport.
        let panel_frame_shift = dist * (fov_deg * 0.5).to_radians().tan() * 0.34;

        let cx = anchor[0] + fwd_x * horiz_dist + left_x * panel_frame_shift;
        let cy = anchor[1] + fwd_y * horiz_dist + left_y * panel_frame_shift;
        let cz = cam_z_base + vert_off;

        let tx = anchor[0] + left_x * panel_frame_shift;
        let ty = anchor[1] + left_y * panel_frame_shift;
        let tz = anchor[2];

        let dx = tx - cx;
        let dy = ty - cy;
        let dz = tz - cz;
        let horiz = (dx * dx + dy * dy).sqrt().max(0.001);
        let pitch_rad = dz.atan2(horiz);
        let yaw_look_rad = (-dx).atan2(dy);

        let h = self.cam_handle;
        let _ = call(SET_CAM_COORD, &args_set_cam_coord(h, cx, cy, cz));
        let _ = call(SET_CAM_ROT, &args_set_cam_rot(h, pitch_rad, 0.0, yaw_look_rad));
        let _ = call(SET_CAM_FOV, &args_set_cam_fov(h, fov_deg));

        // Re-assert rendering if the game's own idle camera tried to take over.
        let rendering = call(IS_CAM_RENDERING, &[pack_cam(h)]).is_ok_and(|r| r[0] & 0xff != 0);
        self.rendering = rendering;
        let yaw_err = {
            let mut d = (target_yaw_deg - yaw_deg_s) % 360.0;
            if d > 180.0 { d -= 360.0; }
            if d < -180.0 { d += 360.0; }
            d.abs()
        };
        let anchor_err = ((raw_anchor[0] - anchor[0]).powi(2)
            + (raw_anchor[1] - anchor[1]).powi(2)
            + (raw_anchor[2] - anchor[2]).powi(2))
        .sqrt();
        self.settled = rendering
            && (dist - target_dist).abs() < 0.015
            && (fov_deg - target_fov).abs() < 0.3
            && yaw_err < 0.8
            && (pitch_deg_s - target_pitch_deg).abs() < 0.8
            && anchor_err < 0.02;
        if !rendering {
            let _ = call(SET_CAM_ACTIVE, &[pack_cam(h), 1]);
            let _ = call(RENDER_SCRIPT_CAMS, &[1, 0, 0, 1, 0, 0]);
        }
    }

    /// Cleanly disables and destroys the scripted preview camera, returning
    /// control to GTA VI's normal gameplay camera.
    ///
    /// # Safety
    /// Must only be called on GTA VI's script thread.
    pub unsafe fn destroy<F>(&mut self, call: &mut F)
    where
        F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
    {
        if self.cam_handle >= 0 {
            let h = self.cam_handle;
            let _ = call(SET_CAM_ACTIVE, &[pack_cam(h), 0]);
            let _ = call(DESTROY_CAM, &[pack_cam(h), 0]);
            let _ = call(RENDER_SCRIPT_CAMS, &[0, 0, 0, 1, 0, 0]);
            super::bodysor_bridge::diag_log(format!(
                "camera: destroyed preview camera handle {h}"
            ));
            self.cam_handle = -1;
        }
        self.smooth_target = None;
        self.smooth_dist = None;
        self.smooth_fov = None;
        self.smooth_yaw_deg = None;
        self.smooth_pitch_deg = None;
        self.smooth_cam_z_off = None;
        self.active = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joaat_lower(s: &str) -> u32 {
        let mut h: u32 = 0;
        for b in s.bytes() {
            let c = if b.is_ascii_uppercase() { b + 32 } else { b };
            h = h.wrapping_add(u32::from(c));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h = h.wrapping_add(h << 15);
        h
    }

    #[test]
    fn default_scripted_camera_hash_matches_joaat() {
        assert_eq!(DEFAULT_SCRIPTED_CAMERA, joaat_lower("DEFAULT_SCRIPTED_CAMERA"));
        assert_eq!(DEFAULT_SCRIPTED_CAMERA, 0x0192_86A9);
    }

    #[test]
    fn vec3_pack_and_unpack_roundtrip() {
        let packed = pack_vec3(123.5, -45.25, 9.75);
        assert_eq!(packed[0] as u32, 123.5f32.to_bits());
        assert_eq!((packed[0] >> 32) as u32, (-45.25f32).to_bits());
        assert_eq!(packed[1] as u32, 9.75f32.to_bits());
        let unpacked = unpack_vec3([packed[0], packed[1], 0, 0]);
        assert_eq!(unpacked, [123.5, -45.25, 9.75]);
    }

    #[test]
    fn cam_native_cell_layouts_match_gta6_1021() {
        // CREATE_CAMERA(uint, bool) -> 2 cells
        let c = args_create_camera(false);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], u64::from(DEFAULT_SCRIPTED_CAMERA));
        assert_eq!(c[1], 0);

        // SET_CAM_COORD(int, vec3, bool) -> 4 cells
        let coord = args_set_cam_coord(7, 1.5, -2.5, 3.5);
        assert_eq!(coord.len(), 4);
        assert_eq!(coord[0], 7);
        assert_eq!(unpack_vec3([coord[1], coord[2], 0, 0]), [1.5, -2.5, 3.5]);
        assert_eq!(coord[3], 0);

        // SET_CAM_ROT(int, vec3, int, bool) -> 5 cells, radians
        let pitch = -0.15f32;
        let yaw = 1.57f32;
        let rot = args_set_cam_rot(7, pitch, 0.0, yaw);
        assert_eq!(rot.len(), 5);
        assert_eq!(rot[0], 7);
        assert_eq!(unpack_vec3([rot[1], rot[2], 0, 0]), [pitch, 0.0, yaw]);
        assert_eq!(rot[3], 2);
        assert_eq!(rot[4], 0);

        // SET_CAM_FOV(int, float) -> 2 cells
        let fov = args_set_cam_fov(7, 38.0);
        assert_eq!(fov.len(), 2);
        assert_eq!(fov[0], 7);
        assert_eq!(f32::from_bits(fov[1] as u32), 38.0);

        // GET_PED_BONE_COORDS(entity[2], int, vec3[2]) -> 5 cells
        let bone = args_get_ped_bone_coords([0x1111, 0x2222], HEAD_BONE_ID);
        assert_eq!(bone.len(), 5);
        assert_eq!(bone[0], 0x1111);
        assert_eq!(bone[1], 0x2222);
        assert_eq!(bone[2], u64::from(HEAD_BONE_ID));
    }
}
