use super::*;
use crate::{noise::PerlinNoise, random::LegacyRandom};

const CHUNK: [i32; 3] = [16, 384, 16];
const SLAB: usize = 4 * 384 * 16;

fn noise(seed: i64) -> Arc<dyn DensitySampler> {
    Arc::new(NoiseSampler {
        noise: Arc::new(PerlinNoise::new(&mut LegacyRandom::new(seed))),
        xz_scale: 0.07,
        y_scale: 0.11,
    })
}

fn upscaled(seed: i64, cell: [i32; 3]) -> Arc<dyn DensitySampler> {
    let axes = cell.map(|cell_size| graph::UpscaleAxis {
        mode: graph::UpscaleMode::InterpolateLinear,
        cell_size,
    });
    let input = Arc::new(CachingDensitySampler::new(seed as usize, noise(seed)).unwrap());
    let sampler = UpscaleSampler::new(input, axes).unwrap();
    Arc::new(sampler.with_identity(1, seed as usize))
}

fn binary(
    left: Arc<dyn DensitySampler>,
    right: Arc<dyn DensitySampler>,
    operation: BinaryOp,
) -> Arc<dyn DensitySampler> {
    Arc::new(BinarySampler {
        left,
        right,
        operation,
    })
}

/// Shaped like the overworld's final density: a squeezed interpolation, the smaller of it and a
/// choice between a constant and three more interpolations, and the structures' beard.
fn terrain(cell: [i32; 3]) -> Arc<dyn DensitySampler> {
    let absolute = |seed| -> Arc<dyn DensitySampler> {
        Arc::new(UnarySampler {
            input: upscaled(seed, cell),
            operation: UnaryOp::Abs,
        })
    };
    let ridge = binary(
        absolute(3),
        absolute(4),
        BinaryOp::Maximum {
            right_max: f32::INFINITY,
        },
    );
    let choice = Arc::new(RangeChoiceSampler {
        input: upscaled(1, cell),
        min_inclusive: -1_000_000.0,
        max_exclusive: 0.0,
        when_in_range: Arc::new(ConstantSampler(64.0)),
        when_out_of_range: binary(upscaled(2, cell), ridge, BinaryOp::Add),
    });
    let squeezed = Arc::new(UnarySampler {
        input: upscaled(0, cell),
        operation: UnaryOp::Squeeze,
    });
    binary(
        binary(
            squeezed,
            choice,
            BinaryOp::Minimum {
                right_min: f32::NEG_INFINITY,
            },
        ),
        Arc::new(ContextBoundSampler::with_fallback(
            WorldField::Beardifier,
            Arc::new(ConstantSampler(0.0)),
        )),
        BinaryOp::Add,
    )
}

/// A house whose beard starts inside the chunk's second slab.
fn beard() -> WorldFields {
    let piece = RigidPiece {
        bounds: StructureBounds::new([-2, 62, 38], [6, 70, 45]).unwrap(),
        adjustment: TerrainAdjustment::BeardThin,
        ground_level_delta: 1,
    };
    let affected = StructureBounds::new([-10, 50, 30], [18, 82, 57]);
    WorldFields::default().with_field(
        WorldField::Beardifier,
        Arc::new(Beardifier::new(vec![piece], Vec::new(), affected)),
    )
}

fn assert_terrain_is_the_whole_volume(
    sampler: &dyn DensitySampler,
    fields: impl Fn() -> WorldFields,
    lattice: &[LatticeSamples],
    largest_buffer: usize,
) {
    let volume = DensityVolume::new(CHUNK, [-16, -64, 32], [1; 3]).unwrap();
    let context = || {
        let mut context = SamplerContext::cached().with_world_fields(fields());
        context.set_lattice(lattice.to_vec());
        context
    };
    let mut whole = context();
    let mut expected = vec![0.0; volume.size()];
    sampler
        .sample_volume(&mut whole, &mut expected, volume)
        .unwrap();
    assert!(expected.iter().any(|&value| value > 0.0));
    assert!(expected.iter().any(|&value| value < 0.0));

    let mut split = context();
    let mut actual = vec![f32::NAN; volume.size()];
    split
        .sample_terrain(sampler, &mut actual, volume, i32::MIN)
        .unwrap();
    assert!(split.tiles.is_none());
    for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(actual.to_bits(), expected.to_bits(), "value {index}");
    }
    // A cache keeps its last volume for later single reads: it must be the same one.
    for (split, whole) in (split.caches.iter().flatten()).zip(whole.caches.iter().flatten()) {
        assert_eq!(split.volume, whole.volume);
        let bits = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&split.buffer), bits(&whole.buffer));
    }
    let largest = split.scratch.iter().map(Vec::len).max().unwrap_or(0);
    assert_eq!(largest, largest_buffer);
}

