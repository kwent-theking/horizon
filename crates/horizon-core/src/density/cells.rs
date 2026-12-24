//! Sign-only terrain sampling. The first tile evaluates interpolation inputs at
//! their original chunk extent (including any climate lattice reuse). Only the
//! pointwise graph above those inputs is evaluated on smaller volumes.
use super::*;

#[derive(Debug)]
pub(super) struct Tiles {
    pub coarse: DensityVolume,
    /// `coarse` without the levels above every tile.
    pub reached: DensityVolume,
    pub corners: Vec<(usize, DensityVolume, Vec<f32>)>,
}

impl Tiles {
    pub fn get(&self, key: usize) -> Option<(DensityVolume, &[f32])> {
        self.corners
            .iter()
            .find(|(id, ..)| *id == key)
            .map(|(_, volume, v)| (*volume, v.as_slice()))
    }
}

impl Interval {
    // Allow for the three lerps, including up to eight repeated Y additions.
    // Scale both ends by the larger magnitude to cover cancellation near zero.
    pub(super) fn widened(self) -> Self {
        let scale = self.min().abs().max(self.max().abs());
        if !scale.is_finite() || scale > f32::MAX / 4.0 {
            return Self::NAI;
        }
        let margin = scale * 1e-5 + 1e-6;
        Self::new(self.min() - margin, self.max() + margin).unwrap_or(Self::NAI)
    }
}

impl SamplerContext {
    /// One range query: a fresh memo for this cell under this context,
    /// dropped when the query returns.
    fn cell_range_query(
        &self,
        sampler: &dyn DensitySampler,
        cell: DensityVolume,
    ) -> Option<Interval> {
        sampler.cell_range_shared(self, cell, &mut CellRangeMemo::default())
    }

    /// Like sample_volume, but positive values may be replaced by 1, and
    /// negative values strictly above negative_limit by -1.
    pub fn sample_terrain(
        &mut self,
        sampler: &dyn DensitySampler,
        output: &mut [f32],
        volume: DensityVolume,
        negative_limit: i32,
    ) -> Result<(), SampleError> {
        check_exact_buffer(output, volume)?;
        let [sx, sy, sz] = volume.sizes();
        let [bx, by, bz] = volume.minimum();
        if self.sparse
            || self.capture.is_some()
            || self.tiles.is_some()
            || sx != 16
            || sz != 16
            || volume.steps() != [1; 3]
        {
            return sampler.sample_volume(self, output, volume);
        }
        for (w, h) in [(4, 8), (8, 4)] {
            if !sy.is_multiple_of(h)
                || bx.rem_euclid(w as i32) != 0
                || bz.rem_euclid(w as i32) != 0
                || by.rem_euclid(h as i32) != 0
            {
                continue;
            }
            let cell =
                DensityVolume::new([w as i32, h as i32, w as i32], volume.minimum(), [1; 3])?;
            // Before capture, walk every branch to reject graphs that cannot
            // be split. NAI means splittable but without a proof for this cell.
            if self.cell_range_query(sampler, cell).is_none() {
                continue;
            }
            let coarse = DensityVolume::new(
                [
                    (16 / w + 1) as i32,
                    (sy / h + 1) as i32,
                    (16 / w + 1) as i32,
                ],
                volume.minimum(),
                [w as i32, h as i32, w as i32],
            )?;
            self.tiles = Some(Tiles {
                coarse,
                reached: coarse,
                corners: Vec::new(),
            });
            let result = self.with_buffer(w * w * sy, |ctx, scratch| {
                ctx.sample_tiles(sampler, output, scratch, coarse, negative_limit)
            });
            self.tiles = None;
            return result;
        }
        for (w, h) in [(4, 8), (8, 4)] {
            if self.splits_into_slabs(sampler, volume, [w, h, w]) {
                return self.sample_slabs(sampler, output, volume, [w, h, w], negative_limit);
            }
        }
        sampler.sample_volume(self, output, volume)
    }

    /// Whether [`Self::sample_slabs`] of `cell` gives the rows of `volume` that it samples the
    /// bits `sample_volume` gives them.
    fn splits_into_slabs(
        &self,
        sampler: &dyn DensitySampler,
        volume: DensityVolume,
        cell: [i32; 3],
    ) -> bool {
        let aligned = (0..3).all(|axis| {
            volume.sizes()[axis].is_multiple_of(cell[axis] as usize)
                && volume.minimum()[axis].rem_euclid(cell[axis]) == 0
        });
        if !aligned {
            return false;
        }
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![sampler];
        while let Some(sampler) = stack.pop() {
            if !seen.insert(std::ptr::from_ref(sampler).cast::<()>()) {
                continue;
            }
            match sampler.slab_inputs(self, cell) {
                Some(inputs) => stack.extend(inputs),
                None => return false,
            }
        }
        true
    }

