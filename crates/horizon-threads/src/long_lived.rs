//! A heap of its own for what is loaded once, on whichever worker needs it first, and then kept.
//!
//! mimalloc gives a page back only once no block in it is live. A structure template or a decoded
//! feature loaded in the middle of world generation lands among the generation's own short-lived
//! blocks and keeps their pages for the rest of the session: a finished pregeneration held over
//! 80 MB of free blocks beside 30 MB of such tables. While a [`LongLived`] guard lives, the
//! thread's allocations come from the second heap, whose pages the short-lived blocks never share.
use libmimalloc_sys as mi;
use std::{
    alloc::{GlobalAlloc, Layout},
    cell::Cell,
    ffi::c_void,
    marker::PhantomData,
    ptr::null_mut,
    sync::OnceLock,
};

/// mimalloc's `mi_heap_t`, opaque here: any thread may allocate from it.
#[repr(C)]
pub(crate) struct Heap {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn mi_heap_new() -> *mut Heap;
    fn mi_heap_malloc_aligned(heap: *mut Heap, size: usize, align: usize) -> *mut c_void;
    fn mi_heap_zalloc_aligned(heap: *mut Heap, size: usize, align: usize) -> *mut c_void;
    fn mi_heap_realloc_aligned(
        heap: *mut Heap,
        block: *mut c_void,
        size: usize,
        align: usize,
    ) -> *mut c_void;
}

struct Shared(*mut Heap);
// SAFETY: mimalloc's heaps are made to be shared between threads.
unsafe impl Send for Shared {}
// SAFETY: as above; the pointer never changes and the heap is never deleted.
unsafe impl Sync for Shared {}
static HEAP: OnceLock<Shared> = OnceLock::new();

thread_local! {
    /// The heap this thread allocates from; null: mimalloc's own choice.
    static CURRENT: Cell<*mut Heap> = const { Cell::new(null_mut()) };
}

/// The second heap, if a guard has made it.
pub(crate) fn heap() -> Option<*mut Heap> {
    HEAP.get().map(|heap| heap.0).filter(|heap| !heap.is_null())
}

/// While it lives, the calling thread allocates from the long-lived heap.
#[must_use]
pub struct LongLived {
    before: *mut Heap,
    _tag: Option<crate::heap_census::Tag>,
    _this_thread: PhantomData<*const ()>,
}

/// Allocate what is kept for the session from its own heap, under census tag `name`, until the
/// guard is dropped.
pub fn long_lived(name: &'static str) -> LongLived {
    let heap = if cfg!(miri) {
        null_mut()
    } else {
        // SAFETY: makes a heap and has no other effect; null when out of memory.
        HEAP.get_or_init(|| Shared(unsafe { mi_heap_new() })).0
    };
    LongLived {
        before: CURRENT.replace(heap),
        _tag: crate::heap_tag(name),
        _this_thread: PhantomData,
    }
}

impl Drop for LongLived {
    fn drop(&mut self) {
        CURRENT.set(self.before);
    }
}

/// mimalloc, or its long-lived heap while the thread holds a [`LongLived`] guard.
pub struct Allocator;

// SAFETY: every block comes from mimalloc with the layout asked for, and mimalloc frees and
// resizes a block of any of its heaps by its address.
unsafe impl GlobalAlloc for Allocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let (size, align, heap) = (layout.size(), layout.align(), CURRENT.get());
        // SAFETY: the caller's contract; a heap that is not null is live forever.
        unsafe {
            if heap.is_null() {
                mi::mi_malloc_aligned(size, align).cast()
            } else {
                mi_heap_malloc_aligned(heap, size, align).cast()
            }
        }
    }
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let (size, align, heap) = (layout.size(), layout.align(), CURRENT.get());
        // SAFETY: as in `alloc`.
        unsafe {
            if heap.is_null() {
                mi::mi_zalloc_aligned(size, align).cast()
            } else {
                mi_heap_zalloc_aligned(heap, size, align).cast()
            }
        }
    }
    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, _layout: Layout) {
        // SAFETY: the caller's contract.
        unsafe { mi::mi_free(block.cast()) }
    }
    #[inline]
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let (align, heap) = (layout.align(), CURRENT.get());
        // SAFETY: as in `alloc`, and `block` is one of mimalloc's.
        unsafe {
            if heap.is_null() {
                mi::mi_realloc_aligned(block.cast(), new_size, align).cast()
            } else {
                mi_heap_realloc_aligned(heap, block.cast(), new_size, align).cast()
            }
        }
    }
}

#[cfg(all(test, not(miri)))]
mod tests {
    use super::*;

    const PAGE: usize = 1 << 16;

    #[test]
    fn long_lived_blocks_share_no_page_with_the_others() {
        let layout = Layout::from_size_align(208, 16).unwrap();
        // SAFETY: a nonzero layout, and each block is freed once with it.
        unsafe {
            let (mut kept, mut others) = (Vec::new(), Vec::new());
            for _ in 0..500 {
                {
                    let _guard = long_lived("test");
                    kept.push(Allocator.alloc(layout));
                }
                others.push(Allocator.alloc_zeroed(layout));
            }
            assert!(kept.iter().chain(&others).all(|b| !b.is_null()));
            let pages = |blocks: &[*mut u8]| {
                (blocks.iter().map(|&b| b as usize / PAGE))
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert!(pages(&kept).is_disjoint(&pages(&others)));
            // One is resized outside the guard, and another thread frees the rest.
            kept[0].write(7);
            kept[0] = Allocator.realloc(kept[0], layout, 4096);
            assert_eq!(kept[0].read(), 7);
            Allocator.dealloc(kept[0], Layout::from_size_align(4096, 16).unwrap());
            let rest: Vec<usize> = (kept[1..].iter().chain(&others))
                .map(|&b| b as usize)
                .collect();
            std::thread::spawn(move || {
                for block in rest {
                    Allocator.dealloc(block as *mut u8, layout);
                }
            })
            .join()
            .unwrap();
        }
    }

    #[test]
    fn guards_nest_and_end_with_their_scope() {
        assert!(CURRENT.get().is_null());
        let outer = long_lived("test");
        let heap = CURRENT.get();
        assert!(!heap.is_null() && Some(heap) == super::heap());
        drop(long_lived("test"));
        assert_eq!(CURRENT.get(), heap);
        let elsewhere = std::thread::spawn(|| CURRENT.get().is_null());
        assert!(elsewhere.join().unwrap());
        drop(outer);
        assert!(CURRENT.get().is_null());
    }
}
