//! The compact sum composition: sibling-only signatures, recovery bottom-up.

use pq_kes::leaf::Ed25519Leaf;
use pq_kes::lms::Lms;
use pq_kes::sum_compact::{CompactKes, HashedCompactSum2, HashedCompactSum3, HashedCompactSum6};
use pq_kes::xmss::Xmss;

/// 8 periods over Ed25519.
type Small = HashedCompactSum3<Ed25519Leaf>;

#[test]
fn signs_and_verifies_in_every_period() {
    let (mut sk, pk) = Small::keygen(&[5u8; 32]);
    for period in 0..8 {
        let msg = format!("header {period}");
        let sig = sk.sign(msg.as_bytes());
        assert!(Small::verify(&pk, period, msg.as_bytes(), &sig));
        assert!(!Small::verify(&pk, (period + 1) % 8, msg.as_bytes(), &sig));
        assert!(!Small::verify(&pk, period, b"other", &sig));
        if period < 7 {
            sk.update().unwrap();
        }
    }
    assert!(sk.update().is_err(), "exhausted after the last period");
}

/// Recovery must authenticate, not just parse: a signature under a foreign
/// key recovers a different root and fails against ours.
#[test]
fn a_foreign_key_recovers_a_different_root() {
    let (mut sk, pk) = Small::keygen(&[6u8; 32]);
    let (mut other, other_pk) = Small::keygen(&[7u8; 32]);
    let sig = other.sign(b"header");
    assert!(Small::verify(&other_pk, 0, b"header", &sig));
    assert!(!Small::verify(&pk, 0, b"header", &sig));
    let _ = sk.sign(b"header");
}

/// Works over a stateful hash-based leaf, one-time keys spending as usual.
#[test]
fn works_over_hash_based_leaves() {
    type C = HashedCompactSum2<Xmss<2>>;
    let (mut sk, pk) = C::keygen(&[8u8; 32]);
    for period in 0..4 {
        for i in 0..4 {
            let msg = format!("header {period}/{i}");
            let sig = sk.sign(msg.as_bytes());
            assert!(C::verify(&pk, period, msg.as_bytes(), &sig));
        }
        if period < 3 {
            sk.update().unwrap();
        }
    }
}

/// The size law: `|sig'| + |pk'| + D * 32` for any leaf, since the leaf level
/// carries no commitment bytes (recovery recomputes it) and every level above
/// carries one 32-byte sibling.
#[test]
fn sizes_follow_the_compact_law() {
    // Ed25519 at full depth: 64 + 32 + 6 * 32 = 288, the size of
    // cardano-base's CompactSum6KES, which is implemented there but not what
    // mainnet runs (the Conway kes_signature is the plain Sum6's 448 B). Not
    // byte-compatible either: the commitment adds a hash layer its format
    // does not have.
    let (mut sk, _pk) = HashedCompactSum6::<Ed25519Leaf>::keygen(&[9u8; 32]);
    assert_eq!(
        HashedCompactSum6::<Ed25519Leaf>::sig_bytes(&sk.sign(b"header")).len(),
        64 + 32 + 6 * 32
    );

    // Small geometry over LMS, then the deployment formulas.
    type C = HashedCompactSum2<Lms<8, 5>>;
    let (mut sk, _pk) = C::keygen(&[10u8; 32]);
    let inner = 4 + (4 + 32 + 34 * 32) + 4 + 5 * 32;
    assert_eq!(
        C::sig_bytes(&sk.sign(b"header")).len(),
        inner + 56 + 2 * 32
    );

    // Deployment geometry, H = 10 leaves under HashedCompactSum6:
    let lms4 = (4 + (4 + 32 + 67 * 32) + 4 + 10 * 32) + 56 + 6 * 32;
    let lms8 = (4 + (4 + 32 + 34 * 32) + 4 + 10 * 32) + 56 + 6 * 32;
    let xmss = (4 + 32 + (67 + 10) * 32) + 64 + 6 * 32;
    assert_eq!(lms4, 2756);
    assert_eq!(lms8, 1700);
    assert_eq!(xmss, 2756);
}

/// CompactSum over the hashed ML-DSA leaf lands exactly on the Merkle
/// candidate's size, which is the subsumption claim made in the README.
#[cfg(feature = "mldsa")]
#[test]
fn compact_mldsa_equals_the_merkle_candidate() {
    use pq_kes::leaf::MlDsa44Leaf;
    type C = HashedCompactSum6<MlDsa44Leaf>;

    let (mut sk, pk) = C::keygen(&[11u8; 32]);
    let sig = sk.sign(b"header");
    assert!(C::verify(&pk, 0, b"header", &sig));
    assert_eq!(C::sig_bytes(&sig).len(), 2420 + 1312 + 6 * 32);
    assert_eq!(C::sig_bytes(&sig).len(), 3924);
}
