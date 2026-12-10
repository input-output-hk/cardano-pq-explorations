use pq_kes::leaf::PeriodScheme;
use pq_kes::slot_ots::{cached::CachedSlotXmss, SlotXmss, SLOTS_PER_PERIOD};
use std::panic::{catch_unwind, AssertUnwindSafe};

#[test]
#[ignore = "full height-17 trees; run in release"]
fn cached_height17_matches_full_tree_and_preserves_guard() {
    type C = CachedSlotXmss<8>;
    type F = SlotXmss<false>;
    let seed = [61; 32];
    let (mut c, pk) = C::keygen_with_threads(&seed, 4);
    let (mut f, fpk) = F::keygen(&seed);
    assert_eq!(pk, fpk);
    assert_eq!(C::node_bytes(&c), 16_368);
    for slot in [0, 1, 255, 256, 511, 512, 77_777, SLOTS_PER_PERIOD - 1] {
        C::prepare(&mut c, slot);
        C::prepare(&mut c, slot);
        let a = C::sign_slot(&mut c, slot, b"header");
        let b = F::sign_slot(&mut f, slot, b"header");
        assert_eq!(C::sig_bytes(&a), F::sig_bytes(&b));
        assert_eq!(C::sig_bytes(&a).len(), 968);
        assert!(F::verify_slot(&pk, slot, b"header", &a));
        assert!(C::verify_slot(&pk, slot, b"header", &b));
        assert!(!C::verify_slot(&pk, slot ^ 1, b"header", &a));
        assert!(!C::verify_slot(&pk, slot, b"other", &a));
        assert!(!C::verify(&pk, b"header", &a));
        let mut tampered = a.clone();
        tampered.slot ^= 1;
        assert!(!C::verify_slot(&pk, tampered.slot, b"header", &tampered));
        assert!(catch_unwind(AssertUnwindSafe(|| C::sign_slot(&mut c, slot, b"reuse"))).is_err());
        assert_eq!(C::node_bytes(&c), 24_544);
    }
    C::prepare(&mut c, 0);
    assert_eq!(C::spent(&c), SLOTS_PER_PERIOD);
    assert!(catch_unwind(AssertUnwindSafe(|| C::sign_slot(&mut c, 0, b"old"))).is_err());
    assert!(catch_unwind(AssertUnwindSafe(|| C::sign_slot(
        &mut c,
        SLOTS_PER_PERIOD,
        b"bad"
    )))
    .is_err());
    assert!(catch_unwind(|| C::keygen_at(&seed, SLOTS_PER_PERIOD + 1)).is_err());
    let (mut restored, rpk) = C::keygen_at_with_threads(&seed, 256, 2);
    assert_eq!(rpk, pk);
    assert!(catch_unwind(AssertUnwindSafe(|| C::sign_slot(
        &mut restored,
        255,
        b"old"
    )))
    .is_err());
    assert!(C::verify_slot(
        &pk,
        256,
        b"restored",
        &C::sign_slot(&mut restored, 256, b"restored")
    ));
}

#[test]
#[ignore = "full height-17 period keys and reload; run in release"]
fn prepared_cached_period_reload_preserves_slot_and_erases_past_seed() {
    use pq_kes::leaf::Hashed;
    use pq_kes::sum::Kes;
    use pq_kes::sum_cached::CachedSum;
    type K = CachedSum<Hashed<CachedSlotXmss<8>>, 1>;
    let (mut key, pk) = K::keygen_with_threads(&[67; 32], 4);
    let sig = key.sign_slot(255, b"period zero");
    assert!(K::verify_slot(&pk, 0, 255, b"period zero", &sig));
    key.prepare_next_slot(256).unwrap();
    key.prepare_next_slot(256).unwrap();
    assert_eq!(key.period(), 0);
    assert_eq!(key.save_compact().spent, 256);
    let sig = key.sign_slot(256, b"still period zero");
    assert!(K::verify_slot(&pk, 0, 256, b"still period zero", &sig));
    key.update().unwrap();
    let saved = key.save_compact();
    assert_eq!(saved.spent, 0);
    assert!(saved.rhs_seeds.iter().all(Option::is_none));
    drop(saved);
    let sig = key.sign_slot(0, b"period one");
    assert!(K::verify_slot(&pk, 1, 0, b"period one", &sig));
    assert!(!K::verify_slot(&pk, 0, 0, b"period one", &sig));
    let saved = key.save_compact();
    let (mut loaded, root) = K::load_with_threads(&saved, 3);
    assert_eq!(root, pk);
    assert!(catch_unwind(AssertUnwindSafe(|| loaded.sign_slot(0, b"reuse"))).is_err());
    let a = key.sign_slot(129_599, b"final slot");
    let b = loaded.sign_slot(129_599, b"final slot");
    assert_eq!(K::sig_bytes(&a), K::sig_bytes(&b));
    assert!(key.prepare_next_slot(0).is_err());
    assert!(key.update().is_err());
}

