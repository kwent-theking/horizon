use super::*;
use crate::{
    density::graph::{
        DensityCompiler, DensityGraph, GraphBinary, GraphNode, UpscaleAxis, UpscaleMode,
    },
    random::LegacyRandom,
};
use std::sync::atomic::{AtomicUsize, Ordering};

const OVERWORLD: BlendedNoise = BlendedNoise {
    xz_scale: 0.25,
    y_scale: 0.125,
    xz_factor: 80.0,
    y_factor: 160.0,
    smear_scale_multiplier: 8.0,
};
const IDENTITY: (u64, usize) = (3, 5);
/// The chunk offsets of the neighbours, in the order of [`sides`].
const NEIGHBOURS: [[i32; 2]; 4] = [[-16, 0], [16, 0], [0, -16], [0, 16]];

/// Counts the values asked of the function below the shared borders.
#[derive(Debug)]
struct Counted {
    input: Arc<dyn DensitySampler>,
    values: AtomicUsize,
}
impl DensitySampler for Counted {
    fn pointwise_inputs(&self) -> Option<Vec<&Arc<dyn DensitySampler>>> {
        Some(vec![&self.input])
    }
    fn sample_value(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<f32, SampleError> {
        self.input.sample_value(context, position)
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f32],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        self.values.fetch_add(volume.size(), Ordering::Relaxed);
        self.input.sample_volume(context, buffer, volume)
    }
}

fn counted(noise: BlendedNoise) -> Arc<Counted> {
    let input = noise.compile(&mut LegacyRandom::new(1337)).unwrap();
    Arc::new(Counted {
        input: Arc::new(input),
        values: AtomicUsize::new(0),
    })
}

fn sample(
    sampler: &dyn DensitySampler,
    edges: Option<&Arc<LatticeEdges>>,
    volume: DensityVolume,
) -> Vec<u32> {
    let mut context = SamplerContext::cached();
    if let Some(edges) = edges {
        context.share_edges(edges.clone());
    }
    let mut values = vec![f32::NAN; volume.size()];
    sampler
        .sample_volume(&mut context, &mut values, volume)
        .unwrap();
    values.into_iter().map(f32::to_bits).collect()
}

fn moved(volume: DensityVolume, [x, y, z]: [i32; 3]) -> DensityVolume {
    let [min_x, min_y, min_z] = volume.minimum();
    DensityVolume::new(
        volume.sizes().map(|size| size as i32),
        [min_x + x, min_y + y, min_z + z],
        volume.steps(),
    )
    .unwrap()
}

fn negate_all(edges: &LatticeEdges) {
    for slot in &edges.0 {
        for value in &mut slot.lock().unwrap().values {
            *value = -*value;
        }
    }
}

fn known_edges(edges: &LatticeEdges) -> usize {
    let is_known = |slot: &&Mutex<EdgeSlot>| slot.lock().unwrap().key.is_some();
    edges.0.iter().filter(is_known).count()
}

