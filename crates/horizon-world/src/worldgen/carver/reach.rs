//! What carver paths are walked for: the cells of one chunk, or the chunks an
//! origin's paths can carve at all.
use super::{WorldCarver, WorldGenerationContext, large_feature_random};
use horizon_core::{
    carving::{CarveError, CarverOutput, can_reach, carve_ellipsoid_with_budget},
    jmath::floor_i32,
    position::ChunkPos,
};
use std::{convert::Infallible, sync::Arc};

/// Receives the ellipsoids of a carver's paths.
pub(super) trait PathTarget {
    type Error;
    /// Whether a canyon's width factors, one per Y of `context`, cover every Y it carves.
    fn is_within(&self, context: WorldGenerationContext) -> bool;
    /// Whether the rest of a path can still carve something.
    fn can_reach(&self, x: f64, z: f64, step: i32, end: i32, thickness: f32) -> bool;
    /// Whether an ellipsoid at most `radius` wide carves nothing.
    fn is_far(&self, x: f64, z: f64, radius: f64) -> bool;
    fn ellipsoid(
        &mut self,
        center: [f64; 3],
        horizontal: f64,
        vertical: f64,
        skip: impl FnMut([f64; 3], i32) -> bool,
    ) -> Result<(), CarveError<Self::Error>>;
}

/// The cells of one chunk, at most 2^24 of them tested.
pub(super) struct ChunkCells<'a, O> {
    chunk: ChunkPos,
    center: [f64; 2],
    output: &'a mut O,
    budget: usize,
}
impl<'a, O> ChunkCells<'a, O> {
    pub fn new(chunk: ChunkPos, output: &'a mut O) -> Self {
        let center = |chunk: i32| f64::from(chunk.wrapping_shl(4).wrapping_add(8));
        Self {
            chunk,
            center: [center(chunk.x), center(chunk.z)],
            output,
            budget: 1 << 24,
        }
    }
}
impl<O: CarverOutput> PathTarget for ChunkCells<'_, O> {
    type Error = O::Error;
    fn is_within(&self, context: WorldGenerationContext) -> bool {
        self.output.min_y() >= context.min_y
            && i64::from(self.output.max_y())
                <= i64::from(context.min_y) + i64::from(context.height)
    }
    fn can_reach(&self, x: f64, z: f64, step: i32, end: i32, thickness: f32) -> bool {
        can_reach(self.chunk, x, z, step, end, thickness)
    }
    /// Every column center is within 11 blocks of the chunk center (7.5 * sqrt(2)).
    fn is_far(&self, x: f64, z: f64, radius: f64) -> bool {
        let (dx, dz) = (x - self.center[0], z - self.center[1]);
        dx * dx + dz * dz > (11. + radius) * (11. + radius)
    }
    fn ellipsoid(
        &mut self,
        center: [f64; 3],
        horizontal: f64,
        vertical: f64,
        skip: impl FnMut([f64; 3], i32) -> bool,
    ) -> Result<(), CarveError<O::Error>> {
        carve_ellipsoid_with_budget(
            self.chunk,
            center,
            horizontal,
            vertical,
            self.output,
            skip,
            &mut self.budget,
        )
    }
}

