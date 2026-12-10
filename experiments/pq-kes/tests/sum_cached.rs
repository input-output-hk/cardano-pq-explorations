//! The cached sum composition must be the nested one with a better update:
//! same public key, same signature bytes, cheaper boundaries, and a compact
//! form that rebuilds at load.

use pq_kes::leaf::Ed25519Leaf;
use pq_kes::sum::{Kes, Sum3};
use pq_kes::sum_cached::CachedSum;
use pq_kes::xmss::Xmss;

/// 8 Ed25519 periods, small enough to exhaust.
type Cached = CachedSum<Ed25519Leaf, 3>;
/// 4 periods of 4 XMSS one-time signatures each.
type CachedXmss = CachedSum<Xmss<2>, 2>;

/// The whole point of the variant: it changes when work happens, not what
/// goes on the wire. Same seed must give the same public key and, Ed25519
/// signing being deterministic, byte-identical signatures in every period.
#[test]
fn matches_the_nested_composition_byte_for_byte() {
    let seed = [5u8; 32];
    let (mut nested, nested_pk) = Sum3::<Ed25519Leaf>::keygen(&seed);
    let (mut cached, cached_pk) = Cached::keygen(&seed);

    assert_eq!(
        Sum3::<Ed25519Leaf>::pk_bytes(&nested_pk),
        cached_pk.to_vec()
    );

    for period in 0..8 {
        let msg = format!("header at period {period}");
        let a = Sum3::<Ed25519Leaf>::sig_bytes(&nested.sign(msg.as_bytes()));
        let b = Cached::sig_bytes(&cached.sign(msg.as_bytes()));
        assert_eq!(a, b, "signature bytes diverged at period {period}");

        if period < 7 {
            nested.update().unwrap();
            cached.update().unwrap();
        }
    }

    assert!(cached.update().is_err(), "exhausted after the last period");
}

#[test]
fn signs_and_verifies_in_every_period() {
    let (mut sk, pk) = Cached::keygen(&[6u8; 32]);
    for period in 0..8 {
        let msg = format!("header {period}");
        let sig = sk.sign(msg.as_bytes());
        assert!(Cached::verify(&pk, period, msg.as_bytes(), &sig));
        assert!(!Cached::verify(&pk, (period + 1) % 8, msg.as_bytes(), &sig));
        if period < 7 {
            sk.update().unwrap();
        }
    }
}

#[test]
fn works_over_an_xmss_leaf() {
    let (mut sk, pk) = CachedXmss::keygen(&[7u8; 32]);
    for period in 0..4 {
        for i in 0..4 {
            let msg = format!("header {period}/{i}");
            let sig = sk.sign(msg.as_bytes());
            assert!(CachedXmss::verify(&pk, period, msg.as_bytes(), &sig));
        }
        if period < 3 {
            sk.update().unwrap();
        }
    }
}

/// Saving and loading at every period must reproduce the public key and
/// leave the key indistinguishable from one that was never serialized.
#[test]
fn compact_round_trip_at_every_period() {
    let seed = [8u8; 32];
    let (mut sk, pk) = Cached::keygen(&seed);
    let (mut twin, _) = Cached::keygen(&seed);

    for period in 0..8 {
        let compact = sk.save_compact();
        let (mut loaded, root) = Cached::load(&compact);
        assert_eq!(root, pk, "root diverged at period {period}");

        // The loaded key must sign identically to the never-serialized twin.
        let msg = format!("header {period}");
        let a = Cached::sig_bytes(&twin.sign(msg.as_bytes()));
        let b = Cached::sig_bytes(&loaded.sign(msg.as_bytes()));
        assert_eq!(a, b, "loaded key diverged at period {period}");

        // And keep working past future boundaries.
        if period < 7 {
            loaded.update().unwrap();
            let sig = loaded.sign(b"after reload");
            assert!(Cached::verify(&pk, period + 1, b"after reload", &sig));

            sk.update().unwrap();
            twin.update().unwrap();
        }
    }
}

