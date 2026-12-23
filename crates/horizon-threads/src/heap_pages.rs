//! How full mimalloc's pages are and whose blocks keep them, for `horizon-ctl memory pages` in a
//! build with the `alloc-census` feature (measuring only).
//!
//! mimalloc gives a page back only once no block in it is live, so a few long-lived blocks can
//! keep a page of freed ones. The census ([`crate::heap_census`]) marks the start of each live
//! block; mimalloc writes its free list over a freed block's start, so the mark alone tells live
//! blocks from free ones and no free list is read. Another thread can give a page back while it
//! is read, which would fault: ask only when nothing generates, loads or unloads.
use crate::{
    heap_census::{self, TAGS},
    long_lived::Heap,
};
use libmimalloc_sys as mi;

/// How many pages one walk collects; the walk allocates nothing.
const WALK_CAPACITY: usize = 1 << 17;

/// The pages of one block size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SizeClass {
    /// Bytes of one block.
    pub block: usize,
    pub pages: usize,
    /// Bytes the pages have room for.
    pub reserved: usize,
    /// Bytes of the blocks handed out at least once: the part of a page that was touched.
    pub touched: usize,
    /// Bytes of the blocks mimalloc counts as in use: the live ones, and those another thread
    /// freed that the page's own thread has not taken back yet.
    pub used: usize,
    /// Bytes of the live blocks.
    pub live: usize,
}

/// What the blocks of one census tag take.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TagPages {
    pub name: &'static str,
    /// Live blocks, and their bytes with the census' headers and mimalloc's rounding.
    pub blocks: usize,
    pub used: usize,
    /// Bytes of the free blocks in the pages these blocks keep, shared among a page's live
    /// blocks alike.
    pub kept_free: f64,
}

pub struct Report {
    /// Smallest blocks first.
    pub classes: Vec<SizeClass>,
    /// The tags that keep most free memory first.
    pub tags: Vec<TagPages>,
    /// The same for each block size apart, those that take most with what they keep first.
    pub by_class: Vec<(usize, TagPages)>,
}

#[derive(Clone, Copy)]
struct Page {
    at: usize,
    reserved: usize,
    touched: usize,
    used: usize,
    block: usize,
}

unsafe extern "C" {
    fn mi_heap_main() -> *mut Heap;
    fn mi_heap_visit_blocks(
        heap: *mut Heap,
        visit_all_blocks: bool,
        visitor: mi::mi_block_visit_fun,
        arg: *mut std::ffi::c_void,
    ) -> bool;
}

unsafe extern "C" fn visit_page(
    _heap: *const mi::mi_heap_t,
    area: *const mi::mi_heap_area_t,
    _block: *mut std::ffi::c_void,
    _block_size: usize,
    arg: *mut std::ffi::c_void,
) -> bool {
    // SAFETY: mimalloc passes a live area, and `arg` is the list `report` fills.
    let (area, pages) = unsafe { (&*area, &mut *arg.cast::<Vec<Page>>()) };
    if pages.len() == pages.capacity() {
        return false;
    }
    pages.push(Page {
        at: area.blocks as usize,
        reserved: area.reserved,
        touched: area.committed,
        used: area.used,
        block: area.full_block_size,
    });
    true
}

