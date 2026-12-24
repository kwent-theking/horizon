//! Limits of density values that hold without sampling noise at every height, and the rows of a
//! chunk they prove to be air.
use super::*;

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
