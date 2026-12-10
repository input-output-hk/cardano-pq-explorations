//! The hashed-pk leaf wrapper: the Merkle construction's idea inside the
//! untouched sum composition.

use pq_kes::leaf::{Ed25519Leaf, Hashed};
use pq_kes::sum::{Kes, Sum3, Sum6};

/// 8 periods over the wrapped Ed25519 leaf. Ed25519 is the wrong leaf to
/// wrap (its pk is 32 B, under the 64 B break-even), but it exercises the
/// wrapper cheaply and pins the size arithmetic.
type Small = Sum3<Hashed<Ed25519Leaf>>;

#[test]
fn signs_and_verifies_in_every_period() {
    let (mut sk, pk) = Small::keygen(&[5u8; 32]);
    for period in 0..8 {
        let msg = format!("header {period}");
        let sig = sk.sign(msg.as_bytes());
        assert!(Small::verify(&pk, period, msg.as_bytes(), &sig));
        assert!(!Small::verify(&pk, (period + 1) % 8, msg.as_bytes(), &sig));
        if period < 7 {
            sk.update().unwrap();
        }
    }
    assert!(sk.update().is_err());
}

/// A signature carrying a substituted public key must fail the commitment
/// check even if the inner signature verifies under that key.
#[test]
fn a_substituted_public_key_fails_the_commitment() {
    let (mut sk, pk) = Small::keygen(&[6u8; 32]);
    let (mut other, _) = Small::keygen(&[7u8; 32]);

    let mut sig = sk.sign(b"header");
    let foreign = other.sign(b"header");
    // Swap in the foreign leaf wholesale: its inner signature verifies under
    // its own key, but the commitment carried up the tree is ours.
    sig.inner.inner.inner = foreign.inner.inner.inner;
    assert!(!Small::verify(&pk, 0, b"header", &sig));
}

#[test]
fn wrapped_ed25519_size_matches_the_arithmetic() {
    // Inner sig (64) + pk' (32) at the leaf, two 32 B hashes at the innermost
    // level, 32 B pairs above: the wrapper *loses* 32 B for Ed25519, since
    // its pk is under the 64 B break-even.
    let (mut sk, _pk) = Small::keygen(&[8u8; 32]);
    let len = Small::sig_bytes(&sk.sign(b"header")).len();
    assert_eq!(len, (64 + 32) + 2 * 32 + 2 * 2 * 32);
    let plain = 64 + 3 * 2 * 32;
    assert_eq!(len, plain + 32);
}

#[cfg(feature = "mldsa")]
#[test]
fn wrapped_mldsa_recovers_most_of_the_merkle_gap() {
    use pq_kes::leaf::MlDsa44Leaf;
    type Wrapped = Sum6<Hashed<MlDsa44Leaf>>;

    let (mut sk, pk) = Wrapped::keygen(&[9u8; 32]);
    let sig = sk.sign(b"header");
    assert!(Wrapped::verify(&pk, 0, b"header", &sig));

    // (2420 + 1312) at the leaf + 2 x 32 innermost + 5 x 2 x 32 above:
    // 4116 B, against 5364 plain and 3924 for the Merkle candidate. The
    // remaining 192 B is the sum's pair-versus-sibling overhead.
    let len = Wrapped::sig_bytes(&sig).len();
    assert_eq!(len, (2420 + 1312) + 2 * 32 + 5 * 2 * 32);
    assert_eq!(len, 4116);
}