/// The chunks up to 8 from an origin that its carvers can carve: a row of Z
/// bits for each X. No other chunk gets a cell from them, so only these have to
/// walk the origin's paths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarverReach([u32; 17]);
impl CarverReach {
    const ALL: Self = Self([(1 << 17) - 1; 17]);
    pub fn is_empty(&self) -> bool {
        self.0 == [0; 17]
    }
    /// Whether `target` is one of the chunks around `origin`.
    pub fn contains(&self, origin: ChunkPos, target: ChunkPos) -> bool {
        let offset = |target: i32, origin: i32| target.wrapping_sub(origin).wrapping_add(8) as u32;
        let (x, z) = (offset(target.x, origin.x), offset(target.z, origin.z));
        z < 17
            && self
                .0
                .get(x as usize)
                .is_some_and(|row| (row >> z) & 1 != 0)
    }
    pub(super) fn around(&mut self, origin: ChunkPos) -> ReachedChunks<'_> {
        // Paths start from these blocks (`CaveCarver::walk`).
        let chunk = |origin: i32| origin.wrapping_shl(4) >> 4;
        ReachedChunks {
            origin: [chunk(origin.x), chunk(origin.z)],
            reach: self,
        }
    }
}
/// Marks each chunk an ellipsoid can carve, wherever the path goes.
pub(super) struct ReachedChunks<'a> {
    origin: [i32; 2],
    reach: &'a mut CarverReach,
}
impl PathTarget for ReachedChunks<'_> {
    type Error = Infallible;
    fn is_within(&self, _: WorldGenerationContext) -> bool {
        true
    }
    fn can_reach(&self, _: f64, _: f64, _: i32, _: i32, _: f32) -> bool {
        true
    }
    fn is_far(&self, _: f64, _: f64, _: f64) -> bool {
        false
    }
    fn ellipsoid(
        &mut self,
        [x, _, z]: [f64; 3],
        horizontal: f64,
        _: f64,
        _: impl FnMut([f64; 3], i32) -> bool,
    ) -> Result<(), CarveError<Infallible>> {
        // `carve_ellipsoid_with_budget` tests the columns from the one before
        // `center - horizontal` to `center + horizontal`.
        let radius = horizontal.abs();
        let chunks = |center: f64, origin: i32| {
            let low = floor_i32(center - radius).saturating_sub(1) >> 4;
            let high = floor_i32(center + radius) >> 4;
            ((low - origin).max(-8) + 8, (high - origin).min(8) + 8)
        };
        let (x_low, x_high) = chunks(x, self.origin[0]);
        let (z_low, z_high) = chunks(z, self.origin[1]);
        if z_low <= z_high {
            let row = (2 << z_high) - (1 << z_low);
            for x in x_low..=x_high {
                self.reach.0[x as usize] |= row;
            }
        }
        Ok(())
    }
}

