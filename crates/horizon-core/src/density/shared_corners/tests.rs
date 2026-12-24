use super::*;
use crate::{noise::PerlinNoise, random::LegacyRandom};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const FUNCTION: Function = (1, 2);

/// Counts the values it is sampled for.
#[derive(Debug)]
struct Counted {
    input: Arc<dyn DensitySampler>,
    samples: AtomicUsize,
}
impl DensitySampler for Counted {
    fn sample_value(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<f32, SampleError> {
        self.samples.fetch_add(1, Relaxed);
        self.input.sample_value(context, position)
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f32],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        self.samples.fetch_add(volume.size(), Relaxed);
        self.input.sample_volume(context, buffer, volume)
    }
}

fn noise() -> Arc<dyn DensitySampler> {
    Arc::new(NoiseSampler {
        noise: Arc::new(PerlinNoise::new(&mut LegacyRandom::new(5))),
        xz_scale: 0.07,
        y_scale: 0.11,
    })
}

fn lattice([x, z]: [i32; 2], levels: i32) -> DensityVolume {
    DensityVolume::new([5, levels, 5], [16 * x, -64, 16 * z], [4, 8, 4]).unwrap()
}

/// Samples `lattice` in `context` and checks every value. Returns how many were sampled.
fn sample(
    context: &mut SamplerContext,
    function: Option<Function>,
    lattice: DensityVolume,
) -> usize {
    let noise = noise();
    let mut expected = vec![0.0; lattice.size()];
    noise
        .sample_volume(&mut SamplerContext::default(), &mut expected, lattice)
        .unwrap();
    let input = Counted {
        input: noise,
        samples: AtomicUsize::new(0),
    };
    let mut corners = vec![f32::NAN; lattice.size()];
    context
        .sample_chunk_corners(function, &input, &mut corners, lattice)
        .unwrap();
    for (index, (corner, expected)) in corners.iter().zip(&expected).enumerate() {
        assert_eq!(corner.to_bits(), expected.to_bits(), "corner {index}");
    }
    input.samples.into_inner()
}

fn sharing(shared: &Arc<SharedCorners>) -> SamplerContext {
    let mut context = SamplerContext::default();
    context.share_corners(shared.clone());
    context
}

/// How many functions' samples the borders hold.
fn left(shared: &SharedCorners) -> usize {
    let samples = |slot: &Mutex<Border>| slot.lock().unwrap().samples.len();
    shared.slots.iter().map(samples).sum()
}

#[test]
fn a_chunk_samples_the_corners_its_neighbours_have_not() {
    let shared = Arc::default();
    let sampled = |chunk, levels| {
        let lattice = lattice(chunk, levels);
        sample(&mut sharing(&shared), Some(FUNCTION), lattice)
    };
    assert_eq!(sampled([0, 0], 20), 25 * 20);
    // The side in the west is known higher up than needed, and the one in the north lower down.
    assert_eq!(sampled([1, 0], 12), 20 * 12);
    assert_eq!(sampled([0, 1], 30), 20 * 20 + 25 * 10);
    assert_eq!(sampled([1, 1], 12), 16 * 12);
    // This side holds a column that the chunk in the east had from its own neighbour.
    assert_eq!(sampled([-1, 1], 30), 20 * 30);
    // Every side is known up to another level.
    for (chunk, levels) in [([8, -9], 10), ([10, -9], 20), ([9, -10], 30), ([9, -8], 40)] {
        assert_eq!(sampled(chunk, levels), 25 * levels as usize);
    }
    assert_eq!(sampled([9, -9], 40), 15 * 30 + 25 * 10);
    // All of the sides, and nothing but the middle of the chunk is left.
    for chunk in [[20, 1], [22, 1], [21, 0], [21, 2]] {
        sampled(chunk, 7);
    }
    assert_eq!(sampled([21, 1], 7), 9 * 7);
}

