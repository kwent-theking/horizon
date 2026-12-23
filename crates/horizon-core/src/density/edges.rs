//! Lattice columns on the border between two chunks, kept for the chunk on the other side.
//!
//! A chunk's cell lattice includes the first columns of the chunks after it, so neighbours sample
//! the columns on their common border twice. Only functions that are pointwise and hold no cache
//! take part: a cache keeps the last volume it was asked for, and later single reads of it would
//! see that a smaller one was sampled.
use super::*;
use std::{ops::Range, sync::Mutex};

const CHUNK_SIZE: i32 = 16;
/// Two rows of 256 chunks, for the borders along X and along Z.
const EDGE_SLOTS: usize = 256 * 2 * 2;
/// Bounds the store at 1 MiB of values; an overworld border has 5 columns of 49.
const MAX_EDGE_VALUES: usize = 256;

/// The function's compiler and its id there, and the border's part of the lattice.
type EdgeKey = ((u64, usize), DensityVolume);

#[derive(Debug, Default)]
struct EdgeSlot {
    key: Option<EdgeKey>,
    values: Vec<f32>,
}

/// The borders sampled last, for one level's workers. Each has one slot it can be in, and a
/// lost or locked one is sampled again.
#[derive(Debug)]
pub struct LatticeEdges(Box<[Mutex<EdgeSlot>]>);

impl Default for LatticeEdges {
    fn default() -> Self {
        Self((0..EDGE_SLOTS).map(|_| Mutex::default()).collect())
    }
}

impl LatticeEdges {
    pub fn clear(&self) {
        for slot in &self.0 {
            *slot.lock().unwrap() = EdgeSlot::default();
        }
    }

    fn slot(&self, edge: DensityVolume) -> &Mutex<EdgeSlot> {
        let [x, _, z] = edge
            .minimum()
            .map(|block| block.div_euclid(CHUNK_SIZE) as usize);
        let along_z = usize::from(edge.sizes()[0] == 1);
        &self.0[((x & 255) * 2 + (z & 1)) * 2 + along_z]
    }

    /// Copies a known border's values to its columns of `buffer`; false when it is not known.
    fn load(&self, sampler: (u64, usize), side: Side, buffer: &mut [f32]) -> bool {
        let Ok(slot) = self.slot(side.edge).try_lock() else {
            return false;
        };
        if slot.key != Some((sampler, side.edge)) {
            return false;
        }
        let size_y = side.edge.sizes()[1];
        for (column, values) in side.columns().zip(slot.values.chunks_exact(size_y)) {
            buffer[column].copy_from_slice(values);
        }
        true
    }

    fn store(&self, sampler: (u64, usize), side: Side, buffer: &[f32]) {
        let Ok(mut slot) = self.slot(side.edge).try_lock() else {
            return;
        };
        slot.key = Some((sampler, side.edge));
        slot.values.clear();
        slot.values.reserve_exact(side.edge.size());
        for column in side.columns() {
            slot.values.extend_from_slice(&buffer[column]);
        }
    }
}

/// One of a chunk lattice's four outer planes: its columns in the whole lattice's buffer are
/// `first`, `first + stride`, ...
#[derive(Clone, Copy)]
struct Side {
    edge: DensityVolume,
    first: usize,
    stride: usize,
}

impl Side {
    fn columns(self) -> impl Iterator<Item = Range<usize>> {
        let [size_x, size_y, size_z] = self.edge.sizes();
        (0..size_x * size_z).map(move |index| {
            let start = (self.first + index * self.stride) * size_y;
            start..start + size_y
        })
    }
}

/// The sides at the lowest X, the highest X, the lowest Z and the highest Z.
fn sides(volume: DensityVolume) -> Result<[Side; 4], SampleError> {
    let [size_x, size_y, size_z] = volume.sizes();
    let [x, y, z] = volume.minimum();
    let [last_x, _, last_z] = volume.maximum();
    let side = |sizes: [usize; 3], minimum, first, stride| -> Result<Side, SampleError> {
        let sizes = sizes.map(|size| size as i32);
        Ok(Side {
            edge: DensityVolume::new(sizes, minimum, volume.steps())?,
            first,
            stride,
        })
    };
    Ok([
        side([1, size_y, size_z], [x, y, z], 0, 1)?,
        side(
            [1, size_y, size_z],
            [last_x, y, z],
            (size_x - 1) * size_z,
            1,
        )?,
        side([size_x, size_y, 1], [x, y, z], 0, size_z)?,
        side([size_x, size_y, 1], [x, y, last_z], size_z - 1, size_z)?,
    ])
}

