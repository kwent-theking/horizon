use super::{
    tests::{STATES, registry, samplers},
    *,
};
use crate::worldgen::aquifer::GlobalFluidPicker;
use horizon_core::random::LegacyPositionalRandom;

#[test]
fn closest_tie_breaking_and_overflow_matches_vanilla_across_all_isas() {
    fn vanilla_closest(cells: &Cells, y: i32) -> ([i32; 4], [usize; 4]) {
        let mut distances = [i32::MAX; 4];
        let mut indices = [0usize; 4];
        for i in 0..12 {
            let ay = cells.y[i].wrapping_sub(y);
            let distance = cells.horizontal[i].wrapping_add(ay.wrapping_mul(ay));
            let index = cells.index[i] as usize;
            if distance <= distances[0] {
                distances = [distance, distances[0], distances[1], distances[2]];
                indices = [index, indices[0], indices[1], indices[2]];
            } else if distance <= distances[1] {
                distances[3] = distances[2];
                distances[2] = distances[1];
                distances[1] = distance;
                indices[3] = indices[2];
                indices[2] = indices[1];
                indices[1] = index;
            } else if distance <= distances[2] {
                distances[3] = distances[2];
                distances[2] = distance;
                indices[3] = indices[2];
                indices[2] = index;
            } else if distance <= distances[3] {
                distances[3] = distance;
                indices[3] = index;
            }
        }
        (distances, indices)
    }

    let registry = registry(&STATES);
    let air = registry.default_state("minecraft:air").unwrap();
    let water = registry.default_state("minecraft:water").unwrap();
    let lava = registry.default_state("minecraft:lava").unwrap();
    let mut context = SamplerContext::cached();
    let mut aquifer = NoiseBasedAquifer::new(
        samplers(),
        GlobalFluidPicker::new(63, water, lava, air),
        LegacyPositionalRandom::new(7),
        RegistryAquiferBlockStates::new(&registry).unwrap(),
        DensityVolume::new([16, 384, 16], [0, -64, 0], [1; 3]).unwrap(),
        &mut context,
    )
    .unwrap();

    // Assign 12 distinct non-monotonic grid indices so any tie-breaking order bug shows up.
    let mut index = [0u32; 16];
    for (i, id) in [42, 7, 99, 13, 5, 88, 21, 3, 77, 11, 64, 19]
        .into_iter()
        .enumerate()
    {
        index[i] = id;
    }
    let cases: [([i32; 12], [i32; 12], i32); 9] = [
        // All 12 cells equidistant: slots 11, 10, 9, 8 must win in that exact order.
        ([10; 12], [25; 12], 10),
        // All 12 cells at i32::MAX (must push out all 4 initial sentinels).
        ([0; 12], [i32::MAX; 12], 0),
        // All 12 cells at i32::MIN.
        ([0; 12], [i32::MIN; 12], 0),
        // Exact tie between slot 3 and slot 4 (4-lane boundary) and slot 7 and slot 8 (8-lane boundary).
        (
            [0; 12],
            [100, 100, 100, 16, 16, 100, 100, 16, 16, 100, 100, 100],
            0,
        ),
        // Tie at rank #1/#2/#3 while rank #0 is unique.
        ([0; 12], [50, 10, 50, 20, 20, 50, 20, 50, 20, 50, 20, 50], 0),
        // Vertical delta creates exact ties between distinct (y, horizontal) pairs.
        (
            [0, 3, 4, 5, 0, -3, -4, -5, 6, -6, 2, -2],
            [25, 16, 9, 0, 25, 16, 9, 0, 0, 0, 21, 21],
            0,
        ),
        // Exact fast-path max (0x07FF_FFFF) vs overflow threshold (0x0800_0000).
        (
            [0; 12],
            [
                0x07FF_FFFF,
                0x07FF_FFFE,
                0x07FF_FFFF,
                0x07FF_FFFD,
                0x07FF_FFFF,
                0x07FF_FFFE,
                0x07FF_FFFF,
                0x07FF_FFFD,
                0x07FF_FFFF,
                0x07FF_FFFE,
                0x07FF_FFFF,
                0x07FF_FFFD,
            ],
            0,
        ),
        (
            [0; 12],
            [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 0x0800_0000],
            0,
        ),
        // Wrapping negative distance from large ay^2 overflow.
        (
            [0, 50_000, -50_000, 1, 2, 3, 4, 5, 6, 7, 8, 9],
            [100; 12],
            0,
        ),
    ];

    for isa in horizon_simd::Isa::supported_list() {
        aquifer.dispatch = horizon_simd::closest::ClosestDispatch::for_isa(isa);
        for (case_idx, &(ys, horizontal, y)) in cases.iter().enumerate() {
            aquifer.cells = Cells {
                index,
                x: [0; 12],
                y: ys,
                z: [0; 12],
                horizontal,
            };
            let want = vanilla_closest(&aquifer.cells, y);
            let got = aquifer.closest(y);
            assert_eq!(
                got, want,
                "ISA {isa:?} mismatch on tie/overflow case {case_idx}"
            );
        }
    }
}