#[test]
fn slabs_give_the_whole_volumes_bits_from_smaller_buffers() {
    let sampler = terrain([4, 8, 4]);
    assert_terrain_is_the_whole_volume(&*sampler, WorldFields::default, &[], SLAB);
    assert_terrain_is_the_whole_volume(&*sampler, beard, &[], SLAB);
    let wide = terrain([8, 4, 8]);
    assert_terrain_is_the_whole_volume(&*wide, beard, &[], 2 * SLAB);
}

#[test]
fn slabs_reuse_the_lattice_a_neighbour_captured() {
    // An interpolation reuses only a pointwise input's samples.
    let interpolation = InterpolatedSampler::new(noise(7), 4, 8)
        .unwrap()
        .with_identity(1, 7);
    // An upscale bounds no cell, so that the graph is not sampled for its signs only.
    let sum = binary(
        Arc::new(interpolation),
        upscaled(5, [4, 8, 4]),
        BinaryOp::Add,
    );
    let sampler = binary(sum, height_gradient(), BinaryOp::Add);
    let mut capture = SamplerContext::cached();
    capture.capture_lattice();
    let known = DensityVolume::new([4, 48, 4], [-16, -64, 32], [4, 8, 4]).unwrap();
    sampler
        .sample_volume(&mut capture, &mut vec![0.0; known.size()], known)
        .unwrap();
    let lattice = capture.take_lattice_capture();
    assert_eq!(lattice.len(), 1);
    let whole = |lattice: &[LatticeSamples]| {
        let volume = DensityVolume::new(CHUNK, [-16, -64, 32], [1; 3]).unwrap();
        let mut context = SamplerContext::cached();
        context.set_lattice(lattice.to_vec());
        let mut values = vec![0.0; volume.size()];
        sampler
            .sample_volume(&mut context, &mut values, volume)
            .unwrap();
        values.into_iter().map(f32::to_bits).collect::<Vec<_>>()
    };
    let sampled = whole(&[]);
    assert!(
        whole(&lattice) == sampled,
        "the lattice changed the terrain"
    );
    assert_terrain_is_the_whole_volume(&*sampler, WorldFields::default, &lattice, SLAB);

    // Wrong samples show in the result, whole or in slabs: the lattice is read, not sampled again.
    let negated = [LatticeSamples {
        values: lattice[0].values.iter().map(|value| -value).collect(),
        ..lattice[0].clone()
    }];
    assert!(whole(&negated) != sampled, "the lattice was not used");
    assert_terrain_is_the_whole_volume(&*sampler, WorldFields::default, &negated, SLAB);
}

/// A right operand that is not one value everywhere, so that it is sampled into a buffer.
fn height_gradient() -> Arc<dyn DensitySampler> {
    Arc::new(GradientSampler::new(
        Axis::Y,
        TilingMode::ClampToEdge,
        -64,
        320,
        0.5,
        -0.5,
    ))
}

#[test]
fn graphs_that_need_the_whole_chunk_keep_it() {
    let whole = 4 * SLAB;
    // A cache outside the interpolations keeps the volume it was asked for.
    let cached: Arc<dyn DensitySampler> =
        Arc::new(CachingDensitySampler::new(40, upscaled(5, [4, 8, 4])).unwrap());
    let sampler = binary(cached, terrain([4, 8, 4]), BinaryOp::Add);
    assert_terrain_is_the_whole_volume(&*sampler, WorldFields::default, &[], whole);
    // Interpolations of two cell sizes have no slab in common.
    let sampler = binary(terrain([4, 8, 4]), terrain([8, 4, 8]), BinaryOp::Add);
    assert_terrain_is_the_whole_volume(&*sampler, WorldFields::default, &[], whole);
}

fn unary(input: Arc<dyn DensitySampler>, operation: UnaryOp) -> Arc<dyn DensitySampler> {
    Arc::new(UnarySampler { input, operation })
}

fn slope([from, to]: [i32; 2], [low, high]: [f32; 2]) -> Arc<dyn DensitySampler> {
    let tiling = TilingMode::ClampToEdge;
    Arc::new(GradientSampler::new(Axis::Y, tiling, from, to, low, high))
}

fn between(
    alpha: Arc<dyn DensitySampler>,
    first: f32,
    second: Arc<dyn DensitySampler>,
) -> Arc<dyn DensitySampler> {
    Arc::new(LerpSampler {
        alpha,
        first: DensityValue::Constant(first),
        second: DensityValue::Sampler(second),
    })
}

