//! Slot context must survive composition; consumed slots must survive reload.

use pq_kes::leaf::{Hashed, PeriodScheme};
use pq_kes::slot_lms::SlotLms;
use pq_kes::slot_ots::{SlotXmss, SLOTS_PER_PERIOD};
use pq_kes::sum::{Kes, Sum2};
use pq_kes::sum_cached::CachedSum;
use pq_kes::sum_compact::{CompactKes, HashedCompactSum2};
use std::panic::{catch_unwind, AssertUnwindSafe};

type S = SlotXmss<true, 10>;

fn refuses(f: impl FnOnce()) {
    assert!(catch_unwind(AssertUnwindSafe(f)).is_err());
}

fn exercise_kes<K: Kes>() {
    let (mut key, pk) = K::keygen(&[31; 32]);
    refuses(|| {
        key.sign(b"missing slot");
    });
    for period in 0..K::PERIODS {
        // Include both sides of the 128-slot subtree boundary and sparse wins.
        for slot in [0, 127, 128, 77_777, SLOTS_PER_PERIOD - 1] {
            let header = format!("header {period}/{slot}");
            let msg = header.as_bytes();
            let sig = key.sign_slot(slot, msg);
            assert!(K::verify_slot(&pk, period, slot, msg, &sig));
            assert!(!K::verify_slot(&pk, period, slot ^ 1, msg, &sig));
            assert!(!K::verify_slot(&pk, period ^ 1, slot, msg, &sig));
            assert!(!K::verify_slot(
                &pk,
                period,
                slot,
                b"different header",
                &sig
            ));
            assert!(!K::verify_slot(&pk, period, SLOTS_PER_PERIOD, msg, &sig));
            assert!(!K::verify_slot(&pk, K::PERIODS, slot, msg, &sig));
            assert!(
                !K::verify(&pk, period, msg, &sig),
                "slot-less verification must fail closed"
            );
            refuses(|| {
                key.sign_slot(slot, b"another header");
            });
        }
        if period + 1 < K::PERIODS {
            key.update().unwrap();
        }
    }
}

#[test]
fn plain_and_hashed_sums_bind_slots_through_every_layer() {
    exercise_kes::<Sum2<S>>();
    exercise_kes::<Sum2<Hashed<S>>>();
}

#[test]
fn cached_sums_bind_slots_through_every_layer() {
    exercise_kes::<CachedSum<S, 2>>();
    exercise_kes::<CachedSum<Hashed<S>, 2>>();
}

#[test]
fn compact_recovery_binds_slots_and_matches_cached_signatures() {
    type K = HashedCompactSum2<S>;
    type C = CachedSum<Hashed<S>, 2>;
    let (mut key, pk) = K::keygen(&[32; 32]);
    let (mut cached, cpk) = C::keygen(&[32; 32]);
    assert_eq!(pk, cpk);
    refuses(|| {
        key.sign(b"missing slot");
    });
    refuses(|| {
        cached.sign_compact(b"missing slot");
    });
    for period in 0..K::PERIODS {
        for slot in [0, 127, 128, 77_777, SLOTS_PER_PERIOD - 1] {
            let header = format!("header {period}/{slot}");
            let msg = header.as_bytes();
            let sig = key.sign_slot(slot, msg);
            let csig = cached.sign_compact_slot(slot, msg);
            assert_eq!(K::sig_bytes(&sig), C::compact_sig_bytes(&csig));
            assert!(K::verify_slot(&pk, period, slot, msg, &sig));
            assert!(!K::verify_slot(&pk, period, slot ^ 1, msg, &sig));
            assert!(!K::verify_slot(&pk, period ^ 1, slot, msg, &sig));
            assert!(!K::verify_slot(&pk, period, slot, b"other", &sig));
            assert!(!K::verify_slot(&pk, period, SLOTS_PER_PERIOD, msg, &sig));
            assert!(K::recover_slot(K::PERIODS, slot, msg, &sig).is_none());
            assert!(K::recover(period, msg, &sig).is_none());
            assert!(!K::verify(&pk, period, msg, &sig));
            refuses(|| {
                key.sign_slot(slot, b"another header");
            });
            // Saved progress must include signatures made via the compact API.
            let saved = cached.save_compact();
            assert_eq!(saved.spent, slot + 1);
            let (loaded, root) = C::load(&saved);
            assert_eq!(root, pk);
            cached = loaded;
            refuses(|| {
                cached.sign_compact_slot(slot, b"another header");
            });
        }
        if period + 1 < K::PERIODS {
            key.update().unwrap();
            cached.update().unwrap();
            assert_eq!(cached.save_compact().spent, 0);
        }
    }
}

fn reload_preserves_progress<L: PeriodScheme>() {
    type C<L> = CachedSum<L, 1>;
    let (mut key, pk) = C::<L>::keygen(&[33; 32]);
    // Restoring an unused key must still allow slot zero.
    let unused = key.save_compact();
    assert_eq!(unused.spent, 0);
    let (restored, root) = C::<L>::load(&unused);
    assert_eq!(root, pk);
    key = restored;
    for slot in [0, 77_777, SLOTS_PER_PERIOD - 1] {
        let sig = key.sign_slot(slot, b"header A");
        assert!(C::<L>::verify_slot(&pk, 0, slot, b"header A", &sig));
        let saved = key.save_compact();
        assert_eq!(saved.spent, slot + 1);
        let (restored, root) = C::<L>::load(&saved);
        assert_eq!(root, pk);
        key = restored;
        refuses(|| {
            key.sign_slot(slot, b"header B");
        });
        if slot > 0 {
            refuses(|| {
                key.sign_slot(slot - 1, b"earlier header");
            });
        }
    }
    refuses(|| {
        key.sign_slot(SLOTS_PER_PERIOD, b"outside period");
    });
    key.update().unwrap();
    assert_eq!(key.save_compact().spent, 0);
    let sig = key.sign_slot(0, b"next period");
    assert!(C::<L>::verify_slot(&pk, 1, 0, b"next period", &sig));
    assert!(!C::<L>::verify_slot(&pk, 0, 0, b"next period", &sig));
}

#[test]
fn xmss_reload_preserves_zero_sparse_and_last_slots() {
    reload_preserves_progress::<S>();
    reload_preserves_progress::<Hashed<S>>();
}

#[test]
#[ignore = "rebuilds several height-17 LMS trees; run in release"]
fn lms_reload_preserves_zero_sparse_and_last_slots() {
    reload_preserves_progress::<SlotLms<4, 16>>();
}

#[test]
fn invalid_slot_and_saved_progress_are_rejected() {
    let (mut sk, pk) = S::keygen(&[34; 32]);
    refuses(|| {
        S::sign_slot(&mut sk, SLOTS_PER_PERIOD, b"outside period");
    });
    assert_eq!(S::spent(&sk), 0);
    let mut sig = S::sign_slot(&mut sk, 0, b"header");
    assert!(!S::verify(&pk, b"header", &sig));
    sig.slot = 1;
    assert!(!S::verify_slot(&pk, 1, b"header", &sig));
    refuses(|| {
        S::keygen_at(&[34; 32], SLOTS_PER_PERIOD + 1);
    });
    refuses(|| {
        SlotLms::<4>::keygen_at(&[34; 32], u32::MAX);
    });
}
