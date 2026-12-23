//! The blocks of a loaded structure template, kept small: every template a world has used stays
//! loaded, and they hold hundreds of thousands of blocks between them.
use super::template::BlockInfo;
use crate::registry::BlockStateId;
use horizon_core::nbt::Compound;

const X_BITS: u32 = 10;
const Y_BITS: u32 = 12;
const Z_BITS: u32 = 10;

/// A block of a template.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TemplateBlock<'a> {
    pub pos: [i32; 3],
    pub state: BlockStateId,
    pub nbt: Option<&'a Compound>,
}
impl TemplateBlock<'_> {
    pub fn to_info(self) -> BlockInfo {
        BlockInfo {
            pos: self.pos,
            state: self.state,
            nbt: self.nbt.cloned().map(Box::new),
        }
    }
}

#[derive(Default)]
pub struct TemplateBlocks {
    /// Position and state. The position's coordinates share the first number, or it is an index
    /// into `far` when that has any.
    blocks: Box<[(u32, BlockStateId)]>,
    /// The positions, when one of them does not fit [`packed`].
    far: Box<[[i32; 3]]>,
    /// The block entities' data by the index of their block, in ascending order.
    nbt: Box<[(u32, Compound)]>,
}

/// `pos` in 32 bits, or None when a coordinate is negative or too large.
fn packed([x, y, z]: [i32; 3]) -> Option<u32> {
    let part = |v: i32, bits: u32| u32::try_from(v).ok().filter(|v| v >> bits == 0);
    Some(part(x, X_BITS)? | part(y, Y_BITS)? << X_BITS | part(z, Z_BITS)? << (X_BITS + Y_BITS))
}
fn unpacked(pos: u32) -> [i32; 3] {
    [
        pos & ((1 << X_BITS) - 1),
        pos >> X_BITS & ((1 << Y_BITS) - 1),
        pos >> (X_BITS + Y_BITS),
    ]
    .map(|v| v as i32)
}

impl TemplateBlocks {
    pub fn new(blocks: Vec<BlockInfo>) -> Self {
        let near: Option<Vec<u32>> = blocks.iter().map(|b| packed(b.pos)).collect();
        let far = match &near {
            Some(_) => Box::default(),
            None => blocks.iter().map(|b| b.pos).collect(),
        };
        let packed = (blocks.iter().enumerate())
            .map(|(i, b)| (near.as_ref().map_or(i as u32, |near| near[i]), b.state))
            .collect();
        let nbt: Vec<_> = (blocks.into_iter().enumerate())
            .filter_map(|(i, b)| Some((i as u32, *b.nbt?)))
            .collect();
        Self {
            blocks: packed,
            far,
            nbt: nbt.into(),
        }
    }
    pub fn len(&self) -> usize {
        self.blocks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = TemplateBlock<'_>> {
        let mut nbt = self.nbt.iter().peekable();
        (self.blocks.iter().enumerate()).map(move |(i, &(pos, state))| TemplateBlock {
            pos: if self.far.is_empty() {
                unpacked(pos)
            } else {
                self.far[i]
            },
            state,
            nbt: nbt.next_if(|(at, _)| *at == i as u32).map(|(_, nbt)| nbt),
        })
    }
}
impl std::fmt::Debug for TemplateBlocks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(pos: [i32; 3], state: u32, nbt: bool) -> BlockInfo {
        BlockInfo {
            pos,
            state: BlockStateId(state),
            nbt: nbt.then(|| {
                let mut data = Compound::new();
                data.insert("at".into(), horizon_core::nbt::Tag::Int(state as i32));
                Box::new(data)
            }),
        }
    }

    #[test]
    fn blocks_come_back_as_they_were_and_take_eight_bytes() {
        let near = vec![
            info([0, 0, 0], 7, false),
            info([1023, 4095, 1023], 40_000, true),
            info([3, 2, 1], 0, false),
            info([5, 0, 9], u32::MAX, true),
        ];
        // One position out of range and none is packed.
        for odd in [
            None,
            Some([-1, 0, 0]),
            Some([0, 4096, 0]),
            Some([1024, 0, i32::MIN]),
        ] {
            let mut blocks = near.clone();
            blocks.extend(odd.map(|pos| info(pos, 1, true)));
            let kept = TemplateBlocks::new(blocks.clone());
            assert_eq!(kept.far.is_empty(), odd.is_none());
            assert_eq!(kept.len(), blocks.len());
            let read: Vec<_> = kept.iter().map(TemplateBlock::to_info).collect();
            assert_eq!(read, blocks);
        }
        assert_eq!(std::mem::size_of::<(u32, BlockStateId)>(), 8);
    }
}
