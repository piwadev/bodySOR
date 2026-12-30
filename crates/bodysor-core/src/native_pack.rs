//! GTA VI 1.0.2.1 script-VM native argument packing helpers and unit tests.
//!
//! Verified against ACDevkit/Kerosene and GTA VI 1.0.2.1 native handlers:
//! - Entity/Ped handles: 2 script cells (`[u64; 2]`)
//! - Camera handles: 1 script cell (`i32 as u32 as u64`)
//! - Vector3: 2 packed script cells (`[x_bits | (y_bits << 32), z_bits]`)
//! - Rotations and headings: radians (`f32`)

pub const DEFAULT_SCRIPTED_CAMERA: u32 = 0x1928_6A9B;
pub const HEAD_BONE_ID: u32 = 31086;

#[inline]
pub fn pack_f32(v: f32) -> u64 {
    u64::from(v.to_bits())
}

#[inline]
pub fn pack_cam(handle: i32) -> u64 {
    u64::from(handle as u32)
}

#[inline]
pub fn pack_vec3(x: f32, y: f32, z: f32) -> [u64; 2] {
    let lo = u64::from(x.to_bits()) | (u64::from(y.to_bits()) << 32);
    let hi = u64::from(z.to_bits());
    [lo, hi]
}

#[inline]
pub fn unpack_vec3(cells: [u64; 4]) -> [f32; 3] {
    let x = f32::from_bits(cells[0] as u32);
    let y = f32::from_bits((cells[0] >> 32) as u32);
    let z = f32::from_bits(cells[1] as u32);
    [x, y, z]
}

/// CAM::CREATE_CAMERA(uint hash, bool active) -> 2 cells
pub fn args_create_camera(active: bool) -> [u64; 2] {
    [u64::from(DEFAULT_SCRIPTED_CAMERA), u64::from(active)]
}

/// CAM::SET_CAM_COORD(int cam, Vector3 pos, bool) -> 4 cells
pub fn args_set_cam_coord(cam: i32, x: f32, y: f32, z: f32) -> [u64; 4] {
    let [v0, v1] = pack_vec3(x, y, z);
    [pack_cam(cam), v0, v1, 0]
}

/// CAM::SET_CAM_ROT(int cam, Vector3 rot_rad, int order, bool) -> 5 cells
pub fn args_set_cam_rot(cam: i32, pitch_rad: f32, roll_rad: f32, yaw_rad: f32) -> [u64; 5] {
    let [v0, v1] = pack_vec3(pitch_rad, roll_rad, yaw_rad);
    [pack_cam(cam), v0, v1, 2, 0]
}

/// CAM::SET_CAM_FOV(int cam, float fov_deg) -> 2 cells
pub fn args_set_cam_fov(cam: i32, fov_deg: f32) -> [u64; 2] {
    [pack_cam(cam), pack_f32(fov_deg)]
}

/// CAM::RENDER_SCRIPT_CAMS(bool render, bool ease, int ease_ms, bool p3, bool p4, int p5) -> 6 cells
pub fn args_render_script_cams(render: bool, ease: bool, ease_ms: u32) -> [u64; 6] {
    [u64::from(render), u64::from(ease), u64::from(ease_ms), 1, 0, 0]
}

/// ENTITY::GET_ENTITY_COORDS(entity[2], bool alive) -> 3 cells
pub fn args_get_entity_coords(ped: [u64; 2], alive: bool) -> [u64; 3] {
    [ped[0], ped[1], u64::from(alive)]
}

/// ENTITY::GET_ENTITY_HEADING(entity[2]) -> 2 cells
pub fn args_get_entity_heading(ped: [u64; 2]) -> [u64; 2] {
    [ped[0], ped[1]]
}

/// PED::GET_PED_BONE_COORDS(entity[2], int bone_id, Vector3 offset[2]) -> 5 cells
pub fn args_get_ped_bone_coords(ped: [u64; 2], bone_id: u32) -> [u64; 5] {
    let [v0, v1] = pack_vec3(0.0, 0.0, 0.0);
    [ped[0], ped[1], u64::from(bone_id), v0, v1]
}

/// MetaPed wear native (0x33E80177B03DA5B6): (entity[2], u64 key_lo, u32 key_hi, bool) -> 5 cells
pub fn args_wear_native(ped: [u64; 2], key_lo: u64, key_hi: u32) -> [u64; 5] {
    [ped[0], ped[1], key_lo, u64::from(key_hi), 1]
}

