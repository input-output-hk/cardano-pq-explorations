//! Reproducible height-17 cache sweep and full 64-period equivalence run.
use pq_kes::leaf::{Hashed, PeriodScheme};
use pq_kes::slot_ots::{cached::CachedSlotXmss, SlotXmss, SLOTS_PER_PERIOD};
use pq_kes::sum::Kes;
use pq_kes::sum_cached::{CachedCompactSig, CachedSum, RetainPublic};
use pq_kes::sum_compact::{CompactKes, CompactSumSig, HashedCompactSum5, HashedCompactSum6};
use std::hint::black_box;
use std::time::Instant;

fn timed<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let value = f();
    println!("time,{label},{:.6}", t.elapsed().as_secs_f64() * 1000.0);
    value
}

fn leaf<const L: u32>(threads: usize) {
    type C<const L: u32> = CachedSlotXmss<L>;
    for sample in 0..3 {
        let tag = format!("lower={L}/workers={threads}/sample={sample}");
        let (mut sk, pk) = timed(&format!("keygen/{tag}"), || {
            C::<L>::keygen_with_threads(&[sample + 91; 32], threads)
        });
        println!("bytes,upper/{tag},{}", C::<L>::node_bytes(&sk));
        for i in 0..8 {
            let slot = i * (SLOTS_PER_PERIOD / 16);
            timed(&format!("prepare/{tag}/window={i}"), || {
                C::<L>::prepare(&mut sk, slot)
            });
            for j in 0..8 {
                let sig = timed(&format!("sign/{tag}/slot={}", slot + j), || {
                    C::<L>::sign_slot(&mut sk, slot + j, &[i as u8; 32])
                });
                assert_eq!(C::<L>::sig_bytes(&sig).len(), 968);
                assert!(SlotXmss::<false>::verify_slot(
                    &pk,
                    slot + j,
                    &[i as u8; 32],
                    &sig
                ));
                if j == 0 {
                    timed(&format!("verify100/{tag}/window={i}"), || {
                        for _ in 0..100 {
                            assert!(black_box(C::<L>::verify_slot(
                                black_box(&pk),
                                slot,
                                &[i as u8; 32],
                                black_box(&sig)
                            )));
                        }
                    });
                }
            }
        }
        println!("bytes,retained-nodes/{tag},{}", C::<L>::node_bytes(&sk));
        for i in 8..16 {
            let slot = i * (SLOTS_PER_PERIOD / 16);
            let sig = timed(&format!("lazy-sign/{tag}/window={i}"), || {
                C::<L>::sign_slot(&mut sk, slot, b"header")
            });
            assert!(C::<L>::verify_slot(&pk, slot, b"header", &sig));
        }
    }
}

// Adapt only the Rust type; verification is the existing compact verifier.
fn nested<S: PeriodScheme>(
    sig: CachedCompactSig<Hashed<S>>,
) -> <HashedCompactSum6<S> as CompactKes>::Signature {
    let a = CompactSumSig {
        inner: sig.inner,
        sibling: sig.leaf_sibling,
    };
    let b = CompactSumSig {
        inner: a,
        sibling: sig.siblings[0],
    };
    let c = CompactSumSig {
        inner: b,
        sibling: sig.siblings[1],
    };
    let d = CompactSumSig {
        inner: c,
        sibling: sig.siblings[2],
    };
    let e = CompactSumSig {
        inner: d,
        sibling: sig.siblings[3],
    };
    CompactSumSig {
        inner: e,
        sibling: sig.siblings[4],
    }
}

