//! Biome baking and hand-over: median microseconds per 384 high chunk.
use horizon_core::{paletted::{PalettedContainer, Strategy}, position::ChunkPos};
use horizon_world::worldgen::biome_chunk::{BlockBiomeChunk, bake_block_biomes};
use std::{hint::black_box, time::Instant};
fn median(v: &mut [f64]) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }
fn old(baked: &BlockBiomeChunk<u32>, map: &[u16]) -> u64 {
    let strategy = Strategy::block_biomes(16);
    let mut values = [0u32; 4096];
    let mut sum = 0;
    for i in 0..24 {
        let c = if let Some(&id) = baked.uniform_section(i) {
            PalettedContainer::new(strategy, u32::from(map[id as usize]))
        } else {
            for (v, id) in values.iter_mut().zip(baked.section(i).unwrap()) { *v = u32::from(map.get(*id as usize).copied().unwrap_or(0)); }
            PalettedContainer::from_values(strategy, &values)
        };
        sum += u64::from(c.get(4095)) + u64::from(c.bits());
        black_box(&c);
    }
    sum
}
//NEW fn new(baked: &BlockBiomeChunk<u32>, map: &[u16]) -> u64 {
//NEW     let strategy = Strategy::block_biomes(16);
//NEW     let mut sum = 0;
//NEW     for i in 0..24 {
//NEW         let c = if let Some((biomes, indices)) = baked.packed_section(i) {
//NEW             let palette: Vec<u32> = biomes.iter().map(|id| u32::from(map.get(*id as usize).copied().unwrap_or(0))).collect();
//NEW             PalettedContainer::from_packed_indices(strategy, indices, &palette)
//NEW         } else { PalettedContainer::new(strategy, u32::from(map[*baked.uniform_section(i).unwrap() as usize])) };
//NEW         sum += u64::from(c.get(4095)) + u64::from(c.bits());
//NEW         black_box(&c);
//NEW     }
//NEW     sum
//NEW }
fn main() {
    let map: Vec<u16> = (0..64).map(|i| 63 - i).collect();
    // Biome areas about `scale` quarts wide; caves under a depth of 8 quarts in some of them.
    for (name, scale) in [("areas of 8 quarts", 8.0), ("areas of 24 quarts", 24.0), ("areas of 60 quarts", 60.0)] {
        let biome = |q: [i32; 3]| -> u32 {
            let (x, z) = (f64::from(q[0]) / scale, f64::from(q[2]) / scale);
            let area = |v: f64| (v + 0.35 * (v * 2.1).sin()).floor() as i32;
            let top = (area(x + 0.3 * z) * 7 + area(z - 0.2 * x) * 13).rem_euclid(24) as u32;
            if q[1] < 4 && top % 3 == 0 { 30 + top % 4 } else { top }
        };
        let (mut bake, mut hand, mut fresh) = (vec![], vec![], vec![]);
        let (mut hash, mut mixed) = (0u64, 0);
        for round in 0..9 {
            let clock = Instant::now();
            let baked: Vec<_> = (0..256).map(|i| bake_block_biomes(ChunkPos::new(i % 16, i / 16), -64, 384, 77, biome).unwrap()).collect();
            bake.push(clock.elapsed().as_secs_f64() * 1e6 / 256.0);
            let clock = Instant::now();
            let a: u64 = baked.iter().map(|b| old(b, &map)).sum();
            hand.push(clock.elapsed().as_secs_f64() * 1e6 / 256.0);
            #[allow(unused_mut, unused_assignments)]
            let mut b = a;
            let clock = Instant::now();
//NEW             b = baked.iter().map(|b| new(b, &map)).sum();
            fresh.push(clock.elapsed().as_secs_f64() * 1e6 / 256.0);
            assert_eq!(a, b);
            if round == 0 {
                for c in &baked {
                    for i in 0..24 {
                        mixed += u32::from(c.uniform_section(i).is_none());
                        for &v in c.section(i).unwrap() { hash = hash.wrapping_mul(0x100_0000_01b3) ^ u64::from(v); }
                    }
                }
            }
        }
        println!("BIOMES {name}: bake {:.1} us, hand over by unpacking {:.1} us, packed {:.1} us; {:.2} mixed sections a chunk, hash {hash:016x}",
            median(&mut bake), median(&mut hand), median(&mut fresh), f64::from(mixed) / 256.0);
    }
}
