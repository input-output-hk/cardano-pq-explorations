//! Benchmarks every candidate at the deployment geometry: the size table of
//! PQ-PRAOS §2b, then timings for the operations that matter — signing once
//! per block, verification per header, key generation, and evolution.

use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use pq_kes::leaf::Ed25519Leaf;
use pq_kes::leaf::PeriodScheme;
use pq_kes::lms::Lms;
use pq_kes::sum::{Kes, Sum6};
use pq_kes::sum_cached::CachedSum;
use pq_kes::sum_compact::CompactKes;
use pq_kes::xmss::Xmss;
use pq_kes::xmss_single::XmssKes;

/// Deployment geometry of PQ-PRAOS §2b: 64 periods of 1024 signatures.
type Single = XmssKes<6, 10>;
/// The same geometry as XMSS leaves of the sum composition.
type SumXmss = Sum6<Xmss<10>>;
/// The cached variant: same wire bytes, uniform-cost evolution.
type CachedXmss = CachedSum<Xmss<10>, 6>;
/// LMS leaves at the same geometry, both approved Winternitz widths.
type SumLms4 = Sum6<Lms<4, 10>>;
type SumLms8 = Sum6<Lms<8, 10>>;

fn report_sizes() {
    use pq_kes::sum::Sum5;
    use pq_kes::sum_compact::{HashedCompactSum5, HashedCompactSum6};
    use std::time::Instant;

    let seed = [1u8; 32];
    println!(
        "\n{:<26} {:>9} {:>9} {:>9} {:>9} {:>12} {:>12}",
        "construction", "sig bytes", "sign", "verify", "keygen", "evolve worst", "cached"
    );

    fn dur(d: std::time::Duration) -> String {
        format!("{d:.1?}")
    }

    /// Worst boundary of the plain composition: exactly a `Sum5` keygen.
    fn sum5_worst<S: PeriodScheme>(seed: &[u8; 32]) -> String {
        let start = Instant::now();
        drop(Sum5::<S>::keygen(seed));
        dur(start.elapsed())
    }

    /// Worst boundary of the hashed compact composition, same regeneration.
    fn hcsum5_worst<S: PeriodScheme>(seed: &[u8; 32]) -> String {
        let start = Instant::now();
        drop(HashedCompactSum5::<S>::keygen(seed));
        dur(start.elapsed())
    }

    /// The cached variant's uniform boundary, averaged over `k` updates.
    fn cached_avg<S: PeriodScheme>(seed: &[u8; 32], k: u32) -> String {
        let (mut sk, _) = CachedSum::<S, 6>::keygen(seed);
        let start = Instant::now();
        for _ in 0..k {
            sk.update().unwrap();
        }
        dur(start.elapsed() / k)
    }

    // Sign/verify/keygen for one construction; 200 signatures stay well
    // under a hash-based leaf's 1024 one-time keys.
    // KES_ONLY=<substring> runs only matching report rows, skipping Criterion.
    let only = std::env::var("KES_ONLY").ok();
    let selected = |name: &str| only.as_deref().map_or(true, |f| name.contains(f));
    macro_rules! row {
        ($name:expr, $ty:ty, $worst:expr, $cached:expr) => {{
            if selected($name) {
                println!("Measuring {}...", $name);
                let start = Instant::now();
                let (mut sk, pk) = <$ty>::keygen(&seed);
                let keygen = start.elapsed();
                let sig = sk.sign_slot(0, b"header");
                assert!(<$ty>::verify_slot(&pk, 0, 0, b"header", &sig));
                let n = 200u32;
                let start = Instant::now();
                for slot in 1..=n {
                    std::hint::black_box(sk.sign_slot(slot, b"header"));
                }
                let sign = start.elapsed() / n;
                let start = Instant::now();
                for _ in 0..n {
                    std::hint::black_box(<$ty>::verify_slot(&pk, 0, 0, b"header", &sig));
                }
                let verify = start.elapsed() / n;
                println!(
                    "{:<34} {:>9} {:>9} {:>9} {:>9} {:>12} {:>12}",
                    $name,
                    <$ty>::sig_bytes(&sig).len(),
                    dur(sign),
                    dur(verify),
                    dur(keygen),
                    $worst,
                    $cached
                );
            }
        }};
    }

    row!(
        "Ed25519 / Sum6",
        Sum6<Ed25519Leaf>,
        sum5_worst::<Ed25519Leaf>(&seed),
        cached_avg::<Ed25519Leaf>(&seed, 63)
    );
    row!(
        "Ed25519 / HashedCompactSum6",
        HashedCompactSum6<Ed25519Leaf>,
        hcsum5_worst::<Ed25519Leaf>(&seed),
        cached_avg::<pq_kes::leaf::Hashed<Ed25519Leaf>>(&seed, 63)
    );
    #[cfg(feature = "mldsa")]
    {
        use pq_kes::leaf::{Hashed, MlDsa44Leaf};
        use pq_kes::merkle::Merkle6;

        row!(
            "ML-DSA-44 / Sum6",
            Sum6<MlDsa44Leaf>,
            sum5_worst::<MlDsa44Leaf>(&seed),
            cached_avg::<MlDsa44Leaf>(&seed, 63)
        );
        row!(
            "ML-DSA-44 hashed / Sum6",
            Sum6<Hashed<MlDsa44Leaf>>,
            sum5_worst::<Hashed<MlDsa44Leaf>>(&seed),
            cached_avg::<Hashed<MlDsa44Leaf>>(&seed, 63)
        );
        row!(
            "ML-DSA-44 / HashedCompactSum6",
            HashedCompactSum6<MlDsa44Leaf>,
            hcsum5_worst::<MlDsa44Leaf>(&seed),
            cached_avg::<Hashed<MlDsa44Leaf>>(&seed, 63)
        );

        if selected("ML-DSA-44 / Merkle6") {
            // The Merkle tree keeps its public structure too: evolution is one
            // leaf keygen, uniform.
            let start = Instant::now();
            let (mut sk, pk) = Merkle6::<MlDsa44Leaf>::keygen(&seed);
            let keygen = start.elapsed();
            let sig = sk.sign(b"header");
            let n = 200u32;
            let start = Instant::now();
            for _ in 0..n {
                std::hint::black_box(sk.sign(b"header"));
            }
            let sign = start.elapsed() / n;
            let start = Instant::now();
            for _ in 0..n {
                std::hint::black_box(Merkle6::<MlDsa44Leaf>::verify(&pk, 0, b"header", &sig));
            }
            let verify = start.elapsed() / n;
            let start = Instant::now();
            for _ in 0..63 {
                sk.update().unwrap();
            }
            let uniform = start.elapsed() / 63;
            println!(
                "{:<34} {:>9} {:>9} {:>9} {:>9} {:>12} {:>12}",
                "ML-DSA-44 / Merkle6",
                Merkle6::<MlDsa44Leaf>::sig_bytes(&sig).len(),
                dur(sign),
                dur(verify),
                dur(keygen),
                dur(uniform),
                "-"
            );
        }
    }

    row!(
        "LMS W=4 / Sum6",
        SumLms4,
        sum5_worst::<Lms<4, 10>>(&seed),
        cached_avg::<Lms<4, 10>>(&seed, 8)
    );
    row!(
        "LMS W=4 / HashedCompactSum6",
        HashedCompactSum6<Lms<4, 10>>,
        hcsum5_worst::<Lms<4, 10>>(&seed),
        cached_avg::<pq_kes::leaf::Hashed<Lms<4, 10>>>(&seed, 8)
    );
    row!(
        "LMS W=8 / Sum6",
        SumLms8,
        sum5_worst::<Lms<8, 10>>(&seed),
        cached_avg::<Lms<8, 10>>(&seed, 1)
    );
    row!(
        "LMS W=8 / HashedCompactSum6",
        HashedCompactSum6<Lms<8, 10>>,
        hcsum5_worst::<Lms<8, 10>>(&seed),
        cached_avg::<pq_kes::leaf::Hashed<Lms<8, 10>>>(&seed, 1)
    );
    {
        use pq_kes::fd24::{Aa1, Bb18, Bb6, Cc9, Fd24};
        use pq_kes::leaf::Hashed;
        use pq_kes::sum_compact::HashedCompactSum6;
        // Stateless reduced-budget SLH-DSA leaves (FD24 2^10 sets): the
        // top hypertree tree is cached at keygen, so signing is the FORS
        // instance plus one WOTS leaf. Fewer cached boundaries measured
        // because each is a full leaf keygen.
        row!(
            "SLH-DSA cc-9 / Sum6",
            Sum6<Fd24<Cc9>>,
            sum5_worst::<Fd24<Cc9>>(&seed),
            cached_avg::<Fd24<Cc9>>(&seed, 4)
        );
        row!(
            "SLH-DSA cc-9 / HashedCompactSum6",
            HashedCompactSum6<Fd24<Cc9>>,
            hcsum5_worst::<Fd24<Cc9>>(&seed),
            cached_avg::<Hashed<Fd24<Cc9>>>(&seed, 4)
        );
        row!(
            "SLH-DSA bb-6 / HashedCompactSum6",
            HashedCompactSum6<Fd24<Bb6>>,
            hcsum5_worst::<Fd24<Bb6>>(&seed),
            cached_avg::<Hashed<Fd24<Bb6>>>(&seed, 8)
        );
        row!(
            "SLH-DSA bb-18 / HashedCompactSum6",
            HashedCompactSum6<Fd24<Bb18>>,
            hcsum5_worst::<Fd24<Bb18>>(&seed),
            cached_avg::<Hashed<Fd24<Bb18>>>(&seed, 8)
        );
        row!(
            "SLH-DSA aa-1 / HashedCompactSum6",
            HashedCompactSum6<Fd24<Aa1>>,
            hcsum5_worst::<Fd24<Aa1>>(&seed),
            cached_avg::<Hashed<Fd24<Aa1>>>(&seed, 8)
        );
        // Slot-indexed one-time leaves (target-sum WOTS+C, n = 16): the
        // flat 2^17 tree and the two-layer variants. The benchmark supplies
        // explicit offsets, so the 200 signatures use consecutive slots.
        use pq_kes::slot_ots::SlotXmss;
        row!(
            "slot-XMSS 7+10 / HashedCompactSum6",
            HashedCompactSum6<SlotXmss<true, 7>>,
            hcsum5_worst::<SlotXmss<true, 7>>(&seed),
            cached_avg::<Hashed<SlotXmss<true, 7>>>(&seed, 8)
        );
        row!(
            "slot-XMSS 10+7 / HashedCompactSum6",
            HashedCompactSum6<SlotXmss<true, 10>>,
            hcsum5_worst::<SlotXmss<true, 10>>(&seed),
            cached_avg::<Hashed<SlotXmss<true, 10>>>(&seed, 8)
        );
        row!(
            "slot-XMSS 12+5 / HashedCompactSum6",
            HashedCompactSum6<SlotXmss<true, 12>>,
            hcsum5_worst::<SlotXmss<true, 12>>(&seed),
            cached_avg::<Hashed<SlotXmss<true, 12>>>(&seed, 8)
        );
        row!(
            "slot-XMSS h17 / HashedCompactSum6",
            HashedCompactSum6<SlotXmss<false>>,
            hcsum5_worst::<SlotXmss<false>>(&seed),
            cached_avg::<Hashed<SlotXmss<false>>>(&seed, 2)
        );

        // The window step: the two-tree signer builds a window's subtree
        // (2^bottom one-time keys, their tree, the top layer's signature on
        // the root) when the slot clock enters the window, off the signing
        // path. Time that step at 50 windows spread over the period, then
        // sign one header per prepared window so the sign figure carries no
        // subtree work. Leaf level: the composition adds microseconds.
        fn window<const TOP: u32>() -> String {
            let (mut sk, pk) = SlotXmss::<true, TOP>::keygen(&[1u8; 32]);
            let n = 50u32;
            let mut prep = std::time::Duration::ZERO;
            let mut sign = std::time::Duration::ZERO;
            for i in 0..n {
                let slot = i * (pq_kes::slot_ots::SLOTS_PER_PERIOD / n) + 3;
                let start = Instant::now();
                SlotXmss::<true, TOP>::prepare(&mut sk, slot);
                prep += start.elapsed();
                let start = Instant::now();
                let sig = SlotXmss::<true, TOP>::sign_slot(&mut sk, slot, b"header");
                sign += start.elapsed();
                assert!(SlotXmss::<true, TOP>::verify_slot(&pk, slot, b"header", &sig));
            }
            format!("window step {:.1?}, sign in a prepared window {:.1?}", prep / n, sign / n)
        }
        for (name, f) in [
            ("slot-XMSS 7+10", window::<7> as fn() -> String),
            ("slot-XMSS 10+7", window::<10>),
            ("slot-XMSS 12+5", window::<12>),
        ] {
            if selected(&format!("{name} window")) {
                println!("{name}: {}", f());
            }
        }
        // Slot-indexed LMS: RFC 8554 machinery at the non-RFC height 17.
        use pq_kes::slot_lms::SlotLms;
        row!(
            "slot-LMS h17 W=4 / HashedCompactSum6",
            HashedCompactSum6<SlotLms<4>>,
            hcsum5_worst::<SlotLms<4>>(&seed),
            cached_avg::<Hashed<SlotLms<4>>>(&seed, 1)
        );
        // Like for like with slot-XMSS: RFC 9708's SHA-256/192 width, then
        // the same 16-byte width slot-XMSS uses.
        row!(
            "slot-LMS/192 h17 W=4 / HashedCompactSum6",
            HashedCompactSum6<SlotLms<4, 24>>,
            hcsum5_worst::<SlotLms<4, 24>>(&seed),
            cached_avg::<Hashed<SlotLms<4, 24>>>(&seed, 1)
        );
        row!(
            "slot-LMS/128 h17 W=4 / HashedCompactSum6",
            HashedCompactSum6<SlotLms<4, 16>>,
            hcsum5_worst::<SlotLms<4, 16>>(&seed),
            cached_avg::<Hashed<SlotLms<4, 16>>>(&seed, 1)
        );
    }

    row!(
        "XMSS / Sum6",
        SumXmss,
        sum5_worst::<Xmss<10>>(&seed),
        cached_avg::<Xmss<10>>(&seed, 4)
    );
    row!(
        "XMSS / HashedCompactSum6",
        HashedCompactSum6<Xmss<10>>,
        hcsum5_worst::<Xmss<10>>(&seed),
        cached_avg::<pq_kes::leaf::Hashed<Xmss<10>>>(&seed, 4)
    );

    // The single tree keeps its whole public structure, so evolution is a
    // seed hash: uniform, measured as the average over all its boundaries.
    if selected("XMSS, single tree") {
        let start = Instant::now();
        let (mut sk, pk) = Single::keygen(&seed);
        let keygen = start.elapsed();
        let sig = sk.sign(b"header");
        let n = 200u32;
        let start = Instant::now();
        for _ in 0..n {
            std::hint::black_box(sk.sign_with_leaf(0, b"header"));
        }
        let sign = start.elapsed() / n;
        let start = Instant::now();
        for _ in 0..n {
            std::hint::black_box(Single::verify(&pk, 0, b"header", &sig));
        }
        let verify = start.elapsed() / n;
        let start = Instant::now();
        for _ in 0..63 {
            sk.update().unwrap();
        }
        let uniform = start.elapsed() / 63;
        println!(
            "{:<34} {:>9} {:>9} {:>9} {:>9} {:>12} {:>12}",
            "XMSS, single tree",
            Single::sig_bytes(&sig).len(),
            dur(sign),
            dur(verify),
            dur(keygen),
            dur(uniform),
            "-"
        );
    }

    if selected("cached XMSS / Sum6") {
        // The compact-form startup rebuild, unchanged from before.
        let (mut sk, pk) = CachedXmss::keygen(&seed);
        for _ in 0..32 {
            sk.update().unwrap();
        }
        let start = Instant::now();
        let compact = sk.save_compact();
        let (loaded, root) = CachedXmss::load(&compact);
        let load = start.elapsed();
        assert_eq!(root, pk);
        drop(loaded);
        println!("\ncached XMSS / Sum6: compact load at period 32 in {load:.1?}");
    }
    println!();
}