fn composition() {
    type C = CachedSlotXmss<8>;
    type K = CachedSum<Hashed<C>, 6>;
    type F = HashedCompactSum6<SlotXmss<false>>;
    type V = HashedCompactSum6<C>;
    let seed = [107; 32];
    let (mut full, fpk) = timed("full-sum6-keygen", || F::keygen(&seed));
    let (mut cached, pk) = timed("cached-sum6-keygen", || K::keygen_with_threads(&seed, 8));
    assert_eq!(pk, fpk);
    for period in 0..4 {
        if period > 0 {
            if period % 2 == 0 {
                timed("prepare-next-period", || {
                    cached.prepare_next_slot(0).unwrap()
                });
                timed("prepare-next-repeat", || {
                    cached.prepare_next_slot(0).unwrap()
                });
                timed("prepared-period-update", || cached.update().unwrap());
            } else {
                timed("unprepared-period-update", || cached.update().unwrap());
            }
            timed("full-period-update", || full.update().unwrap());
        }
        for slot in [0, 255, 256, 77_777, SLOTS_PER_PERIOD - 1] {
            let tag = format!("period={period}/slot={slot}");
            let sig = timed(&format!("composed-sign/{tag}"), || {
                cached.sign_compact_slot(slot, b"header")
            });
            let bytes = K::compact_sig_bytes(&sig);
            let reference = full.sign_slot(slot, b"header");
            assert_eq!(bytes, F::sig_bytes(&reference));
            assert_eq!(bytes.len(), 1192);
            let sig = nested::<C>(sig);
            assert!(V::verify_slot(&pk, period, slot, b"header", &sig));
            assert!(!V::verify_slot(&pk, period ^ 1, slot, b"header", &sig));
            assert!(!V::verify_slot(&pk, period, slot ^ 1, b"header", &sig));
            assert!(!V::verify_slot(&pk, period, slot, b"other", &sig));
            assert!(!V::verify(&pk, period, b"header", &sig));
            timed(&format!("composed-verify100/{tag}"), || {
                for _ in 0..100 {
                    assert!(black_box(V::verify_slot(
                        black_box(&pk),
                        period,
                        slot,
                        b"header",
                        black_box(&sig)
                    )));
                }
            });
        }
    }
    println!("check,sum6-equivalence-and-1192-bytes,ok");
}

// Match candidates.rs / PQ-PRAOS: worst-case regeneration of the 32-period
// right half, then eight actual updates with the outer public-tree cache.
fn evolution<const L: u32>() {
    type S<const H: u32> = CachedSlotXmss<H>;
    type K<const H: u32> = CachedSum<Hashed<S<H>>, 6>;
    let seed = [107; 32];
    let (_, rhs_seed) = pq_kes::leaf::expand_seed(&seed);
    let tag = format!("lower={L}/workers=8");
    let rhs_pk = timed(&format!("evolve-worst/{tag}"), || {
        let (key, pk) = HashedCompactSum5::<S<L>>::keygen_with_threads(&rhs_seed, 8);
        drop(key);
        pk
    });
    let (mut key, pk) = timed(&format!("evolution-setup/{tag}"), || K::<L>::keygen_with_threads(&seed, 8));
    let sig = key.sign_compact_slot(0, b"before boundary");
    assert_eq!(
        sig.siblings[4], rhs_pk,
        "regenerated right half must match the cached tree"
    );
    assert!(HashedCompactSum6::<S<L>>::verify_slot(
        &pk,
        0,
        0,
        b"before boundary",
        &nested::<S<L>>(sig)
    ));
    for period in 1..=8 {
        timed(&format!("evolve-cached/{tag}/sample={period}"), || {
            key.update().unwrap()
        });
        assert_eq!(key.period(), period);
        let sig = key.sign_compact_slot(0, b"after boundary");
        assert_eq!(K::<L>::compact_sig_bytes(&sig).len(), 1192);
        let sig = nested::<S<L>>(sig);
        assert!(HashedCompactSum6::<S<L>>::verify_slot(
            &pk,
            period,
            0,
            b"after boundary",
            &sig
        ));
        assert!(!HashedCompactSum6::<S<L>>::verify_slot(
            &pk,
            period - 1,
            0,
            b"after boundary",
            &sig
        ));
    }
    println!("check,evolution/{tag},ok");
}

