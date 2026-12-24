//! Preliminary surface levels kept from one chunk's aquifer to the next.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// 256 chunks along x, the widest strip pregeneration sweeps from north to
/// south, by 16 along z: a row still finds what the rows before it asked for.
const X_BITS: u32 = 10;
const Z_BITS: u32 = 6;
/// Bits of a quart coordinate an entry holds: enough for the world border.
const COORDINATE_BITS: u32 = 24;

/// Surface levels at single quart columns, for neighbouring chunks' aquifers:
/// each reads the columns up to 16 blocks around its chunk, and its fluid
/// cells look up to 48 blocks around themselves, mostly at the same columns.
///
/// Direct-mapped and of a fixed 512 KiB: a column replaces the one that had
/// its entry. An entry is one word holding its column and level, so a reader
/// sees a whole entry or another column's, never a mix, without a lock.
pub struct SurfaceLevels {
    entries: Box<[AtomicU64]>,
}
impl Default for SurfaceLevels {
    fn default() -> Self {
        Self {
            entries: (0..1usize << (X_BITS + Z_BITS))
                .map(|_| AtomicU64::new(0))
                .collect(),
        }
    }
}
impl SurfaceLevels {
    /// The entry of quart column `[x, z]` and the word it holds without a
    /// level, or `None` for a column too far out to be told from others.
    fn locate(&self, [x, z]: [i32; 2]) -> Option<(&AtomicU64, u64)> {
        let limit = 1 << (COORDINATE_BITS - 1);
        if !(-limit..limit).contains(&x) || !(-limit..limit).contains(&z) {
            return None;
        }
        let low = |value: i32, bits: u32| u64::from(value as u32) & ((1 << bits) - 1);
        let index = (low(x, X_BITS) << Z_BITS) | low(z, Z_BITS);
        let tag = (low(x, COORDINATE_BITS) << COORDINATE_BITS) | low(z, COORDINATE_BITS);
        Some((&self.entries[index as usize], tag << 16))
    }
    pub(super) fn get(&self, column: [i32; 2]) -> Option<i32> {
        let (entry, tag) = self.locate(column)?;
        let level = entry.load(Relaxed) ^ tag;
        // Another column's entry differs above the level; 0 is an empty one.
        (1..1 << 16)
            .contains(&level)
            .then(|| level as i32 + i32::from(i16::MIN))
    }
    pub(super) fn insert(&self, column: [i32; 2], level: i32) {
        let stored = i64::from(level) - i64::from(i16::MIN);
        if let Some((entry, tag)) = self.locate(column)
            && (1..1 << 16).contains(&stored)
        {
            entry.store(tag | stored as u64, Relaxed);
        }
    }
    /// The levels of 4x4 columns from `corner`, z innermost, once all are known.
    pub(super) fn tile(&self, corner: [i32; 2]) -> Option<[i32; 16]> {
        let mut levels = [0; 16];
        for (i, level) in levels.iter_mut().enumerate() {
            *level = self.get(Self::in_tile(corner, i))?;
        }
        Some(levels)
    }
    pub(super) fn insert_tile(&self, corner: [i32; 2], levels: &[i32; 16]) {
        for (i, &level) in levels.iter().enumerate() {
            self.insert(Self::in_tile(corner, i), level);
        }
    }
    fn in_tile([x, z]: [i32; 2], i: usize) -> [i32; 2] {
        [x.wrapping_add(i as i32 / 4), z.wrapping_add(i as i32 % 4)]
    }
    pub fn clear(&self) {
        for entry in &self.entries {
            entry.store(0, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_read_back_for_its_own_column_only() {
        let levels = SurfaceLevels::default();
        let far = (1 << 23) - 1;
        let columns = [[0, 0], [-1, -1], [5, -7], [far, -far - 1], [-far - 1, far]];
        for column in columns {
            assert_eq!(levels.get(column), None);
            for level in [-32_767, -64, -1, 0, 1, 319, 32_767] {
                levels.insert(column, level);
                assert_eq!(levels.get(column), Some(level), "{column:?}");
            }
            // The columns that share its entry.
            let [x, z] = column;
            for other in [[x ^ 1024, z], [x, z ^ 64], [x ^ 4096, z ^ 1024]] {
                assert_eq!(levels.get(other), None, "{column:?} {other:?}");
            }
        }
        levels.insert([1024, 0], 9);
        assert_eq!((levels.get([0, 0]), levels.get([1024, 0])), (None, Some(9)));
        levels.clear();
        assert_eq!(levels.get([1024, 0]), None);
    }

    #[test]
    fn a_tile_is_known_once_all_its_columns_are() {
        let levels = SurfaceLevels::default();
        let tile = std::array::from_fn(|i| i as i32 * 3 - 20);
        for (i, &level) in tile.iter().enumerate() {
            assert_eq!(levels.tile([-8, 4]), None);
            levels.insert([-8 + i as i32 / 4, 4 + i as i32 % 4], level);
        }
        assert_eq!(levels.tile([-8, 4]), Some(tile));
        levels.insert_tile([0, -4], &tile);
        assert_eq!(levels.tile([0, -4]), Some(tile));
        assert_eq!(levels.get([2, -1]), Some(tile[11]));
        assert_eq!(levels.tile([0, 0]), None);
    }

    #[test]
    fn levels_and_columns_that_do_not_fit_are_not_kept() {
        let levels = SurfaceLevels::default();
        for level in [i32::MIN, -32_769, -32_768, 32_768, i32::MAX] {
            levels.insert([0, 0], level);
            assert_eq!(levels.get([0, 0]), None, "{level}");
        }
        for column in [[1 << 23, 0], [0, -(1 << 23) - 1], [i32::MIN, i32::MAX]] {
            levels.insert(column, 5);
            assert_eq!(levels.get(column), None, "{column:?}");
        }
    }
}
