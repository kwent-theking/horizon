use super::*;
use crate::{noise::PerlinNoise, random::LegacyRandom};

const COLUMN: u64 = 49;
const WHOLE: u64 = 25 * COLUMN;

fn chunk_corners(x: i32, z: i32) -> DensityVolume {
    DensityVolume::new([5, 49, 5], [x * 16, -64, z * 16], [4, 8, 4]).unwrap()
}

fn compute(census: &mut Census, function: Function, x: i32, z: i32) {
    let patch = census.start(function, chunk_corners(x, z), false);
    census.finish(function, patch, Duration::ZERO);
    census.terrains += 1;
}

#[test]
fn a_finished_neighbour_shares_its_edge() {
    let mut census = Census::new(64);
    let function = (1, 2);
    compute(&mut census, function, 0, 0);
    assert_eq!(census.functions[&function].finished, 0);
    compute(&mut census, function, 1, 0);
    assert_eq!(census.functions[&function].finished, 5 * COLUMN);
    // One column of the chunk diagonal to the first.
    compute(&mut census, function, -1, -1);
    assert_eq!(census.functions[&function].finished, 6 * COLUMN);
    // The edge to the north; the chunk across its corner shares a column counted already.
    compute(&mut census, function, 1, 1);
    assert_eq!(census.functions[&function].finished, 11 * COLUMN);
    // The edges to the north and east, whose common column counts once.
    compute(&mut census, function, 0, 1);
    assert_eq!(census.functions[&function].finished, 20 * COLUMN);
    // Another function, or a chunk further off, shares nothing.
    compute(&mut census, (1, 3), 1, 0);
    compute(&mut census, function, 9, 9);
    assert_eq!(census.functions[&(1, 3)].finished, 0);
    assert_eq!(census.functions[&function].finished, 20 * COLUMN);
    assert_eq!(census.functions[&function].computed, 6 * WHOLE);
    assert_eq!(census.functions[&function].again, 0);
    assert_eq!(census.ages.iter().sum::<u64>(), 20 * COLUMN);
}

#[test]
fn a_neighbour_at_work_counts_apart() {
    let mut census = Census::new(64);
    let function = (1, 2);
    let first = census.start(function, chunk_corners(-1, 0), false);
    let second = census.start(function, chunk_corners(0, 0), false);
    let counts = census.functions[&function];
    assert_eq!((counts.finished, counts.running), (0, 5 * COLUMN));
    census.finish(function, first, Duration::ZERO);
    census.finish(function, second, Duration::ZERO);
    // The finished one is found where a running one shares the column too.
    census.start(function, chunk_corners(1, 1), false);
    census.start(function, chunk_corners(1, 0), false);
    let counts = census.functions[&function];
    assert_eq!(
        (counts.finished, counts.running),
        (6 * COLUMN, 9 * COLUMN),
        "the corner of (0, 0) and its edge; then the rest of the edge with (1, 1)"
    );
}

#[test]
fn only_so_many_chunks_are_remembered() {
    let mut census = Census::new(2);
    let function = (1, 2);
    for x in [0, 10, 20] {
        compute(&mut census, function, x, 0);
    }
    compute(&mut census, function, 1, 0);
    assert_eq!(census.functions[&function].finished, 0);
    assert_eq!((census.patches.len(), census.order.len()), (2, 2));
    assert_eq!(census.forgotten, 2);
    // The same chunk again is no new entry.
    compute(&mut census, function, 1, 0);
    assert_eq!((census.order.len(), census.forgotten), (2, 2));
    assert_eq!(census.functions[&function].again, WHOLE);
}

#[test]
fn a_blended_chunk_and_a_part_of_one_share_nothing() {
    let mut census = Census::new(64);
    let function = (1, 2);
    assert!(census.start(function, chunk_corners(0, 0), true).is_none());
    let part = DensityVolume::new([2, 49, 5], [16, -64, 0], [4, 8, 4]).unwrap();
    assert!(census.start(function, part, false).is_none());
    compute(&mut census, function, 1, 0);
    let counts = census.functions[&function];
    assert_eq!((counts.finished, counts.running), (0, 0));
    assert_eq!(counts.computed, 2 * WHOLE + 10 * COLUMN);
}

/// Two interpolations through the real sampler: the second only where `gate` lets it.
#[test]
fn sampled_terrain_is_counted_by_function() {
    const LEVEL: u64 = u64::MAX;
    let interpolated = |id: usize| -> Arc<dyn DensitySampler> {
        let noise = Arc::new(NoiseSampler {
            noise: Arc::new(PerlinNoise::new(&mut LegacyRandom::new(id as i64))),
            xz_scale: 0.07,
            y_scale: 0.11,
        });
        let sampler = InterpolatedSampler::new(noise, 4, 8).unwrap();
        Arc::new(sampler.with_identity(LEVEL, id))
    };
    let terrain = |gate: f32| BinarySampler {
        left: interpolated(1),
        right: Arc::new(RangeChoiceSampler {
            input: Arc::new(ConstantSampler(gate)),
            min_inclusive: 0.0,
            max_exclusive: 1.0,
            when_in_range: interpolated(2),
            when_out_of_range: Arc::new(ConstantSampler(0.25)),
        }),
        operation: BinaryOp::Add,
    };
    for (x, gate) in [(0, 0.5), (1, 0.5), (2, 2.0)] {
        let volume = DensityVolume::new([16, 384, 16], [x * 16, -64, 0], [1; 3]).unwrap();
        let mut output = vec![0.0; volume.size()];
        SamplerContext::cached()
            .sample_terrain(&terrain(gate), &mut output, volume, i32::MIN)
            .unwrap();
    }
    let report = report().unwrap();
    let function = |id: usize| {
        let name = format!("{LEVEL}:{id}");
        let rows = report["functions"].as_array().unwrap();
        let row = rows.iter().find(|row| row["function"] == name.as_str());
        let row = row.unwrap();
        [
            "computed",
            "neighbour_had_finished",
            "neighbour_was_running",
            "skipped",
        ]
        .map(|field| row[field].as_u64().unwrap())
    };
    assert_eq!(function(1), [3 * WHOLE, 10 * COLUMN, 0, 0]);
    assert_eq!(function(2), [2 * WHOLE, 5 * COLUMN, 0, WHOLE]);
}