/// Adds up `pages`, reading the tag of the live block at an address with `tag_at`.
fn add_up(pages: &[Page], tag_at: impl Fn(usize) -> Option<u32>) -> Report {
    let mut classes = std::collections::BTreeMap::<usize, SizeClass>::new();
    let mut tags = vec![TagPages::default(); TAGS];
    let mut by_class = std::collections::BTreeMap::<(usize, usize), TagPages>::new();
    let mut live = Vec::new();
    for page in pages.iter().filter(|page| page.block > 0) {
        let class = classes.entry(page.block).or_default();
        class.block = page.block;
        class.pages += 1;
        class.reserved += page.reserved;
        class.touched += page.touched;
        class.used += page.used * page.block;
        live.clear();
        live.extend(
            (0..page.touched / page.block)
                .filter_map(|i| tag_at(page.at + i * page.block))
                .map(|tag| tag as usize)
                .filter(|&tag| tag < TAGS),
        );
        class.live += live.len() * page.block;
        let free = page.touched.saturating_sub(live.len() * page.block) as f64;
        for &tag in &live {
            for row in [
                &mut tags[tag],
                by_class.entry((page.block, tag)).or_default(),
            ] {
                row.blocks += 1;
                row.used += page.block;
                row.kept_free += free / live.len() as f64;
            }
        }
    }
    let name = |slot: usize| heap_census::slot_name(slot as u32).unwrap_or("untagged");
    for (slot, tag) in tags.iter_mut().enumerate() {
        tag.name = name(slot);
    }
    let mut by_class: Vec<_> = (by_class.into_iter())
        .map(|((block, slot), row)| {
            let name = name(slot);
            (block, TagPages { name, ..row })
        })
        .collect();
    let holds = |row: &TagPages| row.used as f64 + row.kept_free;
    by_class.sort_by(|a, b| holds(&b.1).total_cmp(&holds(&a.1)));
    tags.retain(|tag| tag.blocks > 0);
    tags.sort_by(|a, b| b.kept_free.total_cmp(&a.kept_free));
    Report {
        classes: classes.into_values().collect(),
        tags,
        by_class,
    }
}

/// The pages of this process now. Only in a build whose allocator is the census, and only while
/// the other threads neither allocate nor free much (see the module).
pub fn report() -> Report {
    let mut pages: Vec<Page> = Vec::with_capacity(WALK_CAPACITY);
    // SAFETY: returns the main heap, which always exists.
    let main = unsafe { mi_heap_main() };
    for heap in std::iter::once(main).chain(crate::long_lived::heap()) {
        // SAFETY: walks a live heap's pages with a visitor that pushes within the capacity.
        unsafe {
            mi_heap_visit_blocks(heap, false, Some(visit_page), (&raw mut pages).cast());
        }
    }
    // SAFETY: `at` is the start of a block a page handed out, which is committed memory of at
    // least eight bytes while the page stays, and it stays as long as the caller keeps the rule.
    add_up(&pages, |at| unsafe {
        heap_census::live_tag(at as *const u8)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_blocks_are_shared_among_the_blocks_that_keep_their_page() {
        let page = |at, used| Page {
            at,
            reserved: 800,
            touched: 400,
            used,
            block: 100,
        };
        // One block each of slots 0 and 1 and one freed by another thread; a full page; an empty one.
        let report = add_up(
            &[page(1000, 3), page(2000, 4), page(3000, 0)],
            |at| match at {
                1000 => Some(0),
                1300 => Some(1),
                2000..=2300 => Some(1),
                _ => None,
            },
        );
        assert_eq!(
            report.classes,
            [SizeClass {
                block: 100,
                pages: 3,
                reserved: 2400,
                touched: 1200,
                used: 700,
                live: 600
            }]
        );
        let blocks: Vec<_> = report
            .tags
            .iter()
            .map(|t| (t.blocks, t.kept_free))
            .collect();
        assert_eq!(blocks.len(), 2);
        assert!(blocks.contains(&(1, 100.0)) && blocks.contains(&(5, 100.0)));
        assert_eq!(report.by_class.len(), 2);
        assert!(report.by_class.iter().all(|(block, _)| *block == 100));
    }

    #[test]
    #[cfg(not(miri))]
    fn a_blocks_mark_goes_when_it_is_freed() {
        use crate::heap_census::{CensusAllocator, live_tag};
        use std::alloc::{GlobalAlloc, Layout};
        let layout = Layout::from_size_align(240, 8).unwrap();
        // Neighbours that stay keep the page while the block is freed.
        // SAFETY: nonzero layouts, each block freed once with its own layout.
        unsafe {
            let blocks: Vec<_> = (0..8).map(|_| CensusAllocator.alloc(layout)).collect();
            assert!(blocks.iter().all(|b| live_tag(b.sub(16)).is_some()));
            CensusAllocator.dealloc(blocks[3], layout);
            assert!(live_tag(blocks[3].sub(16)).is_none());
            for i in [0, 1, 2, 4, 5, 6, 7] {
                CensusAllocator.dealloc(blocks[i], layout);
            }
        }
    }
}