#[test]
fn any_known_sides_give_the_whole_lattices_bits_from_fewer_samples() {
    let end = BlendedNoise {
        y_scale: 0.25,
        smear_scale_multiplier: 4.0,
        ..OVERWORLD
    };
    for (noise, sizes, minimum, steps) in [
        (OVERWORLD, [5, 49, 5], [-16, -64, 32], [4, 8, 4]),
        (end, [3, 33, 3], [1024, 0, -4096], [8, 4, 8]),
        // Too many Ys for the masks of needed values.
        (OVERWORLD, [3, 65, 3], [-32, -256, -16], [8, 8, 8]),
        // Nothing is left between four known sides.
        (end, [2, 9, 2], [29_999_968, -64, 0], [16, 8, 16]),
        (OVERWORLD, [3, 17, 5], [0, 0, 0], [8, 8, 4]),
    ] {
        let volume = DensityVolume::new(sizes, minimum, steps).unwrap();
        let input = counted(noise);
        let sampler = EdgeSharingSampler::new(input.clone(), IDENTITY);
        let expected = sample(&*input, None, volume);
        for known in 0..16_usize {
            let edges = Arc::new(LatticeEdges::default());
            let is_known = |side: usize| (known >> side) & 1;
            for (side, [x, z]) in NEIGHBOURS.into_iter().enumerate() {
                if is_known(side) == 0 {
                    continue;
                }
                let neighbours = Arc::new(LatticeEdges::default());
                sample(&sampler, Some(&neighbours), moved(volume, [x, 0, z]));
                let border = sides(volume).unwrap()[side];
                let mut values = vec![f32::NAN; volume.size()];
                assert!(neighbours.load(IDENTITY, border, &mut values));
                edges.store(IDENTITY, border, &values);
            }
            input.values.store(0, Ordering::Relaxed);
            let actual = sample(&sampler, Some(&edges), volume);
            assert!(actual == expected, "{volume:?} with sides {known:04b}");
            let [size_x, size_y, size_z] = volume.sizes();
            let columns =
                (size_x - is_known(0) - is_known(1)) * (size_z - is_known(2) - is_known(3));
            let sampled = input.values.load(Ordering::Relaxed);
            assert_eq!(sampled, columns * size_y, "sides {known:04b}");
        }
    }
}

#[test]
fn another_function_height_or_cell_does_not_take_a_border() {
    let volume = DensityVolume::new([5, 17, 5], [0, -64, 0], [4, 8, 4]).unwrap();
    let input = counted(OVERWORLD);
    let sampler = EdgeSharingSampler::new(input.clone(), IDENTITY);
    let edges = Arc::default();
    sample(&sampler, Some(&edges), volume);
    // A border that is taken shows in the values from here on.
    negate_all(&edges);
    let next = moved(volume, [16, 0, 0]);
    assert!(sample(&sampler, Some(&edges), next) != sample(&*input, None, next));

    let resized = |sizes, steps| DensityVolume::new(sizes, [16, -64, 0], steps).unwrap();
    for (identity, volume) in [
        ((3, 6), next),
        ((4, 5), next),
        (IDENTITY, moved(next, [0, 8, 0])),
        (IDENTITY, resized([5, 18, 5], [4, 8, 4])),
        (IDENTITY, resized([5, 17, 5], [4, 4, 4])),
        (IDENTITY, resized([3, 17, 5], [8, 8, 4])),
    ] {
        let edges = Arc::default();
        sample(&sampler, Some(&edges), moved(next, [-16, 0, 0]));
        negate_all(&edges);
        let other = EdgeSharingSampler::new(input.clone(), identity);
        let actual = sample(&other, Some(&edges), volume);
        assert!(actual == sample(&*input, None, volume), "{volume:?}");
    }
}

#[test]
fn only_whole_chunk_lattices_are_kept_and_the_store_does_not_grow() {
    let sampler = EdgeSharingSampler::new(Arc::new(ConstantSampler(1.0)), IDENTITY);
    let edges = Arc::default();
    for (sizes, minimum, steps) in [
        ([4, 49, 4], [0, -64, 0], [4, 8, 4]),
        ([5, 49, 5], [4, -64, 0], [4, 8, 4]),
        ([16, 49, 16], [0, -64, 0], [1, 8, 1]),
        ([5, 52, 5], [0, -64, 0], [4, 8, 4]),
    ] {
        let volume = DensityVolume::new(sizes, minimum, steps).unwrap();
        sample(&sampler, Some(&edges), volume);
        assert_eq!(known_edges(&edges), 0, "{volume:?}");
    }
    let volume = DensityVolume::new([5, 49, 5], [0, -64, 0], [4, 8, 4]).unwrap();
    // Values that nobody needs are not kept.
    let mut context = SamplerContext::default();
    context.share_edges(edges.clone());
    let mut values = vec![0.0; volume.size()];
    sampler
        .sample_needed(&mut context, &mut values, volume, &[1; 25])
        .unwrap();
    assert_eq!(known_edges(&edges), 0);

    let largest = DensityVolume::new([5, 51, 5], [0, -64, 0], [4, 8, 4]).unwrap();
    for x in -300..300 {
        for z in -2..2 {
            sample(&sampler, Some(&edges), moved(largest, [x * 16, 0, z * 16]));
        }
    }
    assert_eq!(known_edges(&edges), EDGE_SLOTS);
    let capacity = |slot: &Mutex<EdgeSlot>| slot.lock().unwrap().values.capacity();
    assert!(edges.0.iter().map(capacity).sum::<usize>() <= EDGE_SLOTS * MAX_EDGE_VALUES);
    edges.clear();
    assert_eq!(known_edges(&edges), 0);
    assert_eq!(edges.0.iter().map(capacity).sum::<usize>(), 0);
}