/// Neighbouring chunks that share their surface levels and fluid cells decide
/// every block as chunks that work them out alone.
#[test]
fn a_shared_aquifer_changes_no_block() {
    let registry = registry(&STATES);
    let [air, water, lava] = ["air", "water", "lava"].map(|name| {
        registry
            .default_state(&format!("minecraft:{name}"))
            .unwrap()
    });
    let all = Arc::new(SharedAquifer::default());
    let mut context = SamplerContext::cached();
    let mut columns = std::collections::HashSet::new();
    let mut cells = std::collections::HashSet::new();
    let (mut asked_columns, mut asked_cells) = (0, 0);
    for chunk in 0..16 {
        let (bx, bz) = ((chunk % 4 - 2) * 16, (chunk / 4 - 2) * 16);
        let volume = DensityVolume::new([16, 384, 16], [bx, -64, bz], [1; 3]).unwrap();
        let mut aquifer = |shared| {
            NoiseBasedAquifer::with_shared(
                samplers(),
                GlobalFluidPicker::new(63, water, lava, air),
                LegacyPositionalRandom::new(7),
                RegistryAquiferBlockStates::new(&registry).unwrap(),
                volume,
                &mut context,
                shared,
            )
            .unwrap()
        };
        let mut alone = aquifer(None);
        let mut shared = aquifer(Some(all.clone()));
        assert_eq!(shared.surfaces, alone.surfaces);
        assert_eq!(shared.air_above_y(), alone.air_above_y());
        for (key, level) in alone.cached_surfaces() {
            let at = ChunkPos::unpack(key);
            assert_eq!(all.levels.get([at.x >> 2, at.z >> 2]), Some(level));
        }
        for x in (0..16).step_by(3) {
            for z in (0..16).step_by(3) {
                for y in (-64..100).rev().step_by(2) {
                    let position = [bx + x, y, bz + z];
                    let density = f64::from(x * 7 + z * 3 + y).sin() * 0.2 - 0.15;
                    let mut decide = |aquifer: &mut NoiseBasedAquifer<_, _, _>| {
                        let state = aquifer.compute_substance(&mut context, position, density);
                        (state.unwrap(), aquifer.should_schedule_fluid_update())
                    };
                    assert_eq!(decide(&mut shared), decide(&mut alone), "{position:?}");
                }
            }
        }
        assert!(shared.cached_cells().eq(alone.cached_cells()));
        for (&key, &level) in &alone.surface_extra {
            let at = ChunkPos::unpack(key);
            let kept = all.levels.get([at.x >> 2, at.z >> 2]);
            assert_eq!(kept, Some(level));
            asked_columns += usize::from(!columns.insert(key));
        }
        for (index, (location, status)) in alone.cached_cells().enumerate() {
            let Some(FluidStatus { level, state }) = status else {
                continue;
            };
            let kept = all.cells.get(alone.cell(index));
            assert_eq!(kept, Some((level, state == lava)));
            asked_cells += usize::from(!cells.insert(location));
        }
    }
    // Later chunks did ask for columns and cells of earlier ones.
    assert!(asked_columns > 100, "{asked_columns}");
    assert!(asked_cells > 100, "{asked_cells}");
}
