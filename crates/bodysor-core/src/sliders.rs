//! Body, height, face bone, and clothes-fit slider definitions.
//! Body control hashes and face bone definitions derived from ACDevkit/Kerosene (MIT License)
//! and viseSOR/CptnTrainer bodyshape tables for GTA VI 1.0.2.1.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyGroup {
    Chest,
    Belly,
    Hips,
    Legs,
    Arms,
    Back,
}

impl BodyGroup {
    pub const ALL: [BodyGroup; 6] = [
        BodyGroup::Chest,
        BodyGroup::Belly,
        BodyGroup::Hips,
        BodyGroup::Legs,
        BodyGroup::Arms,
        BodyGroup::Back,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BodyGroup::Chest => "Chest",
            BodyGroup::Belly => "Belly & Waist",
            BodyGroup::Hips => "Hips & Glutes",
            BodyGroup::Legs => "Legs",
            BodyGroup::Arms => "Arms & Shoulders",
            BodyGroup::Back => "Back & Neck",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    Shape = 0,
    Fat = 1,
    Muscle = 2,
}

#[derive(Debug, Clone, Copy)]
pub struct BodyControl {
    pub key: &'static str,
    pub label: &'static str,
    pub group: BodyGroup,
    pub more_hash: u32,
    pub less_hash: u32,
    pub kind: BodyKind,
}

pub const BODY_CTL_MIN: f32 = -0.5;
pub const BODY_CTL_MAX: f32 = 1.5;
pub const BODY_SLIDER_MIN_PCT: f32 = -100.0;
pub const BODY_SLIDER_MAX_PCT: f32 = 150.0;
pub const HEIGHT_MIN_PCT: f32 = 100.0;
pub const HEIGHT_MAX_PCT: f32 = 125.0;

pub const BODY_CONTROLS: &[BodyControl] = &[
    BodyControl { key: "chest_fat", label: "Chest Fat", group: BodyGroup::Chest, more_hash: 0xFBC18785, less_hash: 0x47164EB7, kind: BodyKind::Fat },
    BodyControl { key: "chest_muscle", label: "Chest Muscle", group: BodyGroup::Chest, more_hash: 0xF8CA1901, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "breast_size", label: "Breast Size", group: BodyGroup::Chest, more_hash: 0x377B0101, less_hash: 0x48F90678, kind: BodyKind::Shape },
    BodyControl { key: "breast_height", label: "Breast Height", group: BodyGroup::Chest, more_hash: 0xF9BC636E, less_hash: 0x12B6DD5F, kind: BodyKind::Shape },
    BodyControl { key: "breast_spacing", label: "Breast Spacing", group: BodyGroup::Chest, more_hash: 0xB3E7142F, less_hash: 0x36C800C8, kind: BodyKind::Shape },
    BodyControl { key: "breast_round", label: "Breast Roundness", group: BodyGroup::Chest, more_hash: 0x8A7D0C78, less_hash: 0xB2EFCB7F, kind: BodyKind::Shape },
    BodyControl { key: "cleavage", label: "Cleavage", group: BodyGroup::Chest, more_hash: 0xF9DC7B4C, less_hash: 0xC7717EDF, kind: BodyKind::Shape },
    BodyControl { key: "chest_height", label: "Chest Height", group: BodyGroup::Chest, more_hash: 0xA064C82B, less_hash: 0x9B89A2B0, kind: BodyKind::Shape },
    BodyControl { key: "belly_fat", label: "Belly Fat", group: BodyGroup::Belly, more_hash: 0xEFC858C0, less_hash: 0x74A5940E, kind: BodyKind::Fat },
    BodyControl { key: "belly_muscle", label: "Belly Muscle", group: BodyGroup::Belly, more_hash: 0x860A629A, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "belly_round", label: "Belly Roundness", group: BodyGroup::Belly, more_hash: 0xA1AEDE2A, less_hash: 0, kind: BodyKind::Shape },
    BodyControl { key: "love_handles", label: "Love Handles", group: BodyGroup::Belly, more_hash: 0xB0C81E7F, less_hash: 0x9FFEC641, kind: BodyKind::Fat },
    BodyControl { key: "love_handles_muscle", label: "Love Handles Muscle", group: BodyGroup::Belly, more_hash: 0x3F088CD7, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "hip_fat", label: "Hip Fat", group: BodyGroup::Hips, more_hash: 0x0978BF99, less_hash: 0x596B89F1, kind: BodyKind::Fat },
    BodyControl { key: "hip_muscle", label: "Hip Muscle", group: BodyGroup::Hips, more_hash: 0xFC1AAED3, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "hip_width", label: "Hip Width", group: BodyGroup::Hips, more_hash: 0x6C83D62B, less_hash: 0, kind: BodyKind::Shape },
    BodyControl { key: "hip_height", label: "Hip Height", group: BodyGroup::Hips, more_hash: 0xA64A2B22, less_hash: 0xEE16A69C, kind: BodyKind::Shape },
    BodyControl { key: "butt_fat", label: "Butt Fat", group: BodyGroup::Hips, more_hash: 0xB65F7951, less_hash: 0x1D70BFC2, kind: BodyKind::Fat },
    BodyControl { key: "butt_muscle", label: "Butt Muscle", group: BodyGroup::Hips, more_hash: 0x2267FEEB, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "butt_size", label: "Butt Size", group: BodyGroup::Hips, more_hash: 0x5A502AE2, less_hash: 0, kind: BodyKind::Shape },
    BodyControl { key: "thigh_fat", label: "Thigh Fat", group: BodyGroup::Legs, more_hash: 0x525A6395, less_hash: 0x7636CA63, kind: BodyKind::Fat },
    BodyControl { key: "thigh_muscle", label: "Thigh Muscle", group: BodyGroup::Legs, more_hash: 0x9E37DC2E, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "calf_fat", label: "Calf Fat", group: BodyGroup::Legs, more_hash: 0x4C92B04A, less_hash: 0xB3925C52, kind: BodyKind::Fat },
    BodyControl { key: "calf_muscle", label: "Calf Muscle", group: BodyGroup::Legs, more_hash: 0x798AA11F, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "shoulder_fat", label: "Shoulder Fat", group: BodyGroup::Arms, more_hash: 0x6D8264CA, less_hash: 0xFB039566, kind: BodyKind::Fat },
    BodyControl { key: "shoulder_muscle", label: "Shoulder Muscle", group: BodyGroup::Arms, more_hash: 0xAB82DA7B, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "upper_arm_fat", label: "Upper Arm Fat", group: BodyGroup::Arms, more_hash: 0xC8A41369, less_hash: 0x5A7029E5, kind: BodyKind::Fat },
    BodyControl { key: "upper_arm_muscle", label: "Upper Arm Muscle", group: BodyGroup::Arms, more_hash: 0x37657A6B, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "biceps", label: "Biceps", group: BodyGroup::Arms, more_hash: 0xC0FD5915, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "triceps", label: "Triceps", group: BodyGroup::Arms, more_hash: 0xA981E727, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "forearm_fat", label: "Forearm Fat", group: BodyGroup::Arms, more_hash: 0x7E5F130B, less_hash: 0x49C5AC98, kind: BodyKind::Fat },
    BodyControl { key: "forearm_muscle", label: "Forearm Muscle", group: BodyGroup::Arms, more_hash: 0x33C4E1EA, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "back_fat", label: "Back Fat", group: BodyGroup::Back, more_hash: 0x722B3991, less_hash: 0xE79422CF, kind: BodyKind::Fat },
    BodyControl { key: "back_muscle", label: "Back Muscle", group: BodyGroup::Back, more_hash: 0x083E8443, less_hash: 0, kind: BodyKind::Muscle },
    BodyControl { key: "neck_fat", label: "Neck Fat", group: BodyGroup::Back, more_hash: 0x334633C1, less_hash: 0xEFC4DBFF, kind: BodyKind::Fat },
    BodyControl { key: "neck_muscle", label: "Neck Muscle", group: BodyGroup::Back, more_hash: 0x97D111CF, less_hash: 0, kind: BodyKind::Muscle },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceSection {
    Head,
    Jaw,
    Cheeks,
    Eyes,
    Ears,
    Neck,
}

impl FaceSection {
    pub const ALL: [FaceSection; 6] = [
        FaceSection::Head,
        FaceSection::Jaw,
        FaceSection::Cheeks,
        FaceSection::Eyes,
        FaceSection::Ears,
        FaceSection::Neck,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FaceSection::Head => "Head",
            FaceSection::Jaw => "Jaw & Chin",
            FaceSection::Cheeks => "Cheeks",
            FaceSection::Eyes => "Eyes",
            FaceSection::Ears => "Ears",
            FaceSection::Neck => "Teeth & Neck",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceKind {
    ScaleSide,
    ScaleUp,
    ScaleFwd,
    ScaleAll,
    MoveSide,
    MoveUp,
    MoveFwd,
    MoveBack,
}

#[derive(Debug, Clone, Copy)]
pub struct FaceControl {
    pub key: &'static str,
    pub label: &'static str,
    pub section: FaceSection,
    pub bones: [&'static str; 2],
    pub kind: FaceKind,
    pub lo: f32,
    pub hi: f32,
}

pub const FACE_CONTROLS: &[FaceControl] = &[
    FaceControl { key: "head_w", label: "Head Width", section: FaceSection::Head, bones: ["bm_head", ""], kind: FaceKind::ScaleSide, lo: -0.15, hi: 0.10 },
    FaceControl { key: "head_h", label: "Head Height", section: FaceSection::Head, bones: ["bm_head", ""], kind: FaceKind::ScaleUp, lo: -0.15, hi: 0.10 },
    FaceControl { key: "head_d", label: "Head Depth", section: FaceSection::Head, bones: ["bm_head", ""], kind: FaceKind::ScaleFwd, lo: -0.15, hi: 0.10 },
    FaceControl { key: "occ", label: "Back of Head", section: FaceSection::Head, bones: ["bm_occipitalis", ""], kind: FaceKind::MoveBack, lo: -0.010, hi: 0.012 },
    FaceControl { key: "jaw_s", label: "Jaw Size", section: FaceSection::Jaw, bones: ["fb_jaw", ""], kind: FaceKind::ScaleAll, lo: -0.12, hi: 0.12 },
    FaceControl { key: "jaw_w", label: "Jaw Width", section: FaceSection::Jaw, bones: ["fb_jaw", ""], kind: FaceKind::ScaleSide, lo: -0.25, hi: 0.25 },
    FaceControl { key: "jaw_f", label: "Jaw Forward", section: FaceSection::Jaw, bones: ["fb_jaw", ""], kind: FaceKind::MoveFwd, lo: -0.012, hi: 0.012 },
    FaceControl { key: "jaw_u", label: "Jaw Height", section: FaceSection::Jaw, bones: ["fb_jaw", ""], kind: FaceKind::MoveUp, lo: -0.012, hi: 0.012 },
    FaceControl { key: "chin_s", label: "Chin Size", section: FaceSection::Jaw, bones: ["bm_chin", ""], kind: FaceKind::ScaleAll, lo: -0.30, hi: 0.30 },
    FaceControl { key: "chin_w", label: "Chin Width", section: FaceSection::Jaw, bones: ["bm_chin", ""], kind: FaceKind::ScaleSide, lo: -0.30, hi: 0.30 },
    FaceControl { key: "chin_f", label: "Chin Forward", section: FaceSection::Jaw, bones: ["bm_chin", ""], kind: FaceKind::MoveFwd, lo: -0.012, hi: 0.012 },
    FaceControl { key: "chin_u", label: "Chin Height", section: FaceSection::Jaw, bones: ["bm_chin", ""], kind: FaceKind::MoveUp, lo: -0.012, hi: 0.012 },
    FaceControl { key: "cheek_s", label: "Cheek Fullness", section: FaceSection::Cheeks, bones: ["bm_l_cheek", "bm_r_cheek"], kind: FaceKind::ScaleAll, lo: -0.30, hi: 0.30 },
    FaceControl { key: "cheek_o", label: "Cheeks Out", section: FaceSection::Cheeks, bones: ["bm_l_cheek", "bm_r_cheek"], kind: FaceKind::MoveSide, lo: -0.010, hi: 0.010 },
    FaceControl { key: "cheek_u", label: "Cheek Height", section: FaceSection::Cheeks, bones: ["bm_l_cheek", "bm_r_cheek"], kind: FaceKind::MoveUp, lo: -0.010, hi: 0.010 },
    FaceControl { key: "eye_s", label: "Eye Size", section: FaceSection::Eyes, bones: ["fb_l_eyeball", "fb_r_eyeball"], kind: FaceKind::ScaleAll, lo: -0.12, hi: 0.12 },
    FaceControl { key: "eye_o", label: "Eye Spacing", section: FaceSection::Eyes, bones: ["fb_l_eyeball", "fb_r_eyeball"], kind: FaceKind::MoveSide, lo: -0.004, hi: 0.004 },
    FaceControl { key: "eye_u", label: "Eye Height", section: FaceSection::Eyes, bones: ["fb_l_eyeball", "fb_r_eyeball"], kind: FaceKind::MoveUp, lo: -0.004, hi: 0.004 },
    FaceControl { key: "eye_f", label: "Eye Depth", section: FaceSection::Eyes, bones: ["fb_l_eyeball", "fb_r_eyeball"], kind: FaceKind::MoveFwd, lo: -0.004, hi: 0.004 },
    FaceControl { key: "iris_s", label: "Iris Size", section: FaceSection::Eyes, bones: ["fb_l_iris", "fb_r_iris"], kind: FaceKind::ScaleAll, lo: -0.25, hi: 0.25 },
    FaceControl { key: "pupil_s", label: "Pupil Size", section: FaceSection::Eyes, bones: ["fb_l_pupil", "fb_r_pupil"], kind: FaceKind::ScaleAll, lo: -0.50, hi: 0.80 },
    FaceControl { key: "ear_s", label: "Ear Size", section: FaceSection::Ears, bones: ["earrig_l_canal", "earrig_r_canal"], kind: FaceKind::ScaleAll, lo: -0.25, hi: 0.30 },
    FaceControl { key: "ear_o", label: "Ears Out", section: FaceSection::Ears, bones: ["earrig_l_canal", "earrig_r_canal"], kind: FaceKind::MoveSide, lo: -0.008, hi: 0.008 },
    FaceControl { key: "ear_u", label: "Ear Height", section: FaceSection::Ears, bones: ["earrig_l_canal", "earrig_r_canal"], kind: FaceKind::MoveUp, lo: -0.008, hi: 0.008 },
    FaceControl { key: "ear_lobe", label: "Earlobe Size", section: FaceSection::Ears, bones: ["earrig_l_lobe", "earrig_r_lobe"], kind: FaceKind::ScaleAll, lo: -0.40, hi: 0.60 },
    FaceControl { key: "ear_top_u", label: "Ear Tips Height", section: FaceSection::Ears, bones: ["earrig_l_top", "earrig_r_top"], kind: FaceKind::MoveUp, lo: -0.006, hi: 0.008 },
    FaceControl { key: "ear_top_o", label: "Ear Tips Out", section: FaceSection::Ears, bones: ["earrig_l_top", "earrig_r_top"], kind: FaceKind::MoveSide, lo: -0.006, hi: 0.008 },
    FaceControl { key: "teeth_s", label: "Teeth Size", section: FaceSection::Neck, bones: ["fb_teeth_root_top", "fb_teeth_root_bot"], kind: FaceKind::ScaleAll, lo: -0.12, hi: 0.15 },
    FaceControl { key: "throat", label: "Throat", section: FaceSection::Neck, bones: ["bm_throat2", ""], kind: FaceKind::MoveFwd, lo: -0.008, hi: 0.010 },
    FaceControl { key: "neck_w", label: "Neck Sides", section: FaceSection::Neck, bones: ["bm_l_mastoid2", "bm_r_mastoid2"], kind: FaceKind::MoveSide, lo: -0.008, hi: 0.010 },
];

#[derive(Debug, Clone, Copy)]
pub struct FitControl {
    pub key: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub min_cm: f32,
    pub max_cm: f32,
}

pub const FIT_CONTROLS: &[FitControl] = &[
    FitControl { key: "chest", label: "Chest Fit", desc: "Loosen or tighten clothes around the chest.", min_cm: -6.0, max_cm: 10.0 },
    FitControl { key: "waist", label: "Waist Fit", desc: "Loosen or tighten clothes around the waist and stomach.", min_cm: -6.0, max_cm: 10.0 },
    FitControl { key: "hips", label: "Hips Fit", desc: "Loosen or tighten clothes around the hips and seat.", min_cm: -6.0, max_cm: 10.0 },
    FitControl { key: "legs", label: "Legs Fit", desc: "Loosen or tighten clothes around thighs and knees.", min_cm: -6.0, max_cm: 10.0 },
    FitControl { key: "shoulders", label: "Shoulders Fit", desc: "Loosen or tighten clothes around shoulders and neck.", min_cm: -6.0, max_cm: 10.0 },
    FitControl { key: "bust", label: "Bust Fit", desc: "Adjust bra or top bust fit.", min_cm: -6.0, max_cm: 10.0 },
    FitControl { key: "shoulder_w", label: "Shoulder Width", desc: "Widen both shoulders together with worn clothing.", min_cm: 0.0, max_cm: 10.0 },
    FitControl { key: "arm_len", label: "Arm Length", desc: "Lengthen arms together with worn sleeves.", min_cm: 0.0, max_cm: 10.0 },
];

pub fn bone_tag(name: &str) -> u16 {
    let mut h: u32 = 0;
    for b in name.bytes() {
        let ch = if b.is_ascii_lowercase() { b - 32 } else { b };
        h = (h << 4).wrapping_add(ch as u32);
        let top = h & 0xF000_0000;
        h = (h ^ (top >> 24)) & !top;
    }
    ((h % 0xFE8F) + 0x170) as u16
}

#[derive(Debug, Clone, Copy)]
pub struct BodyPreset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

pub const BODY_PRESETS: &[BodyPreset] = &[
    BodyPreset {
        name: "Default",
        description: "Natural character proportions (all body morphs at 0%).",
        values: &[],
    },
    BodyPreset {
        name: "Athletic",
        description: "Toned muscle across chest, core, shoulders, and legs.",
        values: &[
            ("chest_muscle", 45.0), ("belly_muscle", 40.0), ("belly_fat", -25.0),
            ("biceps_muscle", 45.0), ("forearm_muscle", 35.0), ("thigh_muscle", 45.0),
            ("calf_muscle", 35.0), ("upper_back_muscle", 40.0), ("shoulder_muscle", 40.0),
        ],
    },
    BodyPreset {
        name: "Heavy Lifter",
        description: "Broad upper body, high muscle mass, thick arms and thighs.",
        values: &[
            ("chest_muscle", 95.0), ("chest_fat", 20.0), ("belly_muscle", 60.0),
            ("biceps_muscle", 100.0), ("forearm_muscle", 80.0), ("shoulder_muscle", 90.0),
            ("upper_back_muscle", 85.0), ("thigh_muscle", 85.0), ("calf_muscle", 70.0),
            ("neck_muscle", 60.0),
        ],
    },
    BodyPreset {
        name: "Lean & Slim",
        description: "Reduced body fat with light athletic definition.",
        values: &[
            ("chest_fat", -40.0), ("belly_fat", -55.0), ("love_handles", -50.0),
            ("hip_fat", -35.0), ("thigh_fat", -35.0), ("biceps_fat", -30.0),
            ("belly_muscle", 25.0),
        ],
    },
    BodyPreset {
        name: "Curvy",
        description: "Fuller chest, hips, and glutes with a tapered waist.",
        values: &[
            ("breast_size", 55.0), ("hip_width", 55.0), ("hip_fat", 35.0),
            ("butt_size", 60.0), ("thigh_fat", 25.0), ("belly_fat", -25.0),
        ],
    },
    BodyPreset {
        name: "Heavy Set",
        description: "Fuller overall frame across torso, hips, and limbs.",
        values: &[
            ("chest_fat", 65.0), ("belly_fat", 85.0), ("belly_round", 65.0),
            ("love_handles", 75.0), ("hip_fat", 60.0), ("thigh_fat", 55.0),
            ("biceps_fat", 45.0),
        ],
    },
];