/// The overworld's shape around its terrain noise: cached, below an interpolation.
fn terrain() -> Arc<dyn DensitySampler> {
    let mut graph = DensityGraph::new();
    let noise = graph.insert(GraphNode::BlendedNoise(OVERWORLD)).unwrap();
    let height = graph
        .insert(GraphNode::Gradient {
            axis: Axis::Y,
            tiling: TilingMode::ClampToEdge,
            from: -64,
            to: 320,
            low: 1.5,
            high: -1.5,
        })
        .unwrap();
    let sum = graph
        .insert(GraphNode::Binary {
            kind: GraphBinary::Add,
            left: height,
            right: noise,
        })
        .unwrap();
    let cached = graph.insert(GraphNode::Cache(sum)).unwrap();
    let axes = [4, 8, 4].map(|cell_size| UpscaleAxis {
        mode: UpscaleMode::InterpolateLinear,
        cell_size,
    });
    let root = graph
        .insert(GraphNode::Upscale {
            input: cached,
            axes,
        })
        .unwrap();
    DensityCompiler::new_seeded(graph, 1337, false)
        .get_sampler(root)
        .unwrap()
}

/// A chunk's terrain and what its caches hold afterwards.
fn sample_terrain(
    sampler: &dyn DensitySampler,
    edges: Option<&Arc<LatticeEdges>>,
    x: i32,
) -> (Vec<u32>, Vec<(DensityVolume, Vec<u32>)>) {
    let bits = |values: &[f32]| -> Vec<u32> { values.iter().map(|v| v.to_bits()).collect() };
    let volume = DensityVolume::new([16, 384, 16], [x, -64, 48], [1; 3]).unwrap();
    let mut context = SamplerContext::cached();
    if let Some(edges) = edges {
        context.share_edges(edges.clone());
    }
    let mut values = vec![f32::NAN; volume.size()];
    context
        .sample_terrain(sampler, &mut values, volume, i32::MIN)
        .unwrap();
    let caches = (context.caches.iter().flatten())
        .filter_map(|cell| Some((cell.volume?, bits(&cell.buffer))))
        .collect();
    (bits(&values), caches)
}

#[test]
fn terrain_and_its_caches_are_the_same_beside_a_known_chunk() {
    let sampler = terrain();
    let edges = Arc::default();
    let expected = sample_terrain(&*sampler, None, -16);
    assert_eq!(expected.1.len(), 1);
    sample_terrain(&*sampler, Some(&edges), -32);
    let actual = sample_terrain(&*sampler, Some(&edges), -16);
    assert!(actual == expected, "a shared border changed the terrain");

    // Wrong borders show in the terrain: the compiled noise does take them.
    edges.clear();
    sample_terrain(&*sampler, Some(&edges), -32);
    negate_all(&edges);
    let wrong = sample_terrain(&*sampler, Some(&edges), -16);
    assert!(wrong.0 != expected.0, "the border was not taken");
}
