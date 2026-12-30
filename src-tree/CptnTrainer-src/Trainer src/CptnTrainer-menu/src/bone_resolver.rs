//! Bone resolution shared by Skeleton ESP and the aimbot.
use std::collections::HashMap;

pub const NAMES: [&[&str]; 16] = [
    &["SKEL_Head"],
    &["SKEL_Neck_1", "SKEL_Neck1", "SKEL_Neck0", "SKEL_Neck2"],
    &["SKEL_Spine4", "SKEL_Spine5", "SKEL_Spine3", "SKEL_Spine2"],
    &["SKEL_Pelvis", "SKEL_Spine_Root", "SKEL_ROOT"],
    &["SKEL_L_UpperArm", "SKEL_L_Clavicle"],
    &["SKEL_L_Forearm"],
    &["SKEL_L_Hand"],
    &["SKEL_R_UpperArm", "SKEL_R_Clavicle"],
    &["SKEL_R_Forearm"],
    &["SKEL_R_Hand"],
    &["SKEL_L_Thigh"],
    &["SKEL_L_Calf"],
    &["SKEL_L_Foot"],
    &["SKEL_R_Thigh"],
    &["SKEL_R_Calf"],
    &["SKEL_R_Foot"],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Strategy {
    ByName,
    Direct,
    PedIndex,
    NamedCoords,
    OldIds,
}

pub const STRATEGIES: [Strategy; 5] = [
    Strategy::ByName,
    Strategy::Direct,
    Strategy::PedIndex,
    Strategy::NamedCoords,
    Strategy::OldIds,
];

impl Strategy {
    pub fn name(self) -> &'static str {
        match self {
            Self::ByName => "GET_ENTITY_BONE_INDEX_BY_NAME + GET_WORLD_POSITION_OF_ENTITY_BONE",
            Self::Direct => "kBoneIndex + GET_WORLD_POSITION_OF_ENTITY_BONE",
            Self::PedIndex => "GET_PED_BONE_INDEX + GET_WORLD_POSITION_OF_ENTITY_BONE",
            Self::NamedCoords => "GET_PED_BONE_COORDS with joaat name",
            Self::OldIds => "GET_PED_BONE_COORDS with old bone ids",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PedId {
    pub entity: usize,
    pub guid: [u64; 2],
    pub generation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    ped: PedId,
    strategy: Strategy,
    name: u32,
}

pub trait Source {
    fn index(&mut self, strategy: Strategy, hash: u32) -> i32;
    fn world(&mut self, index: i32) -> Option<[f32; 3]>;
    fn coords(&mut self, id: u64) -> Option<[f32; 3]>;
}

pub const CACHE_LIMIT: usize = 2048;

pub fn valid_index(index: i32) -> Option<i32> {
    (0..=4096).contains(&index).then_some(index)
}

fn hash(name: &str) -> u32 {
    let mut h = 0u32;
    for c in name.to_ascii_lowercase().bytes() {
        h = h.wrapping_add(u32::from(c));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

struct Named {
    name: &'static str,
    hash: u32,
}

fn names() -> &'static Vec<Vec<Named>> {
    static TABLE: std::sync::OnceLock<Vec<Vec<Named>>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        NAMES
            .iter()
            .map(|list| list.iter().map(|&name| Named { name, hash: hash(name) }).collect())
            .collect()
    })
}

#[derive(Default)]
pub struct Resolver {
    cache: HashMap<Key, i32>,
    locked: Option<Strategy>,
    probe_start: Option<u64>,
    probes: u8,
    note_frame: Option<u64>,
    sample: Option<PedId>,
}

impl Resolver {
    pub fn locked(&self) -> Option<Strategy> {
        self.locked
    }

    fn index<S: Source>(&mut self, ped: PedId, strategy: Strategy, name: u32, src: &mut S) -> Option<i32> {
        let key = Key { ped, strategy, name };
        if let Some(&cached) = self.cache.get(&key) {
            return valid_index(cached);
        }
        let found = valid_index(src.index(strategy, name)).unwrap_or(-1);
        if self.cache.len() >= CACHE_LIMIT {
            self.cache.clear();
        }
        self.cache.insert(key, found);
        valid_index(found)
    }

    fn bone<S: Source>(&mut self, ped: PedId, strategy: Strategy, slot: usize, src: &mut S) -> Option<[f32; 3]> {
        if strategy == Strategy::OldIds {
            return src.coords(crate::skeleton::BONES[slot]);
        }
        for n in &names()[slot] {
            if strategy == Strategy::NamedCoords {
                if let Some(p) = src.coords(u64::from(n.hash))
                    && p.iter().all(|c| c.is_finite())
                    && p != [0.0; 3]
                {
                    return Some(p);
                }
                continue;
            }
            if let Some(index) = self.index(ped, strategy, n.hash, src)
                && let Some(p) = src.world(index)
                && p.iter().all(|c| c.is_finite())
            {
                return Some(p);
            }
        }
        None
    }

    fn all<S: Source>(&mut self, ped: PedId, strategy: Strategy, src: &mut S) -> Vec<Option<[f32; 3]>> {
        (0..NAMES.len()).map(|slot| self.bone(ped, strategy, slot, src)).collect()
    }

    /// Tries every strategy on at most two peds per 30-frame window.
    /// Locks only when a full plausible skeleton is found.
    fn probe<S: Source>(&mut self, frame: u64, ped: PedId, pos: [f32; 3], src: &mut S) -> Option<Vec<Option<[f32; 3]>>> {
        let new_window = self
            .probe_start
            .is_none_or(|start| frame < start || frame - start >= 30);
        if new_window {
            self.probe_start = Some(frame);
            self.probes = 0;
            // A skeleton may not have been ready on the previous attempt.
            self.cache.retain(|_, v| *v >= 0);
        }
        if self.probes >= 2 {
            return None;
        }
        self.probes += 1;
        for s in STRATEGIES {
            let bones = self.all(ped, s, src);
            if crate::skeleton::build_figure(pos, &bones, false).is_some() {
                self.locked = Some(s);
                self.sample = Some(ped);
                self.note_frame = None;
                // Drop indices cached by strategies that did not work.
                self.cache.retain(|k, _| k.strategy == s);
                return Some(bones);
            }
        }
        self.sample = Some(ped);
        None
    }

    pub fn skeleton<S: Source>(&mut self, frame: u64, ped: PedId, pos: [f32; 3], src: &mut S) -> Option<Vec<Option<[f32; 3]>>> {
        match self.locked {
            Some(s) => Some(self.all(ped, s, src)),
            None => self.probe(frame, ped, pos, src),
        }
    }

    /// Head and chest for the aimbot, using the same locked strategy.
    pub fn aim<S: Source>(&mut self, frame: u64, ped: PedId, pos: [f32; 3], src: &mut S) -> (Option<[f32; 3]>, Option<[f32; 3]>) {
        match self.locked {
            Some(s) => {
                let head = self.bone(ped, s, 0, src);
                let chest = self.bone(ped, s, 2, src);
                (head, chest)
            }
            None => match self.probe(frame, ped, pos, src) {
                Some(b) => (b[0], b[2]),
                None => (None, None),
            },
        }
    }

    /// Head, neck, chest and pelvis for the aimbot, using the locked strategy.
    pub fn aim4<S: Source>(&mut self, frame: u64, ped: PedId, pos: [f32; 3], src: &mut S) -> [Option<[f32; 3]>; 4] {
        match self.locked {
            Some(s) => [
                self.bone(ped, s, 0, src),
                self.bone(ped, s, 1, src),
                self.bone(ped, s, 2, src),
                self.bone(ped, s, 3, src),
            ],
            None => match self.probe(frame, ped, pos, src) {
                Some(b) => [b[0], b[1], b[2], b[3]],
                None => [None; 4],
            },
        }
    }

    pub fn update_note(&mut self, frame: u64, ped: Option<PedId>) {
        let due = self
            .note_frame
            .is_none_or(|last| frame < last || frame - last >= 60);
        if !due {
            return;
        }
        self.note_frame = Some(frame);
        if ped.is_some() {
            self.sample = ped;
        }
        let mut indices = Vec::new();
        if let (Some(p), Some(s)) = (self.sample, self.locked) {
            for list in names() {
                for n in list {
                    if let Some(&i) = self.cache.get(&Key { ped: p, strategy: s, name: n.hash }) {
                        indices.push(format!("{}={i}", n.name));
                        if i >= 0 {
                            break;
                        }
                    }
                }
            }
        }
        crate::skeleton::set_bone_note(format!(
            "Bone strategy: {}\nResolved indices: {}\nCached bone entries: {}",
            self.locked.map_or("none yet", Strategy::name),
            if indices.is_empty() { "none".into() } else { indices.join(", ") },
            self.cache.len()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points() -> [[f32; 3]; 16] {
        [
            [10.0, 20.0, 30.7],
            [10.0, 20.0, 30.55],
            [10.0, 20.0, 30.3],
            [10.0, 20.0, 30.0],
            [9.8, 20.0, 30.5],
            [9.6, 20.0, 30.3],
            [9.5, 20.0, 30.1],
            [10.2, 20.0, 30.5],
            [10.4, 20.0, 30.3],
            [10.5, 20.0, 30.1],
            [9.9, 20.0, 29.9],
            [9.9, 20.0, 29.5],
            [9.9, 20.0, 29.1],
            [10.1, 20.0, 29.9],
            [10.1, 20.0, 29.5],
            [10.1, 20.0, 29.1],
        ]
    }

    #[derive(Default)]
    struct Fake {
        bad_primary: bool,
        absurd: bool,
        lookups: Vec<(Strategy, u32)>,
    }

    impl Source for Fake {
        fn index(&mut self, strategy: Strategy, h: u32) -> i32 {
            self.lookups.push((strategy, h));
            if self.absurd && strategy == Strategy::ByName {
                return 9000;
            }
            if strategy == Strategy::ByName && self.bad_primary {
                return 0;
            }
            if h == hash("SKEL_Neck_1") {
                return -1;
            }
            for (i, list) in names().iter().enumerate() {
                if list.iter().any(|n| n.hash == h) {
                    return i as i32 + 10;
                }
            }
            -1
        }
        fn world(&mut self, i: i32) -> Option<[f32; 3]> {
            if i == 0 {
                return Some([10.0, 20.0, 30.0]);
            }
            points().get((i - 10) as usize).copied()
        }
        fn coords(&mut self, _: u64) -> Option<[f32; 3]> {
            None
        }
    }

    fn ped(id: u64) -> PedId {
        PedId { entity: 0x1000, guid: [id, id + 100], generation: 0x1FFFF }
    }

    #[test]
    fn each_name_resolves_to_its_own_cached_index() {
        let mut r = Resolver::default();
        let mut f = Fake::default();
        let pos = [10.0, 20.0, 30.0];
        let b = r.skeleton(1, ped(1), pos, &mut f).unwrap();
        assert_eq!(r.locked(), Some(Strategy::ByName));
        assert_eq!(b, points().iter().copied().map(Some).collect::<Vec<_>>());
        let count = f.lookups.len();
        assert!(f.lookups.iter().any(|(_, h)| *h == hash("SKEL_Neck_1")));
        assert!(f.lookups.iter().any(|(_, h)| *h == hash("SKEL_Neck1")));
        let aim = r.aim(2, ped(1), pos, &mut f);
        assert_eq!(aim, (Some(points()[0]), Some(points()[2])));
        assert_eq!(f.lookups.len(), count, "second read uses the cache");
        // A different ped at the same address must be resolved again.
        r.aim(3, ped(2), pos, &mut f);
        assert_eq!(f.lookups.len(), count + 2);
    }

    #[test]
    fn origin_and_absurd_indices_do_not_lock_and_probes_are_limited() {
        let mut r = Resolver::default();
        let mut f = Fake { bad_primary: true, ..Default::default() };
        let pos = [10.0, 20.0, 30.0];
        let aim = r.aim(100, ped(1), pos, &mut f);
        assert_eq!(r.locked(), Some(Strategy::Direct));
        assert_eq!(aim.0, Some(points()[0]));

        let mut r = Resolver::default();
        let mut f = Fake { absurd: true, ..Default::default() };
        r.skeleton(0, ped(1), pos, &mut f);
        assert_eq!(r.locked(), Some(Strategy::Direct));
        assert_eq!(valid_index(-1), None);
        assert_eq!(valid_index(4097), None);
        assert_eq!(valid_index(0), Some(0));

        struct Nothing(usize);
        impl Source for Nothing {
            fn index(&mut self, _: Strategy, _: u32) -> i32 { self.0 += 1; -1 }
            fn world(&mut self, _: i32) -> Option<[f32; 3]> { None }
            fn coords(&mut self, _: u64) -> Option<[f32; 3]> { Some([10.0, 20.0, 30.0]) }
        }
        let mut r = Resolver::default();
        let mut n = Nothing(0);
        for id in 0..12 {
            assert!(r.skeleton(10, ped(id), pos, &mut n).is_none());
        }
        assert_eq!(r.locked(), None);
        assert_eq!(r.probes, 2);
        let calls = n.0;
        for frame in 11..40 {
            r.aim(frame, ped(20), pos, &mut n);
        }
        assert_eq!(n.0, calls);
        r.aim(40, ped(20), pos, &mut n);
        assert!(n.0 > calls);
    }

    #[test]
    fn cache_is_bounded() {
        let mut r = Resolver::default();
        let mut f = Fake::default();
        for id in 0..CACHE_LIMIT as u64 + 20 {
            r.index(ped(id + 1), Strategy::ByName, hash("SKEL_Head"), &mut f);
            assert!(r.cache.len() <= CACHE_LIMIT);
        }
    }

}
