//! Memory for `alloc`, from the heaps of ESP-IDF.

use core::{
    alloc::{GlobalAlloc, Layout},
    ptr,
};

use idf_sys::{MALLOC_CAP_8BIT, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM};

/// Larger blocks go to PSRAM: internal memory is scarce once Wi-Fi runs.
const INTERNAL_LIMIT: usize = 1024;

struct Heap;

#[global_allocator]
static HEAP: Heap = Heap;

// SAFETY: the ESP-IDF heap is thread safe, returns blocks of the requested size and alignment
// or null, and is not touched by unwinding (panics abort).
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let (first, second) = if layout.size() > INTERNAL_LIMIT {
            (MALLOC_CAP_SPIRAM, MALLOC_CAP_INTERNAL)
        } else {
            (MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM)
        };
        let align = layout.align().max(size_of::<usize>());
        for memory in [first, second] {
            let caps = (memory | MALLOC_CAP_8BIT) as u32;
            // SAFETY: the alignment of a `Layout` is a power of two.
            let block = unsafe { idf_sys::heap_caps_aligned_alloc(align, layout.size(), caps) };
            if !block.is_null() {
                return block.cast();
            }
        }
        ptr::null_mut()
    }

    unsafe fn dealloc(&self, block: *mut u8, _layout: Layout) {
        // SAFETY: the caller passes a block that `alloc` returned.
        unsafe { idf_sys::heap_caps_free(block.cast()) }
    }
}

/// Free bytes: (internal, PSRAM).
pub fn free() -> (usize, usize) {
    // SAFETY: only reads statistics.
    let of = |caps: i32| unsafe { idf_sys::heap_caps_get_free_size(caps as u32) };
    (of(MALLOC_CAP_INTERNAL), of(MALLOC_CAP_SPIRAM))
}
