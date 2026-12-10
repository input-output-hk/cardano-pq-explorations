//! Allocation-only run, separate from timing to avoid allocator instrumentation.
use pq_kes::leaf::{Hashed, PeriodScheme};
use pq_kes::slot_ots::{cached::CachedSlotXmss, SlotXmss};
use pq_kes::sum::Kes;
use pq_kes::sum_cached::{CachedSum, RetainPublic};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
struct Count;
fn add(n: usize) {
    let now = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(now, Relaxed);
}
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            add(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(l);
        if !p.is_null() {
            add(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
        LIVE.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = System.realloc(p, l, n);
        if !q.is_null() {
            LIVE.fetch_sub(l.size(), Relaxed);
            add(n);
        }
        q
    }
}
#[global_allocator]
static ALLOC: Count = Count;
fn measure<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let baseline = LIVE.load(Relaxed);
    PEAK.store(baseline, Relaxed);
    let value = f();
    let retained = LIVE.load(Relaxed) as isize - baseline as isize;
    let peak = PEAK.load(Relaxed) - baseline;
    println!("{label},{retained},{peak}");
    value
}
fn main() {
    println!("operation,retained_heap_delta_bytes,peak_heap_above_baseline_bytes");
    let mode = std::env::args().nth(1).unwrap_or_else(|| "cached".into());
    if mode == "full" {
        let (_sk, _) = measure("full-leaf-keygen", || SlotXmss::<false>::keygen(&[19; 32]));
    } else if mode == "upper" {
        type K = CachedSum<Hashed<CachedSlotXmss<8>>, 6, RetainPublic>;
        let (mut sk, _) = measure("upper-sum6-keygen", || K::keygen_with_threads(&[19; 32], 8));
        measure("upper-current-subtree", || sk.prepare_slot(0));
        measure("upper-unprepared-update", || sk.update().unwrap());
        measure("upper-current-subtree-after-update", || sk.prepare_slot(0));
        measure("upper-next-period-preparation", || {
            sk.prepare_next_slot(0).unwrap()
        });
        measure("upper-prepared-update", || sk.update().unwrap());
        for _ in 3..64 {
            sk.update().unwrap();
        }
        measure("upper-final-subtree", || sk.prepare_slot(0));
        measure("upper-drop-final-key", || drop(sk));
    } else if mode == "sum" {
        type K = CachedSum<Hashed<CachedSlotXmss<8>>, 6>;
        let (mut sk, _) = measure("sum6-keygen", || K::keygen_with_threads(&[19; 32], 8));
        measure("current-subtree", || sk.prepare_slot(0));
        measure("next-period-preparation", || {
            sk.prepare_next_slot(0).unwrap()
        });
        measure("prepared-update", || sk.update().unwrap());
    } else {
        type C = CachedSlotXmss<8>;
        let (mut sk, _) = measure("cached-leaf-keygen", || C::keygen_with_threads(&[19; 32], 8));
        measure("first-subtree", || C::prepare(&mut sk, 0));
        measure("replace-subtree", || C::prepare(&mut sk, 256));
    }
}
