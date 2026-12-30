//! Real GTA VI 1.0.2.1 scripted preview camera for bodySOR.
//!
//! All native hashes corroborated against GTA VI 1.0.2.1 native table
//! (`/tmp/v05/natives.json` & `ACDevkit/Kerosene` `here_camera.cpp`).
//! Runs exclusively on the game's script thread via `Game::native`.

use bodysor_core::ui::CameraPreset;

pub const CREATE_CAMERA: u64 = 0x15B9_93B9_A832_0786;
pub const DESTROY_CAM: u64 = 0x2802_AEBA_B198_1F49;
pub const RENDER_SCRIPT_CAMS: u64 = 0x1B6B_D1B0_CCD7_EE98;
pub const SET_CAM_ACTIVE: u64 = 0x9EC7_FF37_78D6_A435;
pub const SET_CAM_COORD: u64 = 0x611B_6219_0611_82BE;
pub const SET_CAM_FOV: u64 = 0x7726_2BD6_D899_91A6;
pub const SET_CAM_ROT: u64 = 0xF528_78E6_9C20_597E;
pub const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
pub const ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;

/// Default scripted camera type hash: joaat("DEFAULT_SCRIPTED_CAMERA") = 0x19286A9.
const DEFAULT_SCRIPTED_CAMERA: u64 = 0x0192_86A9;

#[derive(Clone, Copy, Debug)]
pub struct PreviewCamState {
    pub active: bool,
    pub preset: CameraPreset,
    pub yaw_deg: f32,
    pub zoom: f32,
    pub cam_handle: [u64; 2],
}

impl Default for PreviewCamState {
    fn default() -> Self {
        Self {
            active: false,
            preset: CameraPreset::FullBody,
            yaw_deg: 0.0,
            zoom: 1.0,
            cam_handle: [0, 0],
        }
    }
}

impl PreviewCamState {
    /// Updates or creates the scripted preview camera around the live player ped.
    ///
    /// # Safety
    /// Must only be called on GTA VI's script thread.
    pub unsafe fn tick<F>(&mut self, ped: [u64; 2], mut call: F)
    where
        F: FnMut(u64, &[u64]) -> Result<[u64; 4], String>,
    {
        if !self.active {
            unsafe { self.destroy(&mut call) };
            return;
        }
        if ped[0] == 0 {
            return;
        }

        // Read ped world position and heading.
        let Ok(coords) = call(GET_ENTITY_COORDS, &[ped[0], ped[1], 1]) else {
            return;
        };
        let px = f32::from_bits(coords[0] as u32);
        let py = f32::from_bits(coords[1] as u32);
        let pz = f32::from_bits(coords[2] as u32);
        if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
            return;
        }
        let heading = call(ENTITY_HEADING, &[ped[0], ped[1]])
            .map(|r| f32::from_bits(r[0] as u32))
            .unwrap_or(0.0);

        // Create camera lazily if not yet allocated.
        if self.cam_handle[0] == 0 {
            match call(CREATE_CAMERA, &[DEFAULT_SCRIPTED_CAMERA, 1]) {
                Ok(h) if h[0] != 0 => {
                    self.cam_handle = [h[0], h[1]];
                    let _ = call(SET_CAM_ACTIVE, &[h[0], h[1], 1]);
                    let _ = call(RENDER_SCRIPT_CAMS, &[1, 1, 250, 1, 0, 0]);
                }
                _ => return,
            }
        }

        // Compute camera offset & look-at target for the active preset.
        // In GTA world space, forward from heading h (deg) is (-sin(h), cos(h)).
        let (base_angle_offset, base_dist, z_offset, target_z, fov) = match self.preset {
            CameraPreset::Front => (0.0f32, 2.25f32, 0.25f32, 0.15f32, 42.0f32),
            CameraPreset::Side => (90.0f32, 2.35f32, 0.20f32, 0.12f32, 42.0f32),
            CameraPreset::Back => (180.0f32, 2.35f32, 0.25f32, 0.15f32, 44.0f32),
            CameraPreset::FullBody => (12.0f32, 3.05f32, 0.18f32, 0.05f32, 46.0f32),
            CameraPreset::FaceCloseUp => (0.0f32, 0.92f32, 0.64f32, 0.62f32, 34.0f32),
        };

        let dist = (base_dist / self.zoom.clamp(0.6, 2.0)).clamp(0.55, 5.5);
        // Shift camera slightly left so the character frames cleanly on the right
        // side of the screen, unobstructed by bodySOR's left studio panel.
        let total_deg = heading + base_angle_offset + self.yaw_deg;
        let rad = total_deg.to_radians();
        let fwd_x = -rad.sin();
        let fwd_y = rad.cos();
        // Right vector relative to camera viewing toward ped
        let right_x = rad.cos();
        let right_y = rad.sin();
        let side_shift = if matches!(self.preset, CameraPreset::FaceCloseUp) {
            -0.16
        } else {
            -0.45
        };

        let cx = px + fwd_x * dist + right_x * side_shift;
        let cy = py + fwd_y * dist + right_y * side_shift;
        let cz = pz + z_offset;

        // Look vector from camera to ped target
        let tx = px + right_x * side_shift * 0.55;
        let ty = py + right_y * side_shift * 0.55;
        let tz = pz + target_z;

        let dx = tx - cx;
        let dy = ty - cy;
        let dz = tz - cz;
        let horiz = (dx * dx + dy * dy).sqrt().max(0.001);
        let pitch_deg = dz.atan2(horiz).to_degrees();
        let yaw_look_deg = (-dx).atan2(dy).to_degrees();

        let h = self.cam_handle;
        let _ = call(
            SET_CAM_COORD,
            &[
                h[0],
                h[1],
                u64::from(cx.to_bits()),
                u64::from(cy.to_bits()),
                u64::from(cz.to_bits()),
            ],
        );
        let _ = call(
            SET_CAM_ROT,
            &[
                h[0],
                h[1],
                u64::from(pitch_deg.to_bits()),
                u64::from(0.0f32.to_bits()),
                u64::from(yaw_look_deg.to_bits()),
                2,
            ],
        );
        let _ = call(SET_CAM_FOV, &[h[0], h[1], u64::from(fov.to_bits())]);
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
        if self.cam_handle[0] != 0 {
            let h = self.cam_handle;
            let _ = call(RENDER_SCRIPT_CAMS, &[0, 1, 200, 1, 0, 0]);
            let _ = call(SET_CAM_ACTIVE, &[h[0], h[1], 0]);
            let _ = call(DESTROY_CAM, &[h[0], h[1], 0]);
            self.cam_handle = [0, 0];
        }
        self.active = false;
    }
}
