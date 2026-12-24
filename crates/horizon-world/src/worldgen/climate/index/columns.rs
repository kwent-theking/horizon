//! Lookups that share a column. In the vanilla routers every climate but depth is the same at all
//! heights of a column, so the nearest entry of each depth interval is searched once for it, and a
//! lookup only weighs those few against each other.
use super::{AXES, ClimateIndex, ClimateSearch, Parameter, SearchSpace, bounded};
use crate::worldgen::climate::TargetPoint;

/// The most depth intervals a list may have, one bit of a node's mask each. The overworld has seven.
const LAYERS: usize = 8;

/// The entries by depth interval.
#[derive(Debug, Default)]
pub(super) struct Layers {
    /// The intervals. None for a list whose columns are not searched.
    depths: Vec<Parameter>,
    /// The intervals below each node of the tree, bit by bit.
    masks: Vec<u8>,
}
impl Layers {
    /// The layers of a tree of bounded boxes. None if a box is inverted, which can be further away
    /// than the entries inside it, or if there is no tree but a single entry.
    pub(super) fn new(spaces: &[SearchSpace], links: &[(u32, u32)]) -> Self {
        if links[0].1 == 0 {
            return Self::default();
        }
        let mut depths: Vec<Parameter> = Vec::new();
        let mut masks = vec![0u8; links.len()];
        // Children come after their parent.
        for (id, &(first, count)) in links.iter().enumerate().rev() {
            if count > 0 {
                let children = first as usize..(first + count) as usize;
                masks[id] = masks[children].iter().fold(0, |all, mask| all | mask);
                continue;
            }
            let [depth, ..] = spaces[id].coordinates;
            let known = depths.iter().position(|&known| known == depth);
            let layer = known.unwrap_or(depths.len());
            let inverted = spaces[id].coordinates.iter().any(|p| p.min > p.max);
            if layer == LAYERS || inverted {
                return Self::default();
            }
            if known.is_none() {
                depths.push(depth);
            }
            masks[id] = 1 << layer;
        }
        Self { depths, masks }
    }
}

/// The nearest entry of one depth interval.
#[derive(Clone, Copy, Debug)]
struct Nearest {
    /// Its squared distance without depth.
    fitness: i64,
    leaf: u32,
    /// Counts up through a search: of two entries equally far, the tree's order has the lower first.
    met: u32,
}

/// What the lookups of a column share ([`ClimateIndex::column`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClimateColumn {
    /// The climates in [`AXES`] order. Depth, the first, is each lookup's own.
    values: [i64; 6],
    nearest: [Nearest; LAYERS],
}

impl SearchSpace {
    /// [`Self::distance_until`] without the depth.
    #[inline(always)]
    fn beside_depth_until(&self, values: &[i64; 6], limit: i64) -> i64 {
        let mut sum = self.offset;
        for (parameter, &value) in self.coordinates.iter().zip(values).skip(1) {
            if sum >= limit {
                break;
            }
            let distance = parameter.distance(value);
            sum += distance * distance;
        }
        sum
    }
}

impl<T> ClimateIndex<T> {
    /// The column of the targets that differ from `target` only in depth, or None if this list or
    /// this target has to be searched at each depth. `beside` is a column of this index near it.
    pub(crate) fn column(
        &self,
        target: TargetPoint,
        beside: Option<&ClimateColumn>,
    ) -> Option<ClimateColumn> {
        let parameters = target.parameters();
        let values = AXES.map(|axis| parameters[axis]);
        if self.layers.depths.is_empty() || !values[1..].iter().all(|&value| bounded(value)) {
            return None;
        }
        let unknown = Nearest {
            fitness: i64::MAX,
            leaf: 0,
            met: 0,
        };
        let mut nearest = [unknown; LAYERS];
        if let Some(beside) = beside {
            // The neighbour's entries bound this column's, and most boxes are further than that.
            // One more than their distance, so that the search meets them again, in its order.
            for (nearest, other) in nearest[..self.layers.depths.len()]
                .iter_mut()
                .zip(&beside.nearest)
            {
                let space = &self.spaces[other.leaf as usize];
                nearest.fitness = space.beside_depth_until(&values, i64::MAX) + 1;
            }
        }
        self.search_column(0, &values, &mut nearest, &mut 0);
        Some(ClimateColumn { values, nearest })
    }

    /// `search_bounded` for every depth interval at once, without the depth.
    fn search_column(
        &self,
        id: usize,
        values: &[i64; 6],
        nearest: &mut [Nearest; LAYERS],
        met: &mut u32,
    ) {
        let (first, count) = self.links[id];
        let children = first as usize..(first + count) as usize;
        for (child, space) in children.clone().zip(&self.spaces[children]) {
            let mask = self.layers.masks[child];
            let mut limit = 0;
            let mut left = mask;
            while left != 0 {
                limit = limit.max(nearest[left.trailing_zeros() as usize].fitness);
                left &= left - 1;
            }
            let fitness = space.beside_depth_until(values, limit);
            if fitness >= limit {
                continue;
            }
            if self.links[child].1 > 0 {
                self.search_column(child, values, nearest, met);
                continue;
            }
            *met += 1;
            nearest[mask.trailing_zeros() as usize] = Nearest {
                fitness,
                leaf: child as u32,
                met: *met,
            };
        }
    }
}

