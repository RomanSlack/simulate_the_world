//! world-state-0003: an empty index answers with zero flags and allocates nothing.
//! Own test binary, because it installs a counting global allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use stw_procgen_core::CellKey;
use stw_world_state::{AddressIndex, AnyKey, B3, SimTime, World};

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::SeqCst);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

#[test]
fn empty_index_is_free() {
    let ix = AddressIndex::new();
    let w = World::from_events(Vec::new(), SimTime(0), B3::default()).unwrap();
    let keys: Vec<CellKey> = (0..=32u8).map(|l| CellKey::new(l % 6, l, 0, ((1u64 << l) - 1) as u32)).collect();
    let before = ALLOCS.load(Ordering::SeqCst);
    for &k in &keys {
        assert!(ix.subtree_flags(k).is_empty());
        assert!(w.subtree_has_events(k).is_empty());
        let v = w.view(AnyKey::Cell(k), SimTime(0));
        assert!(v.is_empty());
    }
    assert_eq!(ALLOCS.load(Ordering::SeqCst) - before, 0, "allocations on an empty index");
}
