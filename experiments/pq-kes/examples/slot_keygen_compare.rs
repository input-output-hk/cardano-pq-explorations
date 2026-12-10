//! Full 64-period key-generation comparison for PQ-PRAOS.
//! Run with: cargo run --release --features sha2 --example slot_keygen_compare
//! KES_KEYGEN_THREADS selects one-tree workers (default 1); two-tree stays serial.
use pq_kes::leaf::Hashed;
use pq_kes::slot_ots::{cached::CachedSlotXmss, SlotXmss};
use pq_kes::sum::Kes;
use pq_kes::sum_cached::{CachedSum, RetainPublic};
use pq_kes::sum_compact::{CompactKes, HashedCompactSum6};
use std::time::Instant;

fn timed<T>(name: &str, threads: usize, f: impl FnOnce() -> T) -> T {
    eprintln!("Starting {name} key generation ({threads} threads, 64 periods)");
    let start = Instant::now();
    let result = f();
    println!("{name},{threads},{:.6}", start.elapsed().as_secs_f64());
    result
}

fn main() {
    type Full = HashedCompactSum6<SlotXmss<false>>;
    type Cached = CachedSum<Hashed<CachedSlotXmss<8>>, 6, RetainPublic>;
    type Two = HashedCompactSum6<SlotXmss<true, 10>>;
    let seed = [107; 32];
    let threads = std::env::var("KES_KEYGEN_THREADS")
        .map(|s| {
            s.parse::<usize>()
                .expect("KES_KEYGEN_THREADS must be a positive integer")
        })
        .unwrap_or(1);
    assert!(threads > 0, "keygen threads must be positive");
    let message = b"keygen comparison";
    println!("variant,threads,keygen_seconds");

    let (mut full, full_pk) = timed("one-tree", threads, || {
        Full::keygen_with_threads(&seed, threads)
    });
    let full_sig = full.sign_slot(0, message);
    assert!(Full::verify_slot(&full_pk, 0, 0, message, &full_sig));
    let full_bytes = Full::sig_bytes(&full_sig);
    assert_eq!(full_bytes.len(), 1192);
    drop(full);

    let (mut cached, cached_pk) = timed("cached-one-tree", threads, || {
        Cached::keygen_with_threads(&seed, threads)
    });
    assert_eq!(full_pk, cached_pk);
    let cached_sig = cached.sign_compact_slot(0, message);
    assert_eq!(full_bytes, Cached::compact_sig_bytes(&cached_sig));
    drop(cached);

    let (mut two, two_pk) = timed("two-tree-10+7", 1, || Two::keygen_with_threads(&seed, 1));
    let two_sig = two.sign_slot(0, message);
    assert!(Two::verify_slot(&two_pk, 0, 0, message, &two_sig));
    assert_eq!(Two::sig_bytes(&two_sig).len(), 1888);
    eprintln!(
        "Checks passed: identical one-tree roots and signatures; both tree structures verify."
    );
}