fn retained_upper() {
    type S = CachedSlotXmss<8>;
    type K = CachedSum<Hashed<S>, 6, RetainPublic>;
    type B = CachedSum<Hashed<S>, 6>;
    type V = HashedCompactSum6<S>;
    for sample in 0..3 {
        let seed = [107 + sample; 32];
        let mut baseline = if sample == 0 {
            Some(timed("upper-reference-keygen", || B::keygen_with_threads(&seed, 8)))
        } else {
            None
        };
        let (mut key, pk) = timed(&format!("upper-keygen/sample={sample}"), || {
            K::keygen_with_threads(&seed, 8)
        });
        if let Some((_, reference)) = &baseline {
            assert_eq!(pk, *reference);
        }
        for period in 0..64 {
            let tag = format!("sample={sample}/period={period}");
            if period > 0 {
                // Sparse signing: build a lower subtree only when a slot is
                // actually signed, and charge that work to signing below.
                timed(&format!("upper-evolve/{tag}"), || key.update().unwrap());
                if let Some((b, _)) = &mut baseline {
                    b.update().unwrap();
                }
            }
            assert_eq!(key.period(), period);
            assert_eq!(key.cached_future_periods(), 63 - period as usize);
            for slot in [0, 255, 256, 129599] {
                let label = if slot == 255 {
                    "upper-sign-cached"
                } else {
                    "upper-sign-cold"
                };
                let sig = timed(&format!("{label}/{tag}/slot={slot}"), || {
                    key.sign_compact_slot(slot, b"header")
                });
                let bytes = K::compact_sig_bytes(&sig);
                assert_eq!(bytes.len(), 1192);
                if let Some((b, _)) = &mut baseline {
                    assert_eq!(
                        bytes,
                        B::compact_sig_bytes(&b.sign_compact_slot(slot, b"header"))
                    );
                }
                let sig = nested::<S>(sig);
                assert!(V::verify_slot(&pk, period, slot, b"header", &sig));
                assert!(!V::verify_slot(&pk, period ^ 1, slot, b"header", &sig));
                assert!(!V::verify_slot(&pk, period, slot ^ 1, b"header", &sig));
                assert!(!V::verify_slot(&pk, period, slot, b"wrong", &sig));
                if slot == 0 {
                    timed(&format!("upper-verify100/{tag}"), || {
                        for _ in 0..100 {
                            assert!(black_box(V::verify_slot(
                                black_box(&pk),
                                period,
                                slot,
                                b"header",
                                black_box(&sig)
                            )));
                        }
                    });
                }
            }
            let saved = key.save_compact();
            assert_eq!(saved.spent, 129600);
            for bit in 0..6 {
                assert_eq!(saved.rhs_seeds[bit].is_some(), (period >> bit) & 1 == 0);
            }
        }
        assert!(key.update().is_err());
        assert!(key.prepare_next_slot(0).is_err());
        println!("check,retained-upper-all-64-periods/sample={sample},ok");
    }
}

fn main() {
    println!("kind,label,milliseconds_or_bytes");
    match std::env::var("KES_CACHED_MODE").as_deref() {
        Ok("composition") => composition(),
        Ok("upper") => retained_upper(),
        Ok("evolution") => {
            evolution::<7>();
            evolution::<8>();
            evolution::<10>();
            evolution::<12>();
        }
        _ => {
            for sample in 0..3 {
                let (mut sk, pk) = timed(&format!("full-leaf-keygen/sample={sample}"), || {
                    SlotXmss::<false>::keygen(&[sample + 91; 32])
                });
                let sig = timed("full-leaf-sign", || {
                    SlotXmss::<false>::sign_slot(&mut sk, 0, b"header")
                });
                assert!(SlotXmss::<false>::verify_slot(&pk, 0, b"header", &sig));
            }
            leaf::<8>(1);
            leaf::<8>(2);
            leaf::<8>(4);
            leaf::<8>(8);
            leaf::<8>(16);
            leaf::<7>(8);
            leaf::<10>(8);
            leaf::<12>(8);
        }
    }
}