const SLOPED: usize = 60;

/// The overworld's final density and its graph's parts: the depth below a rolling ground decides
/// the sign, but for the noise around it, and caves, slides, thin tunnels and beards follow.
fn overworld(seed: i64) -> (Arc<dyn DensitySampler>, Vec<Arc<dyn DensitySampler>>) {
    let flat = |id: usize, base: f32| -> Arc<dyn DensitySampler> {
        let noise = unary(noise(seed + id as i64), UnaryOp::Multiply(0.4));
        let input = unary(noise, UnaryOp::Add(base));
        Arc::new(SliceSampler {
            input: Arc::new(CachingDensitySampler::new(id, input).unwrap()),
            axes: SliceAxes::Y(0),
        })
    };
    let minimum = BinaryOp::Minimum {
        right_min: f32::NEG_INFINITY,
    };
    let depth = binary(
        slope([-64, 320], [1.5, -1.5]),
        flat(61, -0.5),
        BinaryOp::Add,
    );
    let steep = binary(depth.clone(), flat(62, 5.0), BinaryOp::Multiply);
    let steep = unary(
        unary(steep, UnaryOp::LeakyRelu(0.25)),
        UnaryOp::Multiply(4.0),
    );
    let rough = BlendedNoise {
        xz_scale: 0.25,
        y_scale: 0.125,
        xz_factor: 80.0,
        y_factor: 160.0,
        smear_scale_multiplier: 8.0,
    };
    let rough: Arc<dyn DensitySampler> =
        Arc::new(rough.compile(&mut LegacyRandom::new(seed)).unwrap());
    let sloped = binary(steep.clone(), rough.clone(), BinaryOp::Add);
    let sloped: Arc<dyn DensitySampler> =
        Arc::new(CachingDensitySampler::new(SLOPED, sloped).unwrap());
    let entrances = unary(noise(seed + 3), UnaryOp::Multiply(5.0));
    let ground: Arc<dyn DensitySampler> = Arc::new(RangeChoiceSampler {
        input: sloped.clone(),
        min_inclusive: -1_000_000.0,
        max_exclusive: 1.5625,
        when_in_range: binary(sloped.clone(), entrances, minimum),
        when_out_of_range: noise(seed + 4),
    });
    let top = between(slope([240, 256], [1.0, 0.0]), -0.078125, ground.clone());
    let slides = between(slope([-64, -40], [0.0, 1.0]), 0.1171875, top.clone());
    let blended = Arc::new(BlendDensitySampler {
        input: slides.clone(),
    });
    let axis = |cell_size| graph::UpscaleAxis {
        mode: graph::UpscaleMode::InterpolateLinear,
        cell_size,
    };
    let coarse = unary(blended, UnaryOp::Multiply(0.64));
    let upscaled = UpscaleSampler::new(coarse.clone(), [axis(4), axis(8), axis(4)]).unwrap();
    let density = binary(
        binary(
            unary(Arc::new(upscaled), UnaryOp::Squeeze),
            Arc::new(RangeChoiceSampler {
                input: self::upscaled(seed + 5, [4, 8, 4]),
                min_inclusive: -1_000_000.0,
                max_exclusive: 0.0,
                when_in_range: Arc::new(ConstantSampler(64.0)),
                when_out_of_range: self::upscaled(seed + 6, [4, 8, 4]),
            }),
            minimum,
        ),
        Arc::new(ContextBoundSampler::new(WorldField::Beardifier)),
        BinaryOp::Add,
    );
    let parts = vec![depth, steep, rough, sloped, ground, top, slides, coarse];
    (density, parts)
}

/// Samples `sampler` over a chunk as terrain, and checks it against the whole volume: the sign
/// where a value is negative above `limit`, every bit elsewhere. Returns the rows that are -1 in
/// every column, and the number of levels at which the noise was sampled.
fn assert_terrain_has_the_whole_volumes_signs(
    sampler: &dyn DensitySampler,
    fields: &WorldFields,
    limit: i32,
) -> (usize, usize) {
    let volume = DensityVolume::new(CHUNK, [-16, -64, 32], [1; 3]).unwrap();
    let mut expected = vec![0.0; volume.size()];
    sampler
        .sample_volume(
            &mut SamplerContext::cached().with_world_fields(fields.clone()),
            &mut expected,
            volume,
        )
        .unwrap();
    let mut context = SamplerContext::cached().with_world_fields(fields.clone());
    let mut actual = vec![f32::NAN; volume.size()];
    context
        .sample_terrain(sampler, &mut actual, volume, limit)
        .unwrap();
    let rows = CHUNK[1] as usize;
    let mut left_out = vec![true; rows];
    for (index, (&actual, &expected)) in actual.iter().zip(&expected).enumerate() {
        let row = index % rows;
        let y = row as i32 - 64;
        if actual.to_bits() != expected.to_bits() {
            assert!(
                y > limit && actual == -1.0 && expected < 0.0,
                "value {index}"
            );
        }
        left_out[row] &= actual == -1.0;
    }
    let noise = &context.caches.as_ref().unwrap()[SLOPED];
    (
        left_out.into_iter().filter(|&row| row).count(),
        noise.volume.unwrap().sizes()[1],
    )
}