/// MetaPed take-off native (0xD91AA37E72B91618): (entity[2], u32 item_hash) -> 3 cells
pub fn args_take_off_native(ped: [u64; 2], item_hash: u32) -> [u64; 3] {
    [ped[0], ped[1], u64::from(item_hash)]
}

/// Computes camera position and look target so the character is framed to the right
/// of the left-hand bodySOR panel for any heading/yaw angle in radians.
pub fn compute_panel_right_camera(
    anchor: [f32; 3],
    total_yaw_rad: f32,
    dist: f32,
    fov_deg: f32,
) -> ([f32; 3], [f32; 3]) {
    let fwd_x = -total_yaw_rad.sin();
    let fwd_y = total_yaw_rad.cos();
    // Viewer looks along -fwd, so viewer-left is (fwd_y, -fwd_x).
    let left_x = fwd_y;
    let left_y = -fwd_x;
    let shift = dist * (fov_deg * 0.5).to_radians().tan() * 0.34;
    let cam = [
        anchor[0] + fwd_x * dist + left_x * shift,
        anchor[1] + fwd_y * dist + left_y * shift,
        anchor[2],
    ];
    let target = [
        anchor[0] + left_x * shift,
        anchor[1] + left_y * shift,
        anchor[2],
    ];
    (cam, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vec3_packing_round_trips_exact_ieee754_bits() {
        let [lo, hi] = pack_vec3(-123.456, 789.012, -0.5);
        assert_eq!(lo as u32, (-123.456f32).to_bits());
        assert_eq!((lo >> 32) as u32, 789.012f32.to_bits());
        assert_eq!(hi as u32, (-0.5f32).to_bits());
        assert_eq!(unpack_vec3([lo, hi, 0, 0]), [-123.456, 789.012, -0.5]);
    }

    #[test]
    fn camera_and_ped_native_cell_counts_match_gta6_1021() {
        let ped = [0x1122_3344_5566_7788, 0x99AA_BBCC_DDEE_FF00];
        assert_eq!(args_create_camera(false), [u64::from(DEFAULT_SCRIPTED_CAMERA), 0]);
        assert_eq!(args_set_cam_coord(9, 1.0, 2.0, 3.0).len(), 4);
        assert_eq!(args_set_cam_coord(9, 1.0, 2.0, 3.0)[0], 9);

        let rot = args_set_cam_rot(9, -0.15, 0.0, std::f32::consts::FRAC_PI_2);
        assert_eq!(rot.len(), 5);
        assert_eq!(rot[0], 9);
        assert_eq!(unpack_vec3([rot[1], rot[2], 0, 0]), [-0.15, 0.0, std::f32::consts::FRAC_PI_2]);
        assert_eq!(rot[3], 2);
        assert_eq!(rot[4], 0);

        assert_eq!(args_set_cam_fov(9, 38.0), [9, u64::from(38.0f32.to_bits())]);
        assert_eq!(args_render_script_cams(true, true, 220), [1, 1, 220, 1, 0, 0]);
        assert_eq!(args_get_entity_coords(ped, true), [ped[0], ped[1], 1]);
        assert_eq!(args_get_entity_heading(ped), [ped[0], ped[1]]);
        assert_eq!(args_get_ped_bone_coords(ped, HEAD_BONE_ID).len(), 5);
        assert_eq!(args_wear_native(ped, 0xAA, 0xBB), [ped[0], ped[1], 0xAA, 0xBB, 1]);
        assert_eq!(args_take_off_native(ped, 0xDEAD_BEEF), [ped[0], ped[1], 0xDEAD_BEEF]);
    }

    #[test]
    fn camera_frames_ped_on_right_side_of_left_panel() {
        for deg in [0.0f32, 45.0, 90.0, 135.0, 180.0, 270.0] {
            let yaw = deg.to_radians();
            let anchor = [10.0, 20.0, 5.0];
            let (cam, target) = compute_panel_right_camera(anchor, yaw, 2.75, 38.0);
            // Viewer forward is normalize(target - cam)
            let vf = [target[0] - cam[0], target[1] - cam[1]];
            let vl = (vf[0] * vf[0] + vf[1] * vf[1]).sqrt();
            let vf = [vf[0] / vl, vf[1] / vl];
            // Viewer right = vf x (0,0,1) = (vf.y, -vf.x)
            let vr = [vf[1], -vf[0]];
            let to_ped = [anchor[0] - cam[0], anchor[1] - cam[1]];
            let right_proj = to_ped[0] * vr[0] + to_ped[1] * vr[1];
            assert!(
                right_proj > 0.2,
                "at yaw={deg} deg, ped should project to viewer-right (>0.2), got {right_proj}"
            );
        }
    }
}
