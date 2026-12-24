//! Fluid cells kept from one chunk's aquifer to the next.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Bits of a cell's x, y and z that choose its entry: 256 chunks along x, the
/// widest strip pregeneration sweeps from north to south, by 8 along z and 192
/// blocks of height.
const INDEX_BITS: [u32; 3] = [8, 4, 3];
/// Bits of the coordinates an entry holds: enough for the world border and
/// any dimension's height.
const COORDINATE_BITS: [u32; 3] = [22, 10, 22];
/// Set in the entry of a known cell, above its level and `LAVA`.
const KNOWN: u64 = 1 << 17;
const LAVA: u64 = 1 << 16;

/// The fluid levels of aquifer cells, for neighbouring chunks' aquifers: each
/// reads the cells around its blocks, most of them its neighbours' as well.
///
/// Direct-mapped and of a fixed 256 KiB: a cell replaces the one that had its
/// entry. An entry is one word holding its cell and level, so a reader sees a
/// whole entry or another cell's, never a mix, without a lock.
pub(super) struct FluidCells {
    entries: Box<[AtomicU64]>,
}
impl Default for FluidCells {
    fn default() -> Self {
        Self {
            entries: (0..1usize << INDEX_BITS.iter().sum::<u32>())
                .map(|_| AtomicU64::new(0))
                .collect(),
        }
    }
}
impl FluidCells {
    /// The entry of `cell` and the bits it holds above a level, or `None` for
    /// a cell too far out to be told from others.
    fn locate(&self, cell: [i32; 3]) -> Option<(&AtomicU64, u64)> {
        let (mut index, mut tag) = (0, 0);
        for ((value, bits), index_bits) in cell.into_iter().zip(COORDINATE_BITS).zip(INDEX_BITS) {
            let limit = 1 << (bits - 1);
            if !(-limit..limit).contains(&value) {
                return None;
            }
            let value = u64::from(value as u32) & ((1 << bits) - 1);
            index = (index << index_bits) | (value & ((1 << index_bits) - 1));
            tag = (tag << (bits - index_bits)) | (value >> index_bits);
        }
        Some((&self.entries[index as usize], (tag << 18) | KNOWN))
    }
    /// The level of `cell`, and whether its fluid is lava.
    pub(super) fn get(&self, cell: [i32; 3]) -> Option<(i32, bool)> {
        let (entry, tag) = self.locate(cell)?;
        // Another cell's entry, or none, differs above the level.
        let found = entry.load(Relaxed) ^ tag;
        (found < KNOWN).then(|| (i32::from(found as u16 as i16), found & LAVA != 0))
    }
    pub(super) fn insert(&self, cell: [i32; 3], level: i32, lava: bool) {
        if let Some((entry, tag)) = self.locate(cell)
            && let Ok(level) = i16::try_from(level)
        {
            let fluid = if lava { LAVA } else { 0 };
            entry.store(tag | fluid | u64::from(level as u16), Relaxed);
        }
    }
    pub(super) fn clear(&self) {
        for entry in &self.entries {
            entry.store(0, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_read_back_for_its_own_cell_only() {
        let cells = FluidCells::default();
        let (far, high) = ((1 << 21) - 1, (1 << 9) - 1);
        for cell in [
            [0, 0, 0],
            [-1, -1, -1],
            [5, -6, -7],
            [far, high, -far - 1],
            [-far - 1, -high - 1, far],
        ] {
            assert_eq!(cells.get(cell), None);
            for level in [-32_768, -32_512, -54, -1, 0, 63, 32_767] {
                for lava in [false, true] {
                    cells.insert(cell, level, lava);
                    assert_eq!(cells.get(cell), Some((level, lava)), "{cell:?}");
                }
            }
            // The cells that share its entry.
            let [x, y, z] = cell;
            for other in [[x ^ 256, y, z], [x, y ^ 16, z], [x, y, z ^ 8]] {
                assert_eq!(cells.get(other), None, "{cell:?} {other:?}");
            }
        }
        cells.insert([256, 0, 0], 9, false);
        assert_eq!(cells.get([0, 0, 0]), None);
        assert_eq!(cells.get([256, 0, 0]), Some((9, false)));
        cells.clear();
        assert_eq!(cells.get([256, 0, 0]), None);
    }

    #[test]
    fn levels_and_cells_that_do_not_fit_are_not_kept() {
        let cells = FluidCells::default();
        for level in [i32::MIN, -32_769, 32_768, i32::MAX] {
            cells.insert([0; 3], level, false);
            assert_eq!(cells.get([0; 3]), None, "{level}");
        }
        for cell in [
            [1 << 21, 0, 0],
            [0, 1 << 9, 0],
            [0, -(1 << 9) - 1, 0],
            [0, 0, i32::MIN],
        ] {
            cells.insert(cell, 5, true);
            assert_eq!(cells.get(cell), None, "{cell:?}");
        }
    }
}