#[test]
fn a_border_is_kept_for_its_second_chunk_only() {
    let shared = Arc::default();
    let sampled = |x| sample(&mut sharing(&shared), Some(FUNCTION), lattice([x, 3], 4));
    sampled(0);
    assert_eq!(left(&shared), 4);
    sampled(1);
    assert_eq!(left(&shared), 6);
    shared.clear();
    assert_eq!(left(&shared), 0);

    let [side, ..] = Side::all(lattice([7, 3], 4));
    let values = || Box::from([1.0; 20]);
    // Both chunks sampled it at the same time.
    shared.leave(side, FUNCTION, values());
    shared.leave(side, FUNCTION, values());
    assert_eq!(left(&shared), 0);
    // Another function, another lowest level, and another border with the same slot.
    shared.leave(side, FUNCTION, values());
    assert_eq!(shared.take(side, (1, 3)), None);
    let moved = |axis: usize, by: i32| {
        let mut start = side.start;
        start[axis] += by;
        Side { start, ..side }
    };
    assert_eq!(shared.take(moved(1, 8), FUNCTION), None);
    shared.leave(side, FUNCTION, values());
    assert_eq!(shared.take(moved(0, 16 * SLOTS), FUNCTION), None);
    assert_eq!(shared.take(side, FUNCTION), None);
    shared.leave(side, FUNCTION, values());
    assert_eq!(shared.take(side, FUNCTION), Some(values()));
}

#[test]
fn a_strip_of_chunks_has_a_slot_for_each_border() {
    let shared = SharedCorners::default();
    for x in -40..216 {
        let [west, _, north, _] = Side::all(lattice([x, 5], 1));
        for side in [west, north] {
            shared.leave(side, FUNCTION, Box::from([x as f32; 5]));
        }
    }
    assert_eq!(left(&shared), 2 * 256);
}

#[test]
fn only_whole_chunks_without_old_terrain_share() {
    #[derive(Debug)]
    struct OldTerrain;
    impl DensityBlender for OldTerrain {
        fn is_empty(&self) -> bool {
            false
        }
        fn blend_density(&self, _: [i32; 3], input: f32) -> f32 {
            input
        }
    }
    let shared = Arc::default();
    let whole = lattice([2, 2], 6);
    let half = DensityVolume::new([3, 6, 5], [32, -64, 32], [4, 8, 4]).unwrap();
    let between = DensityVolume::new([5, 6, 5], [36, -64, 32], [4, 8, 4]).unwrap();
    for (function, lattice) in [
        (None, whole),
        (Some(FUNCTION), half),
        (Some(FUNCTION), between),
    ] {
        let sampled = sample(&mut sharing(&shared), function, lattice);
        assert_eq!((sampled, left(&shared)), (lattice.size(), 0));
    }
    let old = WorldFields::default().with_blender(Arc::new(OldTerrain));
    let mut blended = sharing(&shared).with_world_fields(old);
    assert_eq!(sample(&mut blended, Some(FUNCTION), whole), whole.size());
    assert_eq!(left(&shared), 0);
}

#[test]
fn a_part_is_copied_only_if_all_of_it_is_there() {
    let volume = lattice([1, -1], 6);
    let values: Vec<_> = (0..volume.size()).map(|index| index as f32).collect();
    let part = |sizes, [x, y, z]: [i32; 3], steps| {
        let minimum = [16 + x, -64 + y, -16 + z];
        DensityVolume::new(sizes, minimum, steps).unwrap()
    };
    let steps = [4, 8, 4];
    for part in [
        volume,
        part([4, 6, 5], [4, 0, 0], steps),
        part([3, 2, 3], [4, 16, 4], steps),
        part([1, 1, 1], [16, 40, 16], steps),
    ] {
        let mut buffer = vec![f32::NAN; part.size()];
        assert!(copy_part(&values, volume, &mut buffer, part));
        visit(part, |index, position| {
            let expected = volume.index_of_block(position).unwrap();
            assert_eq!(buffer[index], expected as f32);
            Ok(())
        })
        .unwrap();
    }
    for part in [
        part([4, 6, 5], [8, 0, 0], steps),
        part([4, 6, 5], [-4, 0, 0], steps),
        part([4, 7, 5], [0, 0, 0], steps),
        part([4, 4, 5], [0, 4, 0], steps),
        part([3, 6, 3], [0, 0, 0], [8, 8, 8]),
    ] {
        let mut buffer = vec![f32::NAN; part.size()];
        assert!(!copy_part(&values, volume, &mut buffer, part));
    }
}