impl<'a, T> ClimateSearch<'a, T> {
    pub(crate) fn index(&self) -> &'a ClimateIndex<T> {
        self.index
    }

    /// [`Self::find`] for `column`, one of this search's index, at a bounded `depth`.
    pub(crate) fn find_in_column(&mut self, column: &ClimateColumn, depth: i64) -> &'a T {
        let index = self.index;
        let mut best = Nearest {
            fitness: i64::MAX,
            leaf: 0,
            met: 0,
        };
        for (interval, nearest) in index.layers.depths.iter().zip(&column.nearest) {
            let distance = interval.distance(depth);
            let fitness = nearest.fitness + distance * distance;
            if (fitness, nearest.met) < (best.fitness, best.met) {
                best = Nearest {
                    fitness,
                    ..*nearest
                };
            }
        }
        let mut result = best.leaf as usize;
        if let Some(last) = self.last
            && last != result
        {
            let mut values = column.values;
            values[0] = depth;
            // Only a strictly nearer entry replaces the previous result.
            if index.spaces[last].distance(&values) == best.fitness {
                result = last;
            }
        }
        self.last = Some(result);
        index.value(result)
    }
}

#[cfg(test)]
mod tests {
    use super::super::ParameterPoint;
    use super::super::tests::{Rng, vanilla_list};
    use super::*;

    /// Chunks of 4x4 columns looked up in a biome fill's order, by column and one by one. Returns
    /// how many lookups kept the previous result although a search alone would have found another.
    fn compare(entries: &[(ParameterPoint, usize)], branching: usize, span: i64) -> usize {
        const HEIGHTS: i64 = 24;
        let index = ClimateIndex::with_branching(entries.to_vec(), branching).unwrap();
        assert!(!index.layers.depths.is_empty());
        let mut rng = Rng(span as u64);
        let mut kept = 0;
        for _ in 0..60 {
            let mut values = [0i64; 6];
            for (axis, value) in values.iter_mut().enumerate() {
                *value = match rng.below(3) {
                    0 => rng.range(-span, span),
                    // On an edge two boxes are often equally far.
                    _ => entries[rng.below(entries.len())].0.coordinates[axis].min,
                };
            }
            let step = span / [400, 60, 9][rng.below(3)];
            let targets: Vec<TargetPoint> = (0..16)
                .map(|_| {
                    let [t, h, c, e, d, w] = values.map(|v| v + step * rng.range(-1, 1));
                    TargetPoint {
                        temperature: t,
                        humidity: h,
                        continentalness: c,
                        erosion: e,
                        depth: d,
                        weirdness: w,
                    }
                })
                .collect();
            let mut columns: Vec<ClimateColumn> = Vec::new();
            for target in &targets {
                columns.push(index.column(*target, columns.last()).unwrap());
            }
            let (mut by_column, mut one_by_one) = (index.searcher(), index.searcher());
            for y in 0..HEIGHTS {
                for (column, target) in columns.iter().zip(&targets) {
                    let depth = target.depth + (y - HEIGHTS / 2) * span / 40;
                    let target = TargetPoint { depth, ..*target };
                    let expected = *one_by_one.find(target).unwrap();
                    let found = *by_column.find_in_column(column, depth);
                    assert_eq!(found, expected, "{target:?}");
                    kept += usize::from(*index.searcher().find(target).unwrap() != expected);
                }
            }
        }
        kept
    }

    #[test]
    fn a_columns_lookups_match_single_ones() {
        let mut rng = Rng(26);
        let mut kept = 0;
        for case in 0..12 {
            let layers = 1 + case % LAYERS;
            // A small grid makes many boxes equally far, within an interval and across them.
            let entries: Vec<_> = (0..[30, 200, 900][case % 3])
                .map(|id| {
                    let mut coordinates = std::array::from_fn(|_| {
                        let (a, b) = (rng.range(-6, 6) * 100, rng.range(-6, 6) * 100);
                        Parameter::new(a.min(b), a.max(b))
                    });
                    let layer = (id % layers) as i64 * 150;
                    coordinates[4] = Parameter::new(layer, layer + 50 * (id % layers % 3) as i64);
                    let offset = rng.range(0, 1) * 100;
                    (
                        ParameterPoint {
                            coordinates,
                            offset,
                        },
                        id,
                    )
                })
                .collect();
            kept += compare(&entries, 2 + case % 18, 800);
        }
        assert!(kept > 0);
    }

    #[test]
    fn a_columns_lookups_match_single_ones_on_the_vanilla_lists() {
        for name in ["overworld", "nether"] {
            if let Some(entries) = vanilla_list(name) {
                compare(&entries, 19, 12_000);
            }
        }
    }

    #[test]
    fn lists_and_targets_without_columns() {
        let point = |depth: i64, min: i64, max: i64| ParameterPoint {
            coordinates: std::array::from_fn(|axis| {
                if axis == 4 {
                    Parameter::new(depth, depth)
                } else {
                    Parameter::new(min, max)
                }
            }),
            offset: 0,
        };
        let list = |depths: i64, inverted: bool| {
            let mut entries: Vec<_> = (0..90)
                .map(|id| (point(id % depths, id, id + 10), id))
                .collect();
            if inverted {
                entries[3].0 = point(0, 10, 0);
            }
            ClimateIndex::with_branching(entries, 6).unwrap()
        };
        let target = |weirdness: i64| TargetPoint {
            temperature: 0,
            humidity: 0,
            continentalness: 0,
            erosion: 0,
            depth: 0,
            weirdness,
        };
        let layers = LAYERS as i64;
        assert!(list(layers, false).column(target(0), None).is_some());
        assert!(list(layers, false).column(target(1 << 29), None).is_none());
        assert!(list(layers + 1, false).column(target(0), None).is_none());
        assert!(list(layers, true).column(target(0), None).is_none());
    }
}