/// Whether `volume` is a chunk's lattice, from its first column to its neighbours' first ones,
/// with borders the store takes.
fn is_chunk_lattice(volume: DensityVolume) -> bool {
    let [size_x, size_y, size_z] = volume.sizes();
    let spans_chunk = |axis: usize| {
        let length = (volume.sizes()[axis] as i64 - 1) * i64::from(volume.steps()[axis]);
        length == i64::from(CHUNK_SIZE) && volume.minimum()[axis].rem_euclid(CHUNK_SIZE) == 0
    };
    spans_chunk(0) && spans_chunk(2) && size_x.max(size_z) * size_y <= MAX_EDGE_VALUES
}

/// A pointwise function without caches whose chunk borders are shared between the contexts that
/// have the same [`LatticeEdges`].
#[derive(Debug)]
pub(super) struct EdgeSharingSampler {
    input: Arc<dyn DensitySampler>,
    /// Equal for samplers compiled from the same function by one compiler.
    identity: (u64, usize),
}

impl EdgeSharingSampler {
    pub fn new(input: Arc<dyn DensitySampler>, identity: (u64, usize)) -> Self {
        debug_assert!(is_pointwise(&input));
        Self { input, identity }
    }

    /// Takes the known sides, samples the rectangle of columns between them and keeps the sides
    /// that were not known.
    fn sample_between_edges(
        &self,
        context: &mut SamplerContext,
        edges: &LatticeEdges,
        buffer: &mut [f32],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        let sides = sides(volume)?;
        let known = sides.map(|side| edges.load(self.identity, side, buffer));
        let [size_x, size_y, size_z] = volume.sizes();
        let [low_x, high_x, low_z, high_z] = known.map(usize::from);
        let (x, z) = (low_x..size_x - high_x, low_z..size_z - high_z);
        if known == [false; 4] {
            self.input.sample_volume(context, buffer, volume)?;
        } else if !x.is_empty() && !z.is_empty() {
            let rest = DensityVolume::new(
                [x.len(), size_y, z.len()].map(|size| size as i32),
                [
                    volume.coordinate(0, x.start),
                    volume.minimum()[1],
                    volume.coordinate(2, z.start),
                ],
                volume.steps(),
            )?;
            context.with_buffer(rest.size(), |context, values| {
                self.input.sample_volume(context, values, rest)?;
                let run = z.len() * size_y;
                for (x, values) in x.zip(values.chunks_exact(run)) {
                    let start = (z.start + x * size_z) * size_y;
                    buffer[start..start + run].copy_from_slice(values);
                }
                Ok(())
            })?;
        }
        for (side, known) in sides.into_iter().zip(known) {
            if !known {
                edges.store(self.identity, side, buffer);
            }
        }
        Ok(())
    }
}

impl DensitySampler for EdgeSharingSampler {
    fn pointwise_inputs(&self) -> Option<Vec<&Arc<dyn DensitySampler>>> {
        Some(vec![&self.input])
    }
    fn scalar_matches_volume_inputs(&self) -> Option<Vec<&Arc<dyn DensitySampler>>> {
        Some(vec![&self.input])
    }
    fn cell_range(
        &self,
        context: &SamplerContext,
        cell: DensityVolume,
        memo: &mut CellRangeMemo,
    ) -> Option<Interval> {
        self.input.cell_range_shared(context, cell, memo)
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
        if buffer.len() != volume.size() || !is_chunk_lattice(volume) {
            return self.input.sample_volume(context, buffer, volume);
        }
        let Some(edges) = context.edges.take() else {
            return self.input.sample_volume(context, buffer, volume);
        };
        let result = self.sample_between_edges(context, &edges, buffer, volume);
        context.edges = Some(edges);
        result
    }
    fn sample_needed(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f32],
        volume: DensityVolume,
        needed: &[u64],
    ) -> Result<(), SampleError> {
        // Values that are not needed may be anything: they are never kept.
        self.input.sample_needed(context, buffer, volume, needed)
    }
}

#[cfg(test)]
mod tests;