#[test]
fn invalid_cache_parameters_fail_before_keygen() {
    assert!(catch_unwind(|| CachedSlotXmss::<0>::keygen(&[0; 32])).is_err());
    assert!(catch_unwind(|| CachedSlotXmss::<17>::keygen(&[0; 32])).is_err());
    assert!(catch_unwind(|| CachedSlotXmss::<8>::keygen_with_threads(&[0; 32], 0)).is_err());
}

#[test]
#[ignore = "height-17 trees with retained upper caches and reload; run in release"]
fn retained_upper_trees_match_rebuilding_and_survive_compact_reload() {
    use pq_kes::leaf::{Hashed, PublicCacheScheme};
    use pq_kes::sum::Kes;
    use pq_kes::sum_cached::{CachedSum, RetainPublic};
    type S = CachedSlotXmss<8>;
    type K = CachedSum<Hashed<S>, 2, RetainPublic>;
    type B = CachedSum<Hashed<S>, 2>;
    let seed = [72; 32];
    let (mut key, pk) = K::keygen_with_threads(&seed, 4);
    let (mut baseline, bpk) = B::keygen_with_threads(&seed, 2);
    assert_eq!(pk, bpk);
    for period in 0..4 {
        assert_eq!(key.cached_future_periods(), 3 - period as usize);
        for slot in [0, 255, 256, 129599] {
            let a = key.sign_compact_slot(slot, b"header");
            let b = baseline.sign_compact_slot(slot, b"header");
            assert_eq!(K::compact_sig_bytes(&a), B::compact_sig_bytes(&b));
        }
        if period == 1 {
            // Loading rebuilds caches from current/future seeds, preserving
            // the guard even if an optional next-period key was prepared.
            key.prepare_next_slot(0).unwrap();
            let saved = key.save_compact();
            let (loaded, root) = K::load_with_threads(&saved, 3);
            assert_eq!(root, pk);
            key = loaded;
            assert_eq!(key.cached_future_periods(), 2);
            assert!(catch_unwind(AssertUnwindSafe(|| key.sign_slot(129599, b"reuse"))).is_err());
        }
        if period < 3 {
            if period % 2 == 0 {
                key.prepare_next_slot(0).unwrap();
            }
            key.update().unwrap();
            baseline.update().unwrap();
            assert_eq!(key.save_compact().spent, 0);
        }
    }
    assert!(key.update().is_err());
    assert!(key.save_compact().rhs_seeds.iter().all(Option::is_none));
    let (sk, pk) = S::keygen_with_threads(&[80; 32], 4);
    let cache = S::into_public_cache(sk);
    let (mut sk, rpk) = S::keygen_from_public_cache(&[80; 32], 256, cache);
    assert_eq!(pk, rpk);
    assert!(catch_unwind(AssertUnwindSafe(|| S::sign_slot(&mut sk, 255, b"reuse"))).is_err());
    assert!(S::verify_slot(
        &pk,
        256,
        b"restored",
        &S::sign_slot(&mut sk, 256, b"restored")
    ));
    let cache = S::into_public_cache(sk);
    assert!(catch_unwind(|| S::keygen_from_public_cache(&[81; 32], 0, cache)).is_err());
}
