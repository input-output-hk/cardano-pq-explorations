//! Eight-thread regeneration at the 31-to-32 boundary, without the outer cache.
//! Matches the report's worst-boundary method: generate the right 32-period half.
use pq_kes::leaf::{expand_seed, PeriodScheme};
use pq_kes::slot_ots::{cached::CachedSlotXmss, SlotXmss, SLOTS_PER_PERIOD};
use pq_kes::sum_compact::{CompactKes, HashedCompactSum5};
use std::time::Instant;

fn measure<S: PeriodScheme>(name: &str, seed: &[u8; 32]) -> ([u8; 32], Vec<Vec<u8>>) {
    eprintln!("Starting {name}: regenerate 32 periods with 8 threads");
    let start = Instant::now();
    let (mut key, pk) = HashedCompactSum5::<S>::keygen_with_threads(seed, 8);
    println!("{name},8,32,{:.6}", start.elapsed().as_secs_f64());
    // Checks, lower-subtree preparation and key destruction are outside timing.
    let mut signatures = Vec::new();
    for slot in [0, 256, SLOTS_PER_PERIOD - 1] {
        let sig = key.sign_slot(slot, b"boundary header");
        assert!(HashedCompactSum5::<S>::verify_slot(
            &pk,
            0,
            slot,
            b"boundary header",
            &sig
        ));
        assert!(!HashedCompactSum5::<S>::verify_slot(
            &pk,
            1,
            slot,
            b"boundary header",
            &sig
        ));
        let bytes = HashedCompactSum5::<S>::sig_bytes(&sig);
        assert_eq!(bytes.len(), 1160); // The sixth outer level adds 32 bytes.
        signatures.push(bytes);
    }
    (pk, signatures)
}

fn main() {
    let (_, rhs_seed) = expand_seed(&[107; 32]);
    println!("variant,threads,periods,evolve_worst_seconds");
    let full = measure::<SlotXmss<false>>("one-tree", &rhs_seed);
    let cached = measure::<CachedSlotXmss<8>>("cached-one-tree", &rhs_seed);
    assert_eq!(full, cached);
    eprintln!("Checks passed: matching half-key roots and signature bytes at all three slots; verification rejects the wrong period.");
}