/// The chunks `origin`'s carvers can carve, seeded by `seeded`'s chunk as in
/// [`super::generate_carving_mask_seeded`]. All of them where a path fails, so
/// that each chunk's own walk reports it.
pub fn carver_reach(
    world_seed: i64,
    context: WorldGenerationContext,
    origin: ChunkPos,
    seeded: ChunkPos,
    carvers: &[Arc<WorldCarver>],
) -> CarverReach {
    let mut reach = CarverReach::default();
    for (index, carver) in carvers.iter().enumerate() {
        let mut random = large_feature_random(world_seed.wrapping_add(index as i64), seeded);
        if carver.is_start_chunk(&mut random)
            && carver
                .reach(context, &mut random, origin, &mut reach)
                .is_err()
        {
            return CarverReach::ALL;
        }
    }
    reach
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::carver::{generate_carving_mask, generate_carving_mask_seeded};

    // The vanilla overworld's kinds, starting more often.
    const CAVE: &str = r#"{"type":"minecraft:cave","probability":0.3,
        "count":{"type":"minecraft:very_biased_to_bottom","min_inclusive":0,"max_inclusive":14},
        "y":{"type":"minecraft:uniform","min_inclusive":{"above_bottom":8},"max_inclusive":{"absolute":180}},
        "thickness":{"type":"minecraft:trapezoid","min":0.0,"max":3.0,"plateau":1.0},
        "weird_thickness_bias":true,
        "room_vertical_radius_multiplier":{"type":"minecraft:uniform","min_inclusive":0.1,"max_exclusive":0.9},
        "horizontal_radius_multiplier":{"type":"minecraft:uniform","min_inclusive":0.7,"max_exclusive":1.4},
        "vertical_radius_multiplier":{"type":"minecraft:uniform","min_inclusive":0.8,"max_exclusive":1.3},
        "floor_level":{"type":"minecraft:uniform","min_inclusive":-1.0,"max_exclusive":-0.4}}"#;
    const CANYON: &str = r#"{"type":"minecraft:canyon","probability":0.2,
        "y":{"type":"minecraft:uniform","min_inclusive":{"absolute":10},"max_inclusive":{"absolute":67}},
        "vertical_rotation":{"type":"minecraft:uniform","min_inclusive":-0.125,"max_exclusive":0.125},
        "shape":{"distance_factor":{"type":"minecraft:uniform","min_inclusive":0.75,"max_exclusive":1.0},
            "thickness":{"type":"minecraft:trapezoid","min":0.0,"max":6.0,"plateau":2.0},
            "width_smoothness":3,
            "horizontal_radius_factor":{"type":"minecraft:uniform","min_inclusive":0.75,"max_exclusive":1.0},
            "vertical_radius_default_factor":1.0,
            "vertical_radius_center_factor":0.0,
            "y_scale":3.0}}"#;
    const CONTEXT: WorldGenerationContext = WorldGenerationContext::new(-64, 384, 63);

    fn carvers() -> Vec<Arc<WorldCarver>> {
        [CAVE, CANYON]
            .map(|json| Arc::new(WorldCarver::from_json(json).unwrap()))
            .to_vec()
    }

    /// Each origin alone: the chunks it carves are in its reach, which leaves most others out.
    #[test]
    fn every_chunk_an_origin_carves_is_in_its_reach() {
        let carvers = carvers();
        let (mut carved, mut reached, mut chunks) = (0, 0, 0);
        for (seed, origin) in [
            (1337, ChunkPos::new(0, 0)),
            (1337, ChunkPos::new(-31, 12)),
            (-8_412_067_533, ChunkPos::new(5, -7)),
            (7, ChunkPos::new(1_874_990, -1_874_990)),
        ]
        .into_iter()
        .flat_map(|(seed, start)| {
            (0..6).map(move |i| (seed, ChunkPos::new(start.x + i, start.z - i)))
        }) {
            let reach = carver_reach(seed, CONTEXT, origin, origin, &carvers);
            for (dx, dz) in (-8..=8).flat_map(|dx| (-8..=8).map(move |dz| (dx, dz))) {
                let target = ChunkPos::new(origin.x + dx, origin.z + dz);
                let mask = generate_carving_mask(seed, target, CONTEXT, true, |chunk| {
                    Ok::<_, ()>(if chunk == origin { &carvers[..] } else { &[] })
                })
                .unwrap();
                let contains = reach.contains(origin, target);
                assert!(
                    contains || mask.is_empty(),
                    "seed {seed}: {origin:?} carves {target:?}"
                );
                carved += usize::from(!mask.is_empty());
                reached += usize::from(contains);
                chunks += 1;
            }
            assert!(!reach.contains(origin, ChunkPos::new(origin.x + 9, origin.z)));
            assert!(!reach.contains(origin, ChunkPos::new(origin.x, origin.z - 9)));
        }
        assert!(carved > 40, "{carved} chunks carved");
        assert!(reached < chunks / 4, "{reached} of {chunks} chunks reached");
    }

    /// A chunk's mask is the same when the origins that do not reach it are left out.
    #[test]
    fn a_mask_needs_only_the_origins_that_reach_the_chunk() {
        let carvers = carvers();
        let seeded = |origin: ChunkPos| ChunkPos::new(origin.x + 64, -origin.z);
        for (seed, target) in [
            (1337, ChunkPos::new(0, 0)),
            (-8_412_067_533, ChunkPos::new(-20, 33)),
            (42, ChunkPos::new(100, -100)),
        ] {
            let mut skipped = 0;
            let all = generate_carving_mask_seeded(
                seed,
                target,
                CONTEXT,
                false,
                |_| Ok::<_, ()>(&carvers[..]),
                &seeded,
            )
            .unwrap();
            let reaching = generate_carving_mask_seeded(
                seed,
                target,
                CONTEXT,
                false,
                |origin| {
                    let reach = carver_reach(seed, CONTEXT, origin, seeded(origin), &carvers);
                    if reach.contains(origin, target) {
                        return Ok::<_, ()>(&carvers[..]);
                    }
                    skipped += 1;
                    Ok(&[])
                },
                &seeded,
            )
            .unwrap();
            assert!(!all.is_empty());
            assert!(skipped > 200, "{skipped} origins skipped");
            assert!(all.columns().eq(reaching.columns()), "seed {seed}");
        }
    }

    #[test]
    fn a_carver_that_fails_reaches_every_chunk() {
        let long = CANYON
            .replace(r#""probability":0.2"#, r#""probability":1.0"#)
            .replace(
                r#""distance_factor":{"type":"minecraft:uniform","min_inclusive":0.75,"max_exclusive":1.0}"#,
                r#""distance_factor":100.0"#,
            );
        let carvers = [Arc::new(WorldCarver::from_json(&long).unwrap())];
        let origin = ChunkPos::new(3, 4);
        let reach = carver_reach(1, CONTEXT, origin, origin, &carvers);
        assert_eq!(reach, CarverReach::ALL);
        assert!(reach.contains(origin, ChunkPos::new(-5, 12)));
    }
}