    /// [`DensitySampler::sample_volume`] one slab of cells along X at a time, so that the graph's
    /// scratch buffers are a slab and not the whole chunk. The interpolations still sample their
    /// corners over the whole chunk at once, and each block's value comes from the same
    /// operations in the same order. The rows above [`Self::rows_to_sample`] are -1.
    fn sample_slabs(
        &mut self,
        sampler: &dyn DensitySampler,
        output: &mut [f32],
        volume: DensityVolume,
        cell: [i32; 3],
        negative_limit: i32,
    ) -> Result<(), SampleError> {
        let rows = self.rows_to_sample(sampler, volume, cell[1] as usize, negative_limit)?;
        if rows == 0 {
            output.fill(-1.0);
            return Ok(());
        }
        let sizes = volume.sizes().map(|size| size as i32);
        let [x, y, z] = volume.minimum();
        let lattice = |rows: i32| {
            DensityVolume::new(
                [
                    sizes[0] / cell[0] + 1,
                    rows / cell[1] + 1,
                    sizes[2] / cell[2] + 1,
                ],
                volume.minimum(),
                cell,
            )
        };
        self.tiles = Some(Tiles {
            coarse: lattice(sizes[1])?,
            reached: lattice(rows as i32)?,
            corners: Vec::new(),
        });
        // X is the buffer's outermost axis: a slab is one run of it.
        let slab_size = volume.size() / (sizes[0] / cell[0]) as usize;
        let result = (0..)
            .step_by(cell[0] as usize)
            .zip(output.chunks_exact_mut(slab_size))
            .try_for_each(|(dx, output)| {
                let slab = DensityVolume::new(
                    [cell[0], rows as i32, sizes[2]],
                    [x.wrapping_add(dx), y, z],
                    [1; 3],
                )?;
                sampler.sample_volume(self, &mut output[..slab.size()], slab)?;
                fill_above(output, rows, volume.sizes()[1]);
                Ok(())
            });
        self.tiles = None;
        result
    }

    /// How many of `volume`'s lowest rows, in whole cells, [`Self::sample_slabs`] samples: every
    /// value above them is known to be negative and lies above `negative_limit`.
    fn rows_to_sample(
        &mut self,
        sampler: &dyn DensitySampler,
        volume: DensityVolume,
        cell_height: usize,
        negative_limit: i32,
    ) -> Result<usize, SampleError> {
        let height = volume.sizes()[1];
        // `reached` is sound only for inputs that are pointwise without old terrain.
        if self.fields.blend() {
            return Ok(height);
        }
        let exact = i64::from(negative_limit) + 1 - i64::from(volume.minimum()[1]);
        let exact = (exact.clamp(0, height as i64) as usize).next_multiple_of(cell_height);
        if exact == height {
            return Ok(height);
        }
        let negative = sampler.negative_from(self, limits::above(volume, exact)?)?;
        Ok((exact + negative).next_multiple_of(cell_height))
    }

    fn sample_tiles(
        &mut self,
        sampler: &dyn DensitySampler,
        output: &mut [f32],
        scratch: &mut [f32],
        coarse: DensityVolume,
        negative_limit: i32,
    ) -> Result<(), SampleError> {
        let [bx, by, bz] = coarse.minimum();
        let [w, h, _] = coarse.steps().map(|n| n as usize);
        let sy = (coarse.sizes()[1] - 1) * h;
        for z in (0..16).step_by(w) {
            for x in (0..16).step_by(w) {
                let pos = |y: usize| {
                    [
                        bx.wrapping_add(x as i32),
                        by.wrapping_add(y as i32),
                        bz.wrapping_add(z as i32),
                    ]
                };
                let mut start = 0;
                let mut sign = 0;
                // Group adjacent layers with the same disposition. Zero means
                // the entire run needs its exact bulk values.
                for y in (0..=sy).step_by(h) {
                    let next = if y == sy || (x == 0 && z == 0) {
                        0
                    } else {
                        let cell = DensityVolume::new(coarse.steps(), pos(y), [1; 3])?;
                        let range = self
                            .cell_range_query(sampler, cell)
                            .unwrap_or(Interval::NAI);
                        if range.min() > 1e-4 {
                            1
                        } else if range.max() < -1e-4 && cell.minimum()[1] > negative_limit {
                            -1
                        } else {
                            0
                        }
                    };
                    if next == sign && y != sy {
                        continue;
                    }
                    let len = y - start;
                    if len > 0 {
                        if sign == 0 {
                            let run = DensityVolume::new(
                                [w as i32, len as i32, w as i32],
                                pos(start),
                                [1; 3],
                            )?;
                            sampler.sample_volume(self, &mut scratch[..run.size()], run)?;
                        }
                        for dz in 0..w {
                            for dx in 0..w {
                                let dst =
                                    &mut output[((x + dx) * 16 + z + dz) * sy + start..][..len];
                                if sign == 0 {
                                    let src = (dx * w + dz) * len;
                                    dst.copy_from_slice(&scratch[src..src + len]);
                                } else {
                                    dst.fill(sign as f32);
                                }
                            }
                        }
                    }
                    start = y;
                    sign = next;
                }
            }
        }
        Ok(())
    }
}

/// Moves the columns of `rows` values at the start of `output` to where columns of `height`
/// values belong, and fills the rest of each with -1.
fn fill_above(output: &mut [f32], rows: usize, height: usize) {
    if rows == height {
        return;
    }
    for column in (0..output.len() / height).rev() {
        let start = column * height;
        output.copy_within(column * rows..(column + 1) * rows, start);
        output[start + rows..start + height].fill(-1.0);
    }
}

#[cfg(test)]
mod tests;
