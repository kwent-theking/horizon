//! Interpolation corners that the terrain of neighbouring chunks shares.
use super::*;
use std::sync::{Mutex, PoisonError};

/// Borders between chunks along each axis that have a slot of their own.
const SLOTS: i32 = 1024;
/// The slots from a chunk to the next one along z: more than the widest strip of chunks that
/// pregeneration sweeps, and odd, so that neither a row nor a column of chunks meets itself.
const ROW: i32 = 257;

/// An interpolation's compiled function ([`InterpolatedSampler::with_identity`]).
type Function = (u64, usize);

/// The samples of the interpolation corners on the borders between chunks. Two chunks need each
/// border: the first to sample its terrain leaves the samples here, and the second takes them.
///
/// The slots are fixed: a border replaces the one that had its slot, so that borders whose second
/// chunk never comes do not add up.
#[derive(Debug)]
pub struct SharedCorners {
    slots: Box<[Mutex<Border>]>,
}
#[derive(Debug, Default)]
struct Border {
    /// The chunk to the east or south of it.
    chunk: [i32; 2],
    samples: Vec<Samples>,
}
/// The values of `function` at the corners of a border, column after column from `bottom` up.
#[derive(Debug)]
struct Samples {
    function: Function,
    bottom: i32,
    values: Box<[f32]>,
}
impl Default for SharedCorners {
    fn default() -> Self {
        Self {
            slots: (0..2 * SLOTS).map(|_| Mutex::default()).collect(),
        }
    }
}
impl SharedCorners {
    pub fn clear(&self) {
        for slot in &self.slots {
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Border::default();
        }
    }

    /// Takes the samples of `function` out of the border at `side`.
    fn take(&self, side: Side, function: Function) -> Option<Box<[f32]>> {
        self.with_border(side, |samples| {
            let index = samples
                .iter()
                .position(|known| known.function == function)?;
            let known = samples.swap_remove(index);
            (known.bottom == side.start[1]).then_some(known.values)
        })
    }
    /// Leaves samples that the border did not have for its second chunk. If they are there by
    /// now, that chunk has sampled them at the same time as this one, and nobody needs them.
    fn leave(&self, side: Side, function: Function, values: Box<[f32]>) {
        self.with_border(side, |samples| {
            let count = samples.len();
            samples.retain(|known| known.function != function);
            if samples.len() == count {
                samples.push(Samples {
                    function,
                    bottom: side.start[1],
                    values,
                });
            }
        });
    }
    /// Runs `use_samples` with what is known of the border at `side`.
    fn with_border<T>(&self, side: Side, use_samples: impl FnOnce(&mut Vec<Samples>) -> T) -> T {
        let [x, _, z] = side.start.map(|block| block.div_euclid(16));
        let slot = x.wrapping_add(z.wrapping_mul(ROW)).rem_euclid(SLOTS) as usize;
        let mut border = self.slots[2 * slot + side.along / 2]
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if border.chunk != [x, z] {
            border.chunk = [x, z];
            border.samples.clear();
        }
        use_samples(&mut border.samples)
    }
}

/// One side of a chunk's lattice of corners.
#[derive(Clone, Copy)]
struct Side {
    /// Its first corner.
    start: [i32; 3],
    /// The horizontal axis it runs along, 0 or 2.
    along: usize,
    /// Its index along the other one.
    at: usize,
}
impl Side {
    /// The west, east, north and south side of `lattice`.
    fn all(lattice: DensityVolume) -> [Self; 4] {
        let side = |along: usize, last: bool| {
            let across = 2 - along;
            let at = if last { lattice.sizes()[across] - 1 } else { 0 };
            let mut start = lattice.minimum();
            start[across] = lattice.coordinate(across, at);
            Self { start, along, at }
        };
        [side(2, false), side(2, true), side(0, false), side(0, true)]
    }
    /// Where each of its columns starts in a buffer over `lattice`.
    fn columns(self, lattice: DensityVolume) -> impl Iterator<Item = usize> {
        let [_, levels, size_z] = lattice.sizes();
        (0..lattice.sizes()[self.along]).map(move |index| {
            let [x, z] = if self.along == 0 {
                [index, self.at]
            } else {
                [self.at, index]
            };
            (z + x * size_z) * levels
        })
    }
}

/// Whether `lattice` holds the corners of one chunk's cells, with some inside the chunk.
fn is_chunk(lattice: DensityVolume) -> bool {
    [0, 2].into_iter().all(|axis| {
        let (size, step) = (lattice.sizes()[axis] as i32, lattice.steps()[axis]);
        size > 2 && (size - 1) * step == 16 && lattice.minimum()[axis].rem_euclid(16) == 0
    })
}