fn bench(c: &mut Criterion) {
    report_sizes();
    if std::env::var_os("KES_ONLY").is_some() {
        return;
    }

    let seed = [1u8; 32];
    let (mut sk, pk) = Sum6::<Ed25519Leaf>::keygen(&seed);
    let sig = sk.sign(b"header");

    c.bench_function("ed25519/sum6/keygen", |b| {
        b.iter(|| Sum6::<Ed25519Leaf>::keygen(&seed))
    });
    c.bench_function("ed25519/sum6/sign", |b| b.iter(|| sk.sign(b"header")));
    c.bench_function("ed25519/sum6/verify", |b| {
        b.iter(|| Sum6::<Ed25519Leaf>::verify(&pk, 0, b"header", &sig))
    });
    // Evolution cost depends on the period: most boundaries update one child
    // in place, but the half-life boundary regenerates the whole right
    // subtree from its seed. Keygen runs as setup, outside the measurement.
    c.bench_function("ed25519/sum6/evolve-first", |b| {
        b.iter_batched(
            || Sum6::<Ed25519Leaf>::keygen(&seed).0,
            |mut sk| sk.update().unwrap(),
            BatchSize::SmallInput,
        )
    });
    c.bench_function("ed25519/sum6/evolve-worst", |b| {
        b.iter_batched(
            || {
                let (mut sk, _) = Sum6::<Ed25519Leaf>::keygen(&seed);
                for _ in 0..31 {
                    sk.update().unwrap();
                }
                sk
            },
            // Period 31 -> 32: the root's right child is expanded from its
            // stored seed, a keygen over half the periods.
            |mut sk| sk.update().unwrap(),
            BatchSize::SmallInput,
        )
    });

    #[cfg(feature = "mldsa")]
    {
        use pq_kes::leaf::MlDsa44Leaf;
        use pq_kes::merkle::Merkle6;

        let (mut sk, pk) = Sum6::<MlDsa44Leaf>::keygen(&seed);
        let sig = sk.sign(b"header");
        c.bench_function("mldsa/sum6/sign", |b| b.iter(|| sk.sign(b"header")));
        c.bench_function("mldsa/sum6/verify", |b| {
            b.iter(|| Sum6::<MlDsa44Leaf>::verify(&pk, 0, b"header", &sig))
        });

        let (mut sk, pk) = Merkle6::<MlDsa44Leaf>::keygen(&seed);
        let sig = sk.sign(b"header");
        c.bench_function("mldsa/merkle6/keygen", |b| {
            b.iter(|| Merkle6::<MlDsa44Leaf>::keygen(&seed))
        });
        c.bench_function("mldsa/merkle6/sign", |b| b.iter(|| sk.sign(b"header")));
        c.bench_function("mldsa/merkle6/verify", |b| {
            b.iter(|| Merkle6::<MlDsa44Leaf>::verify(&pk, 0, b"header", &sig))
        });
        // No evolve benchmark: advancing a period costs one leaf key
        // generation, which is keygen divided by the period count, and a
        // criterion loop would exhaust the 64 periods long before it settled.
    }
}

