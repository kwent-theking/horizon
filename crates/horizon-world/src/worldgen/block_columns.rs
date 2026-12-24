//! The blocks of a chunk, column by column, while its terrain is built.
use super::terrain::{TerrainBlockStates, TerrainChunk, TerrainError};
use crate::registry::BlockStateId;
use std::cell::RefCell;

thread_local! {
    /// The buffers of the last chunk's columns.
    static SPARE: RefCell<BlockColumns> = RefCell::new(BlockColumns::default());
}

pub(super) fn release_scratch() {
    let _ = SPARE.try_with(RefCell::take);
}

/// The blocks of a chunk that held only air: one byte each, and those of a column in a row. A
/// section packs one row of blocks along X after another, where a run of a column costs a write
/// for each of its blocks; here it costs one fill.
#[derive(Default)]
pub(super) struct BlockColumns {
    min_y: i32,
    height: usize,
    /// Each block's place in `states`, X outermost and Y innermost.
    cells: Vec<u8>,
    /// The air, then every state written so far.
    states: Vec<BlockStateId>,
    /// The places of the states each section has had: by bit, and in the order of their first
    /// writes, which a palette keeps.
    placed: Vec<(u64, Vec<u8>)>,
}

impl BlockColumns {
    fn of_air(air: BlockStateId, min_y: i32, height: usize) -> Self {
        let mut columns = SPARE.take();
        columns.min_y = min_y;
        columns.height = height;
        columns.cells.clear();
        columns.cells.resize(256 * height, 0);
        columns.states.clear();
        columns.states.push(air);
        columns
            .placed
            .resize_with(height.div_ceil(16), Default::default);
        for (known, order) in &mut columns.placed {
            *known = 1;
            order.clear();
            order.push(0);
        }
        columns
    }

    /// The first of the cells of a column.
    fn column(&self, x: usize, z: usize) -> usize {
        (x * 16 + z) * self.height
    }

    /// The row of `y`, if the chunk has it.
    fn row(&self, y: i32) -> Option<usize> {
        let row = usize::try_from(y.checked_sub(self.min_y)?).ok()?;
        (row < self.height).then_some(row)
    }

    fn block(&self, [x, y, z]: [i32; 3]) -> Option<BlockStateId> {
        let column = self.column(x as usize & 15, z as usize & 15);
        let cell = self.cells[column + self.row(y)?];
        Some(self.states[usize::from(cell)])
    }

    /// The place of `state` in `states`; `None` for a new one without room left.
    fn place(&mut self, state: BlockStateId) -> Option<usize> {
        let known = self.states.iter().position(|&known| known == state);
        if known.is_some() || self.states.len() == u64::BITS as usize {
            return known;
        }
        self.states.push(state);
        Some(self.states.len() - 1)
    }

    /// Writes `len` blocks from `y` down; nothing, and returns `None`, without room for another
    /// state or if a block lies outside the chunk.
    fn fill(&mut self, [x, y, z]: [i32; 3], len: i32, state: BlockStateId) -> Option<()> {
        let (top, bottom) = (self.row(y)?, self.row(y - (len - 1))?);
        let place = self.place(state)?;
        let column = self.column(x as usize & 15, z as usize & 15);
        self.cells[column + bottom..=column + top].fill(place as u8);
        for (known, order) in &mut self.placed[bottom / 16..=top / 16] {
            if *known >> place & 1 == 0 {
                *known |= 1 << place;
                order.push(place as u8);
            }
        }
        Some(())
    }

    /// Writes the places in [`Self::states`] of a section's blocks to `cells`, in the order of a
    /// section, and returns all places it has had; `None` for a section that is still air.
    pub(super) fn section(&self, index: usize, cells: &mut [u8; 4096]) -> Option<&[u8]> {
        let (_, places) = &self.placed[index];
        if places.len() == 1 {
            return None;
        }
        for z in 0..16 {
            let columns: [&[u8]; 16] =
                std::array::from_fn(|x| &self.cells[self.column(x, z) + index * 16..][..16]);
            for y in 0..16 {
                let row = &mut cells[y << 8 | z << 4..][..16];
                for (cell, column) in row.iter_mut().zip(columns) {
                    *cell = column[y];
                }
            }
        }
        Some(places)
    }

    pub(super) fn states(&self) -> &[BlockStateId] {
        &self.states
    }
}

/// Where the blocks of a chunk's terrain go: into columns while there are any, else to the chunk.
pub(super) struct BlockWriter<'a, 'r, B: TerrainBlockStates> {
    pub chunk: &'a mut TerrainChunk<'r, B>,
    columns: Option<BlockColumns>,
}

impl<'a, 'r, B: TerrainBlockStates> BlockWriter<'a, 'r, B> {
    /// `fresh`: the chunk holds nothing but its default air.
    pub fn new(chunk: &'a mut TerrainChunk<'r, B>, fresh: bool) -> Self {
        let columns = fresh.then(|| {
            BlockColumns::of_air(chunk.air_state(), chunk.min_y(), chunk.height() as usize)
        });
        Self { chunk, columns }
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> BlockStateId {
        let columns = self.columns.as_ref();
        columns
            .and_then(|columns| columns.block([x, y, z]))
            .unwrap_or_else(|| self.chunk.block(x, y, z))
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, state: BlockStateId) -> Result<(), TerrainError> {
        if self.fill_columns([x, y, z], 1, state)? {
            return Ok(());
        }
        self.chunk.set_block_raw(x, y, z, state).map(drop)
    }

    /// Replaces `len` blocks of the default air from `y` down by a state that is not air.
    pub fn fill(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        len: i32,
        state: BlockStateId,
    ) -> Result<(), TerrainError> {
        if self.fill_columns([x, y, z], len, state)? {
            return Ok(());
        }
        self.chunk.fill_solid_run(x, y, z, len, state).map(drop)
    }

    fn fill_columns(
        &mut self,
        top: [i32; 3],
        len: i32,
        state: BlockStateId,
    ) -> Result<bool, TerrainError> {
        let Some(columns) = &mut self.columns else {
            return Ok(false);
        };
        if columns.fill(top, len, state).is_some() {
            return Ok(true);
        }
        self.finish()?;
        Ok(false)
    }

    /// Moves the columns to the chunk; blocks written later go straight to it.
    pub fn finish(&mut self) -> Result<(), TerrainError> {
        if let Some(columns) = self.columns.take() {
            self.chunk.set_columns(&columns)?;
            SPARE.set(columns);
        }
        Ok(())
    }
}
