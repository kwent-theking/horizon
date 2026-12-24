//! Limits of density values that hold without sampling noise at every height, and the rows of a
//! chunk they prove to be air or to hold no positive value.
use super::*;
use std::ops::Range;

/// An upper limit below this is negative by more than any rounding.
pub(super) const NEGATIVE: f32 = -1e-4;

/// A lower and an upper limit of each value of a volume.
#[derive(Clone, Debug)]
pub struct Limits {
    pub lower: Vec<f32>,
    pub upper: Vec<f32>,
}

impl Limits {
    /// The same limits for each of `size` values.
    pub(super) fn uniform(lower: f32, upper: f32, size: usize) -> Self {
        let mut limits = Self {
            lower: vec![lower; size],
            upper: vec![upper; size],
        };
        if lower.is_nan() || upper.is_nan() {
            limits.keep(|_| false);
        }
        limits
    }

    /// The values `sampler` writes, as their own limits.
    pub(super) fn sampled(
        sampler: &dyn DensitySampler,
        context: &mut SamplerContext,
        volume: DensityVolume,
    ) -> Result<Self, SampleError> {
        let mut values = vec![0.0; volume.size()];
        sampler.sample_volume(context, &mut values, volume)?;
        let or = |unknown: f32| {
            let known = |&value: &f32| if value.is_nan() { unknown } else { value };
            values.iter().map(known).collect()
        };
        Ok(Self {
            lower: or(f32::NEG_INFINITY),
            upper: or(f32::INFINITY),
        })
    }

    /// Nothing is known of the values that `keep` rejects.
    pub(super) fn keep(&mut self, keep: impl Fn(usize) -> bool) {
        for (index, (lower, upper)) in self.lower.iter_mut().zip(&mut self.upper).enumerate() {
            if !keep(index) {
                (*lower, *upper) = (f32::NEG_INFINITY, f32::INFINITY);
            }
        }
    }

    /// The limits of a product: rounding keeps the order of the four products of the limits.
    pub(super) fn multiply(&mut self, right: &Self) {
        let left = self.lower.iter_mut().zip(&mut self.upper);
        let right = right.lower.iter().zip(&right.upper);
        for ((lower, upper), (&right_lower, &right_upper)) in left.zip(right) {
            let products = [
                *lower * right_lower,
                *lower * right_upper,
                *upper * right_lower,
                *upper * right_upper,
            ];
            (*lower, *upper) = if products.iter().all(|product| product.is_finite()) {
                products[1..]
                    .iter()
                    .fold((products[0], products[0]), |(low, high), &product| {
                        (low.min(product), high.max(product))
                    })
            } else {
                (f32::NEG_INFINITY, f32::INFINITY)
            };
        }
    }
}

impl SamplerContext {
    /// The rows of `volume` where `sampler` can be positive, from the lowest layer of
    /// interpolation cells that can hold such a value to the highest: every row where nothing is
    /// known. Sampled without the other rows they get the same bits.
    pub fn positive_rows(
        &mut self,
        sampler: &dyn DensitySampler,
        volume: DensityVolume,
    ) -> Range<usize> {
        let rows = volume.sizes()[1];
        for cell in [[4, 8, 4], [8, 4, 8]] {
            let Some(lattice) = corners(volume, cell) else {
                continue;
            };
            // A sampler that fails here fails, or not, when the volume is sampled.
            let answer = sampler.layer_ranges(self, lattice);
            if cell == [4, 8, 4] {
                eprintln!("RANGES {:?} {answer:?}", volume.minimum());
            }
            let Ok(Some(ranges)) = answer else {
                continue;
            };
            let can_be_positive = |range: &Interval| range.is_nai() || range.max() >= NEGATIVE;
            let first = ranges.iter().position(can_be_positive);
            let last = ranges.iter().rposition(can_be_positive);
            let height = cell[1] as usize;
            return match (first, last) {
                (Some(first), Some(last)) => first * height..rows.min((last + 1) * height),
                _ => 0..0,
            };
        }
        0..rows
    }
}

/// The corners of the cells that `volume` is made of, if it is: only the top layer may be cut
/// short.
fn corners(volume: DensityVolume, cell: [i32; 3]) -> Option<DensityVolume> {
    let steps = cell.map(|size| size as usize);
    let [size_x, rows, size_z] = volume.sizes();
    let whole = volume.steps() == [1; 3]
        && (0..3).all(|axis| volume.minimum()[axis].rem_euclid(cell[axis]) == 0)
        && size_x.is_multiple_of(steps[0])
        && size_z.is_multiple_of(steps[2]);
    if !whole {
        return None;
    }
    let cells = [
        size_x / steps[0],
        rows.div_ceil(steps[1]),
        size_z / steps[2],
    ];
    DensityVolume::new(cells.map(|count| count as i32 + 1), volume.minimum(), cell).ok()
}

/// [`DensitySampler::layer_ranges`] of a sampler that knows the limits of any blocks.
pub(super) fn layer_by_layer(
    sampler: &dyn DensitySampler,
    context: &SamplerContext,
    lattice: DensityVolume,
) -> Result<Option<Vec<Interval>>, SampleError> {
    let [size_x, levels, size_z] = lattice.sizes().map(|size| size as i32);
    let [step_x, step_y, step_z] = lattice.steps();
    let [x, _, z] = lattice.minimum();
    (0..levels as usize - 1)
        .map(|layer| {
            let blocks = DensityVolume::new(
                [(size_x - 1) * step_x, step_y, (size_z - 1) * step_z],
                [x, lattice.coordinate(1, layer), z],
                [1; 3],
            )?;
            Ok(sampler.cell_range(context, blocks, &mut CellRangeMemo::default()))
        })
        .collect()
}

/// The corners of some of the layers of cells whose corners `lattice` holds.
pub(super) fn layers(
    lattice: DensityVolume,
    layers: Range<usize>,
) -> Result<DensityVolume, DensityError> {
    let [size_x, _, size_z] = lattice.sizes();
    let [x, _, z] = lattice.minimum();
    DensityVolume::new(
        [size_x as i32, layers.len() as i32 + 1, size_z as i32],
        [x, lattice.coordinate(1, layers.start), z],
        lattice.steps(),
    )
}

/// Which layers of `lattice` those of `part` are, if they are.
pub(super) fn layers_within(lattice: DensityVolume, part: DensityVolume) -> Option<Range<usize>> {
    let first = part.minimum()[1].checked_sub(lattice.minimum()[1])? / lattice.steps()[1];
    let range = usize::try_from(first).ok()?..first as usize + part.sizes()[1] - 1;
    (range.end < lattice.sizes()[1] && layers(lattice, range.clone()) == Ok(part)).then_some(range)
}

/// `volume` without its lowest `rows`, of which it has more.
pub(super) fn above(volume: DensityVolume, rows: usize) -> Result<DensityVolume, DensityError> {
    let [size_x, size_y, size_z] = volume.sizes();
    let [x, _, z] = volume.minimum();
    DensityVolume::new(
        [size_x as i32, (size_y - rows) as i32, size_z as i32],
        [x, volume.coordinate(1, rows), z],
        volume.steps(),
    )
}