fn bench_hash_based(c: &mut Criterion) {
    if std::env::var_os("KES_ONLY").is_some() {
        return;
    }
    // Key generation computes every leaf, so build once and reuse.
    let (mut sk, pk) = Single::keygen(&[2u8; 32]);
    let sig = sk.sign(b"header");
    let sk = sk; // no further state changes needed

    // Leaves are one-time, so measure the computation without spending them.
    c.bench_function("single/sign", |b| {
        b.iter(|| sk.sign_with_leaf(0, b"header"))
    });
    c.bench_function("single/verify", |b| {
        b.iter(|| Single::verify(&pk, 0, b"header", &sig))
    });

    let (mut sk, pk) = SumXmss::keygen(&[2u8; 32]);
    let sig = sk.sign(b"header");
    // The leaf owns the cost; the composition adds twelve public-key copies.
    let (leaf_sk, _) = <Xmss<10> as pq_kes::leaf::PeriodScheme>::keygen(&[3u8; 32]);
    c.bench_function("sum-xmss/sign", |b| {
        b.iter(|| leaf_sk.sign_at(0, b"header"))
    });
    c.bench_function("sum-xmss/verify", |b| {
        b.iter(|| SumXmss::verify(&pk, 0, b"header", &sig))
    });

    let (mut sk, pk) = SumLms4::keygen(&[3u8; 32]);
    let sig = sk.sign(b"header");
    let (leaf_sk, _) = <Lms<4, 10> as pq_kes::leaf::PeriodScheme>::keygen(&[4u8; 32]);
    c.bench_function("sum-lms4/sign", |b| {
        b.iter(|| leaf_sk.sign_at(0, b"header"))
    });
    c.bench_function("sum-lms4/verify", |b| {
        b.iter(|| SumLms4::verify(&pk, 0, b"header", &sig))
    });

    let (mut sk, pk) = SumLms8::keygen(&[3u8; 32]);
    let sig = sk.sign(b"header");
    let (leaf_sk, _) = <Lms<8, 10> as pq_kes::leaf::PeriodScheme>::keygen(&[4u8; 32]);
    c.bench_function("sum-lms8/sign", |b| {
        b.iter(|| leaf_sk.sign_at(0, b"header"))
    });
    c.bench_function("sum-lms8/verify", |b| {
        b.iter(|| SumLms8::verify(&pk, 0, b"header", &sig))
    });
}

criterion_group!(benches, bench, bench_hash_based);
criterion_main!(benches);
