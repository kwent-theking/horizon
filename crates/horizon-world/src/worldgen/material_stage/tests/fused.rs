//! `build_terrain_fused` against a plain walk that asks the whole rule at every
//! solid block, over the whole noise volume, and writes block by block.
use super::*;
use crate::worldgen::{
    anchor::VerticalAnchor, aquifer::AquiferError, material_condition::MaterialCondition,
};
use horizon_core::{
    density::{InterpolatedSampler, SampleError},
    random::LegacyRandom,
};
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicUsize, Ordering},
};

const AIR: BlockStateId = BlockStateId(0);
const WATER: BlockStateId = BlockStateId(3);
const DIRT: BlockStateId = BlockStateId(4);
const GRASS: BlockStateId = BlockStateId(5);
const MYCELIUM: BlockStateId = BlockStateId(6);
const ORE: BlockStateId = BlockStateId(7);

const MIN_Y: i32 = -64;
const HEIGHT: i32 = 128;
const AIR_ABOVE: i32 = 40;
const VEIN_Y: [i32; 2] = [-50, 3];

/// A value in -1..1 for each salt and position.
fn hash(salt: u32, [x, y, z]: [i32; 3]) -> f32 {
    let mut h = salt.wrapping_mul(0x27D4_EB2F)
        ^ (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ (z as u32).wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 16;
    (h >> 8) as f32 / (1 << 23) as f32 - 1.0
}

#[derive(Clone, Copy, Debug)]
struct Wave(u32);
impl DensitySampler for Wave {
    fn sample_value(&self, _: &mut SamplerContext, p: [i32; 3]) -> Result<f32, SampleError> {
        Ok(hash(self.0, p))
    }
}

/// Hills with caves in them; some open cells are NaN.
#[derive(Clone, Copy, Debug)]
struct Hills(u32);
impl Hills {
    fn at(self, [x, y, z]: [i32; 3]) -> f32 {
        let height = 10.0 + 14.0 * hash(self.0, [x >> 2, 0, z >> 2]);
        if y as f32 > height || hash(self.0 + 1, [x >> 2, y >> 2, z >> 2]) < -0.6 {
            if hash(self.0 + 2, [x, y, z]) < -0.8 {
                f32::NAN
            } else {
                -1.0
            }
        } else {
            1.0
        }
    }
}
impl DensitySampler for Hills {
    fn sample_value(&self, _: &mut SamplerContext, p: [i32; 3]) -> Result<f32, SampleError> {
        Ok(self.at(p))
    }
}

/// The preliminary surface: above, at and below the hills.
#[derive(Debug)]
struct Preliminary(u32);
impl DensitySampler for Preliminary {
    fn sample_value(&self, _: &mut SamplerContext, p: [i32; 3]) -> Result<f32, SampleError> {
        Ok(20.0 * hash(self.0, [p[0], 0, p[2]]))
    }
}

/// A vein density that is positive only within `VEIN_Y`. `cut` refuses a volume
/// that reaches above it.
#[derive(Debug)]
struct Vein {
    inner: InterpolatedSampler,
    cut: bool,
}
impl DensitySampler for Vein {
    fn sample_value(&self, context: &mut SamplerContext, p: [i32; 3]) -> Result<f32, SampleError> {
        if (VEIN_Y[0]..=VEIN_Y[1]).contains(&p[1]) {
            self.inner.sample_value(context, p)
        } else {
            Ok(-1.0)
        }
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f32],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        assert!(!self.cut || volume.maximum()[1] <= VEIN_Y[1], "{volume:?}");
        self.inner.sample_volume(context, buffer, volume)?;
        let [sx, sy, sz] = volume.sizes();
        for x in 0..sx {
            for z in 0..sz {
                for y in 0..sy {
                    if !(VEIN_Y[0]..=VEIN_Y[1]).contains(&(volume.minimum()[1] + y as i32)) {
                        buffer[volume.index([x, y, z]).unwrap()] = -1.0;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Pools, dry caves and barriers, each a few blocks wide.
struct Pools {
    salt: u32,
    schedule: bool,
}
impl TerrainAquifer for Pools {
    fn air_above_y(&self) -> Option<i32> {
        Some(AIR_ABOVE)
    }
    fn compute_substance(
        &mut self,
        _: &mut SamplerContext,
        p: [i32; 3],
        _: f64,
    ) -> Result<Option<BlockStateId>, AquiferError> {
        let pool = hash(self.salt, [p[0] >> 3, p[1] >> 4, p[2] >> 3]);
        self.schedule = false;
        Ok(if p[1] > AIR_ABOVE - 20 || pool < -0.4 {
            Some(AIR)
        } else if pool < 0.7 {
            self.schedule = hash(self.salt + 1, p) > 0.4;
            Some(WATER)
        } else {
            None
        })
    }
    fn should_schedule_fluid_update(&self) -> bool {
        self.schedule
    }
    fn note_skipped(&mut self) {
        self.schedule = false;
    }
}

struct Columns {
    salt: u32,
    biome: &'static str,
    possible: [u64; 1],
    /// With cave biomes, counts the spans said to hold none.
    caves: Option<Arc<AtomicUsize>>,
}
impl Columns {
    fn new(salt: u32, biome: &'static str, caves: Option<Arc<AtomicUsize>>) -> Self {
        let id = u32::from(biome == "minecraft:eroded_badlands");
        Self {
            salt,
            biome,
            possible: [(1 << id) | (u64::from(caves.is_some()) << 2)],
            caves,
        }
    }
    fn in_cave(&self, p: BlockPos) -> bool {
        self.caves.is_some() && hash(self.salt + 2, [p.x >> 2, p.y.div_euclid(7), p.z >> 1]) > 0.4
    }
}
impl MaterialSurfaceQueries for Columns {
    fn possible_biome_ids(&self) -> Option<&[u64]> {
        Some(&self.possible)
    }
    fn biome_index(&self, name: &str) -> Option<Option<u32>> {
        Some(match name {
            "minecraft:plains" => Some(0),
            "minecraft:eroded_badlands" => Some(1),
            "minecraft:cave" => Some(2),
            _ => None,
        })
    }
    fn biome(&mut self, p: BlockPos) -> Result<Option<Arc<str>>, MaterialRuleError> {
        Ok(Some(Arc::from(if self.in_cave(p) {
            "minecraft:cave"
        } else {
            self.biome
        })))
    }
    fn biome_id(&mut self, p: BlockPos) -> Result<Option<u32>, MaterialRuleError> {
        let name = self.biome(p)?;
        Ok(name.and_then(|name| self.biome_index(&name).flatten()))
    }
    fn biomes_absent(&mut self, p: BlockPos, low: i32, ids: &[u64]) -> (bool, i32) {
        let absent = |y: &i32| {
            let id = self.biome_id(BlockPos::new(p.x, *y, p.z)).unwrap().unwrap();
            ids[0] >> id & 1 == 0
        };
        let spanned = (low.max(MIN_Y)..=p.y).rev().take_while(absent).count() as i32;
        if spanned == 0 {
            return (false, p.y);
        }
        if let Some(spans) = &self.caves {
            spans.fetch_add(1, Ordering::Relaxed);
        }
        (true, p.y - spanned + 1)
    }
    fn surface_depth(&mut self, x: i32, z: i32) -> i32 {
        (6.0 * hash(self.salt, [x, 0, z])) as i32
    }
    fn surface_secondary(&mut self, x: i32, z: i32) -> f64 {
        f64::from(hash(self.salt + 1, [x, 0, z]))
    }
}

fn condition(if_true: MaterialCondition, then_run: MaterialRule) -> MaterialRule {
    MaterialRule::Condition {
        if_true,
        then_run: Box::new(then_run),
    }
}
fn stone_depth(offset: i32, add_surface_depth: bool, secondary: i32) -> MaterialCondition {
    MaterialCondition::StoneDepth {
        offset,
        add_surface_depth,
        secondary_depth_range: secondary,
        ceiling: false,
    }
}
fn gradient(name: &str, low: i32, high: i32) -> MaterialCondition {
    MaterialCondition::VerticalGradient {
        random_name: name.into(),
        true_at_and_below: VerticalAnchor::Absolute(low),
        false_at_and_above: VerticalAnchor::Absolute(high),
    }
}
/// Shaped as the overworld's rule: a floor, a vein, the surface, then stone.
fn overworld_like(salt: u32, cut: bool) -> MaterialRule {
    let vein = |salt| -> Arc<dyn DensitySampler> {
        Arc::new(Vein {
            inner: InterpolatedSampler::new(Arc::new(Wave(salt)), 4, 8).unwrap(),
            cut,
        })
    };
    MaterialRule::Sequence(vec![
        condition(
            gradient("minecraft:floor", -64, -59),
            MaterialRule::Block(MYCELIUM),
        ),
        MaterialRule::OreVein {
            ore: ORE,
            raw_ore: MYCELIUM,
            filler: GRASS,
            raw_ore_chance: 0.3,
            density: vein(salt),
            richness: vein(salt + 1),
            filler_gap: Arc::new(Wave(salt + 2)),
            // The reference reads the density at every y.
            positive_y: if cut { VEIN_Y } else { [i32::MIN, i32::MAX] },
            two_d: [false; 3],
        },
        condition(
            MaterialCondition::AbovePreliminarySurface,
            MaterialRule::Sequence(vec![
                condition(stone_depth(0, false, 0), MaterialRule::Block(GRASS)),
                condition(stone_depth(0, true, 0), MaterialRule::Block(DIRT)),
            ]),
        ),
        MaterialRule::Block(STONE),
    ])
}

struct Case<'a> {
    salt: u32,
    biome: &'static str,
    carved: BTreeSet<[i32; 3]>,
    registry: &'a BlockRegistry,
    blocks: CarvingBlocks,
    caves: Option<Arc<AtomicUsize>>,
}
impl<'a> Case<'a> {
    fn new(salt: u32, biome: &'static str, registry: &'a BlockRegistry) -> Self {
        let mut carved = BTreeSet::new();
        for x in 0..16 {
            for z in 0..16 {
                // About half the columns are not carved at all.
                if hash(salt + 13, [x >> 2, 0, z >> 2]) < 0.0 {
                    continue;
                }
                for y in MIN_Y + 1..MIN_Y + HEIGHT {
                    if hash(salt + 3, [x >> 1, y >> 2, z >> 1]) > 0.8 {
                        carved.insert([x, y, z]);
                    }
                }
            }
        }
        let uncarvable = BTreeSet::from(["minecraft:iron_ore".to_owned()]);
        Self {
            salt,
            biome,
            carved,
            registry,
            blocks: CarvingBlocks::from_registry(registry, &uncarvable).unwrap(),
            caves: None,
        }
    }
    fn filter(&self, p: [i32; 3]) -> bool {
        hash(self.salt + 4, p) > -0.7
    }
    fn root(&self) -> <LegacyRandom as RandomSource>::Positional {
        // One world: the shared rule keeps the root it was compiled with.
        LegacyRandom::new(7).fork_positional()
    }
    fn hills(&self) -> Hills {
        Hills(self.salt + 5)
    }
    fn pools(&self) -> Pools {
        Pools {
            salt: self.salt + 8,
            schedule: false,
        }
    }
    fn columns(&self) -> Columns {
        Columns::new(self.salt + 10, self.biome, self.caves.clone())
    }
    fn preliminary(&self) -> Arc<dyn DensitySampler> {
        Arc::new(Preliminary(self.salt + 12))
    }
    fn generation() -> WorldGenerationContext {
        WorldGenerationContext::new(MIN_Y, HEIGHT, 0)
    }
    fn volume() -> DensityVolume {
        DensityVolume::new([16, HEIGHT, 16], [0, MIN_Y, 0], [1; 3]).unwrap()
    }

    fn fused(
        &self,
        rule: &MaterialRule,
        shared: &mut Option<CompiledSurfaceRule<LegacyRandom>>,
    ) -> TerrainChunk<'a, Properties> {
        let mut chunk = chunk(self.registry, MIN_Y - 1);
        let mut mask = CarvingMask::new(MIN_Y, MIN_Y + HEIGHT - 1).unwrap();
        for &[x, y, z] in &self.carved {
            mask.carve(x, y, z).unwrap();
        }
        build_terrain_fused::<LegacyRandom, _, _>(
            &mut chunk,
            rule,
            shared,
            FusedTerrainInputs {
                generation: Self::generation(),
                noise_volume: Self::volume(),
                root: self.root(),
                surface: self.columns(),
                preliminary_surface: self.preliminary(),
                density_context: &mut SamplerContext::default(),
            },
            &test_extensions(self.root()),
            WATER,
            &self.hills(),
            &mut self.pools(),
            &mask,
            &self.blocks,
            |p| self.filter(p),
        )
        .unwrap();
        chunk
    }

    /// One column's cells, their pending updates and its top index.
    fn cells(&self, x: i32, z: i32) -> (Vec<NoiseCellView>, Vec<bool>, i32) {
        let mut pools = self.pools();
        let mut context = SamplerContext::default();
        let (mut cells, mut updates) = (Vec::new(), Vec::new());
        for y in MIN_Y..MIN_Y + HEIGHT {
            let p = [x, y, z];
            let substance = if self.hills().at(p) > 0.0 {
                None
            } else if y > AIR_ABOVE {
                Some(AIR)
            } else {
                pools.compute_substance(&mut context, p, 0.0).unwrap()
            };
            cells.push(match substance {
                None => NoiseCellView::Solid,
                Some(AIR) => NoiseCellView::Air,
                Some(state) => NoiseCellView::Fluid(state),
            });
            updates.push(substance == Some(WATER) && pools.schedule);
        }
        let top = cells
            .iter()
            .rposition(|cell| *cell != NoiseCellView::Air)
            .map_or(-1, |i| i as i32);
        (cells, updates, top)
    }

    fn per_block(&self, rule: MaterialRule) -> TerrainChunk<'a, Properties> {
        let mut chunk = chunk(self.registry, MIN_Y - 1);
        let sources = MaterialDensitySources::new(
            self.columns(),
            Self::volume(),
            self.preliminary(),
            SamplerContext::default(),
        )
        .unwrap();
        let mut worker =
            MaterialConditions::<LegacyRandom, _>::new(Self::generation(), self.root(), sources);
        let rule = worker.add_rule(rule).unwrap();
        for x in 0..16 {
            for z in 0..16 {
                self.walk_column(&mut chunk, &mut worker, rule, x, z);
            }
        }
        chunk
    }
    fn walk_column(
        &self,
        chunk: &mut TerrainChunk<'_, Properties>,
        worker: &mut MaterialConditions<LegacyRandom, MaterialDensitySources<Columns>>,
        rule: usize,
        x: i32,
        z: i32,
    ) {
        let (mut cells, updates, mut top) = self.cells(x, z);
        let top_at = |x: i32, z: i32| self.cells(x.clamp(0, 15), z.clamp(0, 15)).2;
        let gradient = [
            top_at(x + 1, z) - top_at(x - 1, z),
            top_at(x, z + 1) - top_at(x, z - 1),
        ];
        if self.biome == "minecraft:eroded_badlands" {
            top = test_extensions(self.root()).eroded_badlands_column(
                &mut cells,
                MIN_Y,
                top,
                x,
                z,
                &|state| state == WATER,
            );
        }
        let carved = |y: i32| self.carved.contains(&[x, y, z]) && self.filter([x, y, z]);
        let mut pools = self.pools();
        worker.update_xz(x, z, gradient[0], gradient[1]);
        let (mut above, mut water, mut found_surface) = (0, i32::MIN, false);
        for i in (0..=top).rev() {
            let y = MIN_Y + i;
            match cells[i as usize] {
                NoiseCellView::Air => {
                    above = 0;
                    water = i32::MIN;
                    found_surface &= carved(y);
                }
                NoiseCellView::Fluid(state) => {
                    if water == i32::MIN {
                        water = y + 1;
                    }
                    chunk.set_block_raw(x, y, z, state).unwrap();
                    if updates[i as usize] {
                        chunk.mark_postprocessing(x, y, z);
                    }
                    found_surface &= carved(y);
                }
                NoiseCellView::Solid => {
                    above += 1;
                    let floor = cells[..i as usize]
                        .iter()
                        .rposition(|cell| *cell != NoiseCellView::Solid)
                        .map_or(WAY_BELOW_MIN_Y, |below| below as i32 + 1);
                    let depth = i - floor + 1;
                    let position = BlockPos::new(x, y, z);
                    worker.update_y(above, depth, water, y);
                    let mut block = worker.try_apply(rule, position).unwrap();
                    if carved(y) && block != Some(ORE) {
                        let substance = pools
                            .compute_substance(&mut SamplerContext::default(), [x, y, z], 0.0)
                            .unwrap();
                        if let Some(state) = substance {
                            found_surface |= above == 1;
                            if state != AIR {
                                chunk.set_block_raw(x, y, z, state).unwrap();
                                if pools.schedule {
                                    chunk.mark_postprocessing(x, y, z);
                                }
                            }
                            continue;
                        }
                    }
                    if found_surface && block == Some(DIRT) {
                        worker.update_y(1, depth, water, y);
                        block = worker.try_apply(rule, position).unwrap();
                    }
                    found_surface = false;
                    if let Some(state) = block {
                        chunk.set_block_raw(x, y, z, state).unwrap();
                    }
                }
            }
        }
    }
}

fn count(chunk: &TerrainChunk<'_, Properties>, state: BlockStateId) -> usize {
    (0..16 * 16 * HEIGHT)
        .filter(|i| chunk.block(i & 15, MIN_Y + (i >> 8), (i >> 4) & 15) == state)
        .count()
}

/// The veins' densities are sampled only up to the highest y one can place a
/// block at, and the chunk is the one the whole volume gives, with hills above
/// that y, carved surfaces, pools and columns the badlands hook raises.
#[test]
fn fused_terrain_matches_a_per_block_walk_over_the_whole_volume() {
    let registry = registry();
    for biome in ["minecraft:plains", "minecraft:eroded_badlands"] {
        let mut shared = None;
        for seed in 0..4 {
            let case = Case::new(seed * 64, biome, &registry);
            let fused = case.fused(&overworld_like(32, true), &mut shared);
            let expected = case.per_block(overworld_like(32, false));
            for state in [STONE, WATER, DIRT, GRASS, MYCELIUM, ORE] {
                assert_ne!(count(&expected, state), 0, "{biome} {seed} {state:?}");
            }
            assert_same(&fused, &expected);
        }
    }
}

/// A cave biome near the chunk, whose rule gives a block only at some
/// positions: columns are filled in runs wherever it is absent, above, within
/// and below the vein, and the rule is still asked wherever it is present.
#[test]
fn fused_terrain_matches_a_per_block_walk_around_cave_biomes() {
    let rule = |cut| {
        let MaterialRule::Sequence(mut children) = overworld_like(32, cut) else {
            unreachable!("overworld_like is a sequence");
        };
        let underground = MaterialRule::Sequence(vec![
            condition(
                MaterialCondition::Biome(vec!["minecraft:cave".into()]),
                condition(
                    gradient("minecraft:cave_band", -200, 200),
                    MaterialRule::Block(MYCELIUM),
                ),
            ),
            condition(
                gradient("minecraft:deep", -24, -16),
                MaterialRule::Block(DIRT),
            ),
        ]);
        children.insert(children.len() - 1, underground);
        MaterialRule::Sequence(children)
    };
    let registry = registry();
    let mut shared = None;
    for seed in 0..4 {
        let spans = Arc::new(AtomicUsize::new(0));
        let mut case = Case::new(seed * 64, "minecraft:plains", &registry);
        case.caves = Some(Arc::clone(&spans));
        let fused = case.fused(&rule(true), &mut shared);
        assert_ne!(spans.load(Ordering::Relaxed), 0, "{seed}");
        let expected = case.per_block(rule(false));
        for state in [STONE, DIRT, MYCELIUM, ORE] {
            assert_ne!(count(&expected, state), 0, "{seed} {state:?}");
        }
        assert_same(&fused, &expected);
    }
}

/// Floor, ceiling and water conditions right below a run filled without them,
/// in a cave biome the rule names only under a `Not`; every other chunk has no
/// such biome near and must not share its rule with those that do.
#[test]
fn fused_terrain_carries_the_run_into_cave_biomes() {
    let not = |inner| MaterialCondition::Not(Box::new(inner));
    let cave = MaterialCondition::Biome(vec!["minecraft:cave".into()]);
    let ceiling = MaterialCondition::StoneDepth {
        offset: 1,
        add_surface_depth: false,
        secondary_depth_range: 0,
        ceiling: true,
    };
    let shallow = MaterialCondition::Water {
        offset: -6,
        surface_depth_multiplier: 0,
        add_stone_depth: false,
    };
    let outside = MaterialRule::Sequence(vec![
        condition(
            gradient("minecraft:deep", -24, -16),
            MaterialRule::Block(DIRT),
        ),
        MaterialRule::Block(STONE),
    ]);
    // Only a cave biome gets past the second child.
    let rule = MaterialRule::Sequence(vec![
        condition(
            MaterialCondition::AbovePreliminarySurface,
            condition(stone_depth(0, true, 0), MaterialRule::Block(DIRT)),
        ),
        condition(not(cave), outside),
        condition(stone_depth(3, false, 0), MaterialRule::Block(GRASS)),
        condition(ceiling, MaterialRule::Block(MYCELIUM)),
        condition(not(shallow), MaterialRule::Block(ORE)),
        MaterialRule::Block(STONE),
    ]);
    let registry = registry();
    let mut shared = None;
    for seed in 0..6 {
        let spans = Arc::new(AtomicUsize::new(0));
        let mut case = Case::new(seed * 64, "minecraft:plains", &registry);
        let has_caves = seed % 2 == 1;
        case.caves = has_caves.then(|| Arc::clone(&spans));
        let fused = case.fused(&rule, &mut shared);
        assert_eq!(spans.load(Ordering::Relaxed) > 0, has_caves, "{seed}");
        let expected = case.per_block(rule.clone());
        for state in [GRASS, MYCELIUM, ORE] {
            assert_eq!(count(&expected, state) > 0, has_caves, "{seed} {state:?}");
        }
        assert_same(&fused, &expected);
    }
}

/// Rules whose floor depths read the surface depth and the secondary noise,
/// start above the run or lie outside the surface condition, mixed with
/// ceilings and steep columns; and one whose last block is dirt, which is asked
/// again as the first of its run under a carved surface.
#[test]
fn fused_terrain_matches_a_per_block_walk_around_the_end_of_floor_depths() {
    let ceiling = MaterialCondition::StoneDepth {
        offset: 1,
        add_surface_depth: false,
        secondary_depth_range: 0,
        ceiling: true,
    };
    let surface = MaterialRule::Sequence(vec![
        condition(stone_depth(0, false, 0), MaterialRule::Block(GRASS)),
        condition(stone_depth(0, true, 0), MaterialRule::Block(DIRT)),
        condition(stone_depth(-2, true, 6), MaterialRule::Block(MYCELIUM)),
        condition(
            MaterialCondition::Not(Box::new(stone_depth(3, false, 30))),
            condition(MaterialCondition::Steep, MaterialRule::Block(ORE)),
        ),
    ]);
    let with_surface = MaterialRule::Sequence(vec![
        condition(MaterialCondition::AbovePreliminarySurface, surface),
        condition(stone_depth(-1, true, 0), MaterialRule::Block(DIRT)),
        condition(ceiling.clone(), MaterialRule::Block(MYCELIUM)),
        MaterialRule::Block(STONE),
    ]);
    let without_surface = MaterialRule::Sequence(vec![
        condition(stone_depth(0, false, 0), MaterialRule::Block(GRASS)),
        condition(ceiling, MaterialRule::Block(MYCELIUM)),
        MaterialRule::Block(DIRT),
    ]);
    let registry = registry();
    for rule in [with_surface, without_surface] {
        let mut shared = None;
        for seed in 0..4 {
            let case = Case::new(seed * 64, "minecraft:plains", &registry);
            let expected = case.per_block(rule.clone());
            for state in [GRASS, DIRT, MYCELIUM] {
                assert_ne!(count(&expected, state), 0, "{seed} {state:?}");
            }
            assert_same(&case.fused(&rule, &mut shared), &expected);
        }
    }
}
