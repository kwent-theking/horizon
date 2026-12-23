//! What an aquifer's surface levels cost: aquifer_setup_bench RESOURCES [--seed S] [--size N] [--repeats R]
use horizon_core::{
    density::{DensitySampler, SamplerContext},
    noise::DensityVolume,
    position::{BlockPos, ChunkPos},
    random::{PositionalRandom, RandomSource, XoroshiroRandom},
};
use horizon_world::{
    registry::BlockStateId,
    worldgen::{
        aquifer::{
            AquiferBlockStates, AquiferConfig, AquiferField, AquiferSamplers, GlobalFluidPicker,
            NoiseBasedAquifer,
        },
        density::DensityRegistry,
        router::{NoiseRouter, RouterField},
    },
};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc, time::Instant};
type Error = Box<dyn std::error::Error + Send + Sync>;
struct Blocks;
impl AquiferBlockStates for Blocks {
    fn air(&self) -> BlockStateId { BlockStateId(2) }
    fn lava(&self) -> BlockStateId { BlockStateId(1) }
    fn is_air(&self, s: BlockStateId) -> bool { s.0 == 2 }
    fn is_lava(&self, s: BlockStateId) -> bool { s.0 == 1 }
    fn is_water(&self, s: BlockStateId) -> bool { s.0 == 0 }
}
fn median(v: &mut [f64]) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }
fn main() -> Result<(), Error> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("resources")).join("worldgen");
    let (mut seed, mut size, mut repeats) = (1337i64, 16i32, 5usize);
    while let Some(arg) = args.next() {
        let value = args.next().expect("value");
        match arg.as_str() {
            "--seed" => seed = value.parse()?,
            "--size" => size = value.parse()?,
            "--repeats" => repeats = value.parse()?,
            _ => return Err(arg.into()),
        }
    }
    let read = |name: &str| -> Result<BTreeMap<String, String>, Error> {
        Ok(serde_json::from_str(&fs::read_to_string(dir.join(name))?)?)
    };
    let setting: serde_json::Value = serde_json::from_str(&read("settings.json")?["minecraft:overworld"])?;
    let mut definitions = DensityRegistry::from_json(&read("noises.json")?, &read("densities.json")?)?;
    let router = NoiseRouter::from_json(&setting["noise_router"].to_string(), &mut definitions)?;
    let config = AquiferConfig::from_json(&setting["aquifers"].to_string(), &mut definitions)?;
    let mut compiler = horizon_core::density::graph::DensityCompiler::new_seeded(definitions.into_graph(), seed, false);
    let router = router.compile(&mut compiler)?;
    let compiled = config.compile(&mut compiler)?;
    let samplers: [Arc<dyn DensitySampler>; 6] = AquiferField::ALL.map(|f| compiled.get(f).clone());
    let surface = samplers[AquiferField::SurfaceLevel as usize].clone();
    let picker = GlobalFluidPicker::new(63, BlockStateId(0), BlockStateId(1), BlockStateId(2));
    let random = XoroshiroRandom::new(seed).fork_positional().from_hash_of("minecraft:aquifer").fork_positional();
    let mut context = SamplerContext::cached();
    let chunks = f64::from(size * size.min(24)) * 1e3;
    let (mut setup, mut query, mut extra, mut tile, mut density) = (vec![], vec![], vec![], vec![], vec![]);
    let (mut extras, mut cells, mut on_lattice, mut differ, mut scalar_differ, mut asked) = (0usize, 0, 0, 0, 0, 0usize);
    let mut hash = 0u64;
    let mut shared = std::collections::HashMap::new();
    let (mut repeated, mut scalar_unstable, mut bits_checked, mut bits_differ, mut scalar_bits_differ) = (0usize, 0usize, 0usize, 0usize, 0usize);
    for round in 0..=repeats {
        let mut t = [0f64; 5];
//NEW         let levels = Arc::new(horizon_world::worldgen::aquifer::SurfaceLevels::default());
        for cz in 0..size.min(24) {
            for cx in 0..size {
                let (bx, bz) = (cx * 16 - 100, cz * 16 + 2000);
                let (bx, bz) = (bx & !15, bz & !15);
                let volume = DensityVolume::new([16, 384, 16], [bx, -64, bz], [1; 3])?;
                context.reset();
                let clock = Instant::now();
                let mut aquifer = NoiseBasedAquifer::new(AquiferSamplers::new(samplers.clone()), picker, random.clone(), Blocks, volume, &mut context)?;
                t[0] += clock.elapsed().as_secs_f64();
//NEW                 if std::env::var_os("ALONE").is_none() { aquifer = aquifer.with_shared_levels(levels.clone()); }
                let clock = Instant::now();
                let mut buffer = vec![0f32; volume.size()];
                let limit = aquifer.air_above_y().unwrap_or(i32::MAX);
                context.sample_terrain(&**router.get(RouterField::FinalDensity), &mut buffer, volume, limit)?;
                t[4] += clock.elapsed().as_secs_f64();
                let clock = Instant::now();
                for x in 0..16usize {
                    for z in 0..16usize {
                        for y in (0..384usize).rev() {
                            let value = buffer[volume.index([x, y, z]).unwrap()];
                            if value > 0.0 { continue; }
                            let state = aquifer.compute_substance(&mut context, [bx + x as i32, y as i32 - 64, bz + z as i32], f64::from(value))?;
                            hash = hash.wrapping_mul(31).wrapping_add(state.map_or(9, |s| u64::from(s.0)));
                            asked += usize::from(round == 0);
                        }
                    }
                }
                t[1] += clock.elapsed().as_secs_f64();
                let known: Vec<(i64, i32)> = aquifer.cached_surfaces().collect();
                context.reset();
                let clock = Instant::now();
                let mut sum = 0f32;
                for &(key, _) in &known[121..] {
                    let at = ChunkPos::unpack(key);
                    sum += surface.sample_value(&mut context, [at.x, 0, at.z])?;
                }
                t[2] += clock.elapsed().as_secs_f64();
                std::hint::black_box(sum);
                context.reset();
                let clock = Instant::now();
                let mut out = [0f32; 16];
                surface.sample_volume(&mut context, &mut out, DensityVolume::new([4, 1, 4], [bx, 0, bz], [4, 1, 4])?)?;
                t[3] += clock.elapsed().as_secs_f64();
                std::hint::black_box(out);
                if round == 0 {
                    extras += known.len() - 121;
                    for &(key, _) in &known[121..] {
                        let at = ChunkPos::unpack(key);
                        context.reset();
                        let bits = surface.sample_value(&mut context, [at.x, 0, at.z])?.to_bits();
                        if let Some(before) = shared.insert(key, bits) {
                            repeated += 1;
                            scalar_unstable += usize::from(before != bits);
                        }
                    }
                    let low = ChunkPos::unpack(known[0].0);
                    let mut whole = vec![0f32; 121];
                    context.reset();
                    surface.sample_volume(&mut context, &mut whole, DensityVolume::new([11, 1, 11], [low.x, 0, low.z], [4, 1, 4])?)?;
                    for shape in [[4i32, 1, 4], [1, 1, 11], [3, 1, 5], [7, 1, 2]] {
                        for ox in (0..=11 - shape[0]).step_by(3) {
                            for oz in (0..=11 - shape[2]).step_by(3) {
                                context.reset();
                                let mut part = vec![0f32; (shape[0] * shape[2]) as usize];
                                let volume = DensityVolume::new(shape, [low.x + ox * 4, 0, low.z + oz * 4], [4, 1, 4])?;
                                surface.sample_volume(&mut context, &mut part, volume)?;
                                for x in 0..shape[0] { for z in 0..shape[2] {
                                    let a = part[volume.index([x as usize, 0, z as usize]).unwrap()];
                                    bits_checked += 1;
                                    bits_differ += usize::from(a.to_bits() != whole[((ox + x) * 11 + oz + z) as usize].to_bits());
                                } }
                            }
                        }
                    }
                    for x in 0..11 { for z in 0..11 {
                        context.reset();
                        let one = surface.sample_value(&mut context, [low.x + x * 4, 0, low.z + z * 4])?;
                        scalar_bits_differ += usize::from(one.to_bits() != whole[(x * 11 + z) as usize].to_bits());
                    } }
                    for (at, status) in aquifer.cached_cells() {
                        if status.is_some() {
                            let at = BlockPos::unpack(at);
                            cells += 1;
                            on_lattice += usize::from(at.x & 3 == 0 && at.z & 3 == 0);
                        }
                    }
                    for &(key, level) in &known[..121] {
                        let at = ChunkPos::unpack(key);
                        for shape in [[1, 1, 1], [4, 1, 4], [2, 1, 7]] {
                            context.reset();
                            let volume = DensityVolume::new(shape, [at.x, 0, at.z], [4, 1, 4])?;
                            let mut out = vec![0f32; volume.size()];
                            surface.sample_volume(&mut context, &mut out, volume)?;
                            differ += usize::from(f64::from(out[0]).floor() as i32 != level);
                        }
                        context.reset();
                        let one = surface.sample_value(&mut context, [at.x, 0, at.z])?;
                        scalar_differ += usize::from(f64::from(one).floor() as i32 != level);
                    }
                }
            }
        }
        if round > 0 {
            for (list, t) in [&mut setup, &mut query, &mut extra, &mut tile, &mut density].into_iter().zip(t) { list.push(t * 1e6 / chunks); }
        }
    }
    println!("AQUIFER bits: {bits_checked} grid levels in other volume shapes, {bits_differ} differ; scalar against grid {scalar_bits_differ} of {} differ; {:.1}% of the levels outside the grid were already worked out for an earlier chunk, {scalar_unstable} of them unlike before",
        121 * size * size.min(24), 100.0 * repeated as f64 / extras as f64);
    let n = f64::from(size * size.min(24));
    println!("AQUIFER ms per chunk: setup {:.4} (one 4x4 tile {:.4}), scalar levels outside the grid {:.4}, all substance queries {:.4}, density {:.4}",
        median(&mut setup), median(&mut tile), median(&mut extra), median(&mut query), median(&mut density));
    println!("per chunk: {:.1} scalar levels, {:.1} fluid cells of which {:.2} on the quart lattice, {:.0} blocks asked; levels that differ by shape {differ}, by scalar path {scalar_differ}; hash {hash:016x}",
        extras as f64 / n, f64::from(cells) / n, on_lattice as f64 / n, asked as f64 / n);
    Ok(())
}