#[test]
fn rows_of_certain_air_are_left_out() {
    let (sampler, _) = overworld(11);
    let open = WorldFields::default();
    let (rows, levels) = assert_terrain_has_the_whole_volumes_signs(&*sampler, &open, i32::MIN);
    // The ground ends near y 64 and the noise cannot lift it by more than about 60 blocks.
    assert!((160..280).contains(&rows), "{rows} rows");
    assert_eq!(levels, (384 - rows) / 8 + 1);
    // The aquifer reads exact values up to its limit, in whole cells.
    let water = |limit| assert_terrain_has_the_whole_volumes_signs(&*sampler, &open, limit);
    assert_eq!(water(199), (384 - 264, 34));
    assert_eq!(water(200), (384 - 272, 35));
    assert_eq!(water(318), (0, 49));
    assert_eq!(water(i32::MAX), (0, 49));
}

#[test]
fn beards_and_old_terrain_keep_the_rows_they_reach() {
    let (sampler, _) = overworld(12);
    let affected = StructureBounds::new([-10, 230, 30], [18, 259, 57]);
    let piece = RigidPiece {
        bounds: StructureBounds::new([-2, 242, 38], [6, 250, 45]).unwrap(),
        adjustment: TerrainAdjustment::BeardThin,
        ground_level_delta: 1,
    };
    let beard = Beardifier::new(vec![piece], Vec::new(), affected);
    let fields = WorldFields::default().with_field(WorldField::Beardifier, Arc::new(beard));
    // The rows up to y 259 fill cells up to y 263.
    assert_eq!(
        assert_terrain_has_the_whole_volumes_signs(&*sampler, &fields, i32::MIN),
        (384 - 328, 42)
    );

    #[derive(Debug)]
    struct OldTerrain;
    impl DensityBlender for OldTerrain {
        fn is_empty(&self) -> bool {
            false
        }
        fn blend_density(&self, position: [i32; 3], input: f32) -> f32 {
            input + if position[1] == 240 { 9.0 } else { 0.0 }
        }
    }
    let old = WorldFields::default().with_blender(Arc::new(OldTerrain));
    assert_eq!(
        assert_terrain_has_the_whole_volumes_signs(&*sampler, &old, i32::MIN),
        (0, 49)
    );
}

#[test]
fn limits_hold_for_every_sampled_value() {
    let volumes = [
        DensityVolume::new([5, 49, 5], [-16, -64, 32], [4, 8, 4]).unwrap(),
        DensityVolume::new([5, 20, 5], [160, 96, -400], [4, 8, 4]).unwrap(),
        DensityVolume::new([3, 48, 2], [7, 232, 9], [1; 3]).unwrap(),
    ];
    let mut known = 0;
    for seed in 0..24 {
        let (_, mut parts) = overworld(seed * 100);
        // An alpha that covers everything from 0 to 1, and a product of two noises.
        let alpha = unary(noise(seed), UnaryOp::Clamp { min: 0.0, max: 1.0 });
        parts.push(between(alpha, -3.0, noise(seed + 1)));
        parts.push(binary(noise(seed), noise(seed + 1), BinaryOp::Multiply));
        for (sampler, volume) in parts.iter().flat_map(|part| volumes.map(|v| (part, v))) {
            let mut context = SamplerContext::cached();
            let Some(limits) = sampler.limits(&mut context, volume).unwrap() else {
                continue;
            };
            let mut values = vec![0.0; volume.size()];
            sampler
                .sample_volume(&mut context, &mut values, volume)
                .unwrap();
            for (index, value) in values.iter().enumerate() {
                let (lower, upper) = (limits.lower[index], limits.upper[index]);
                assert!(
                    lower <= *value && *value <= upper,
                    "{value} is not from {lower} to {upper}: value {index} of {sampler:?}"
                );
                known += usize::from(upper.is_finite());
            }
        }
    }
    assert!(known > 100_000, "{known} known limits");
}