/// A stateful leaf must come back with its one-time counter intact: a reload
/// that reset it would reuse a spent key, which leaks the secret.
#[test]
fn a_reloaded_xmss_leaf_does_not_reuse_one_time_keys() {
    let (mut sk, pk) = CachedXmss::keygen(&[9u8; 32]);
    let a = sk.sign(b"one");
    let b = sk.sign(b"two");
    assert_eq!(a.inner.index, 0);
    assert_eq!(b.inner.index, 1);

    let compact = sk.save_compact();
    assert_eq!(compact.spent, 2);

    let (mut loaded, _) = CachedXmss::load(&compact);
    let c = loaded.sign(b"three");
    assert_eq!(c.inner.index, 2, "counter reset on reload");
    assert!(CachedXmss::verify(&pk, 0, b"three", &c));
}

#[test]
fn signature_size_matches_the_nested_composition() {
    // At the deployment geometry Sum6 over Xmss<10>: the 2500 B inner XMSS
    // signature, two 64 B leaf public keys, five 32 B hash pairs.
    assert_eq!((4 + 32 + (67 + 10) * 32) + 2 * 64 + 5 * 2 * 32, 2948);

    let (mut sk, _pk) = CachedXmss::keygen(&[10u8; 32]);
    let sig = CachedXmss::sig_bytes(&sk.sign(b"header"));
    assert_eq!(sig.len(), (4 + 32 + (67 + 2) * 32) + 2 * 64 + 2 * 32);
}

/// The cache can emit compact-form signatures too: instantiated over the
/// hashed leaf, its tree is the compact composition's tree, and
/// `sign_compact` must be byte-identical to `CompactSum` per period.
#[test]
fn compact_signatures_match_the_compact_composition() {
    use pq_kes::leaf::Hashed;
    use pq_kes::sum_compact::{CompactKes, HashedCompactSum3};
    type CachedC = CachedSum<Hashed<Ed25519Leaf>, 3>;

    let seed = [13u8; 32];
    let (mut cached, cached_pk) = CachedC::keygen(&seed);
    let (mut compact, compact_pk) = HashedCompactSum3::<Ed25519Leaf>::keygen(&seed);
    assert_eq!(
        cached_pk, compact_pk,
        "the cache's tree is the compact tree"
    );

    for period in 0..8 {
        let msg = format!("header {period}");
        let a = CachedC::compact_sig_bytes(&cached.sign_compact(msg.as_bytes()));
        let b = HashedCompactSum3::<Ed25519Leaf>::sig_bytes(&compact.sign(msg.as_bytes()));
        assert_eq!(a, b, "compact bytes diverged at period {period}");
        if period < 7 {
            cached.update().unwrap();
            compact.update().unwrap();
        }
    }
}

#[test]
fn prepared_evolution_matches_unprepared_and_saved_state() {
    type Cached = CachedSum<Ed25519Leaf, 6>;
    let (mut a, pk) = Cached::keygen(&[81; 32]);
    let (mut b, _) = Cached::keygen(&[81; 32]);
    for period in 0..64 {
        assert_eq!(
            Cached::sig_bytes(&a.sign(b"before")),
            Cached::sig_bytes(&b.sign(b"before"))
        );
        if period == 63 {
            assert!(a.prepare_next_slot(0).is_err());
            assert!(a.update().is_err());
            break;
        }
        let before = a.save_compact();
        a.prepare_next_slot(0).unwrap();
        a.prepare_next_slot(1).unwrap();
        let after = a.save_compact();
        assert_eq!(before.leaf_seed, after.leaf_seed);
        assert_eq!(before.rhs_seeds, after.rhs_seeds);
        assert_eq!(before.spent, after.spent);
        assert_eq!(a.period(), period);
        let (mut loaded, root) = Cached::load(&after);
        assert_eq!(root, pk);
        a.update().unwrap();
        b.update().unwrap();
        loaded.update().unwrap();
        let sig = a.sign(b"after");
        assert!(Cached::verify(&pk, period + 1, b"after", &sig));
        assert_eq!(
            Cached::sig_bytes(&sig),
            Cached::sig_bytes(&b.sign(b"after"))
        );
        assert_eq!(
            Cached::sig_bytes(&sig),
            Cached::sig_bytes(&loaded.sign(b"after"))
        );
        let state = a.save_compact();
        assert_ne!(state.leaf_seed, before.leaf_seed);
        for bit in 0..6 {
            assert_eq!(
                state.rhs_seeds[bit].is_some(),
                ((period + 1) >> bit) & 1 == 0
            );
        }
    }
}