/// How many levels of `lattice` to sample without the sides that are known up to there, the
/// levels above being sampled whole: those that leave the fewest corners to sample.
fn levels_with_sides(lattice: DensityVolume, known: [usize; 4]) -> usize {
    let [size_x, levels, size_z] = lattice.sizes();
    let sampled = |height: usize| {
        let [west, east, north, south] = known.map(|known| usize::from(known >= height));
        height * (size_x - west - east) * (size_z - north - south)
            + (levels - height) * size_x * size_z
    };
    (known.into_iter())
        .filter(|&height| height > 0)
        .min_by_key(|&height| sampled(height))
        .unwrap_or(0)
}

impl SamplerContext {
    /// Lets the terrain sampled with this context share its corners with the chunks around it.
    pub fn share_corners(&mut self, shared: Arc<SharedCorners>) {
        self.shared_corners = Some(shared);
    }

    /// Samples `input`, the input of an interpolation with the identity `function`, at the corners
    /// in `lattice`, but for those that a neighbouring chunk has sampled. An input with a
    /// `function` must be pointwise where no old terrain is blended in.
    pub(super) fn sample_chunk_corners(
        &mut self,
        function: Option<Function>,
        input: &dyn DensitySampler,
        corners: &mut [f32],
        lattice: DensityVolume,
    ) -> Result<(), SampleError> {
        let shared = (self.shared_corners.clone())
            .filter(|_| is_chunk(lattice) && !self.fields.blend())
            .zip(function);
        let Some((shared, function)) = shared else {
            return input.sample_volume(self, corners, lattice);
        };
        let sides = Side::all(lattice).map(|side| (side, shared.take(side, function)));
        let levels = lattice.sizes()[1];
        let stored = sides.each_ref().map(|(side, values)| {
            let columns = lattice.sizes()[side.along];
            values.as_ref().map_or(0, |values| values.len() / columns)
        });
        let height = levels_with_sides(lattice, stored.map(|stored| stored.min(levels)));
        if height == 0 {
            input.sample_volume(self, corners, lattice)?;
        } else {
            let known = stored.map(|stored| stored >= height);
            self.in_parts = true;
            let result = self.sample_without_sides(input, corners, lattice, height, known);
            self.in_parts = false;
            result?;
        }
        for ((side, values), stored) in sides.iter().zip(stored) {
            let Some(values) = values.as_ref().filter(|_| stored >= height) else {
                continue;
            };
            for (start, column) in side.columns(lattice).zip(values.chunks_exact(stored)) {
                corners[start..start + height].copy_from_slice(&column[..height]);
            }
        }
        // Two sides have a column in common, so that all of them are filled in by now.
        for (side, values) in sides {
            if values.is_none() {
                let columns = side.columns(lattice);
                let values = columns.flat_map(|start| &corners[start..start + levels]);
                shared.leave(side, function, values.copied().collect());
            }
        }
        Ok(())
    }

    /// Samples `input` over the lowest `height` levels of `lattice` without its `known` sides, and
    /// over all of the levels above.
    fn sample_without_sides(
        &mut self,
        input: &dyn DensitySampler,
        corners: &mut [f32],
        lattice: DensityVolume,
        height: usize,
        known: [bool; 4],
    ) -> Result<(), SampleError> {
        let [size_x, levels, size_z] = lattice.sizes();
        let [west, east, north, south] = known.map(usize::from);
        let below = [west..size_x - east, 0..height, north..size_z - south];
        let above = [0..size_x, height..levels, 0..size_z];
        for [xs, ys, zs] in [below, above] {
            if ys.is_empty() {
                continue;
            }
            let part = DensityVolume::new(
                [&xs, &ys, &zs].map(|range| range.len() as i32),
                [
                    lattice.coordinate(0, xs.start),
                    lattice.coordinate(1, ys.start),
                    lattice.coordinate(2, zs.start),
                ],
                lattice.steps(),
            )?;
            self.with_buffer(part.size(), |context, samples| {
                input.sample_volume(context, samples, part)?;
                let columns = xs.flat_map(|x| zs.clone().map(move |z| z + x * size_z));
                for (column, samples) in columns.zip(samples.chunks_exact(ys.len())) {
                    corners[column * levels..][ys.clone()].copy_from_slice(samples);
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

/// Copies to `buffer` the values over `part` from the `values` over `volume`, if all are there.
pub(super) fn copy_part(
    values: &[f32],
    volume: DensityVolume,
    buffer: &mut [f32],
    part: DensityVolume,
) -> bool {
    if part.steps() != volume.steps() || volume.index_of_block(part.maximum()).is_none() {
        return false;
    }
    let Some(first) = volume.index_of_block(part.minimum()) else {
        return false;
    };
    let [_, levels, size_z] = volume.sizes();
    let [_, part_levels, part_z] = part.sizes();
    for (index, column) in buffer.chunks_exact_mut(part_levels).enumerate() {
        let start = first + (index % part_z + index / part_z * size_z) * levels;
        column.copy_from_slice(&values[start..start + part_levels]);
    }
    true
}

#[cfg(test)]
mod tests;
