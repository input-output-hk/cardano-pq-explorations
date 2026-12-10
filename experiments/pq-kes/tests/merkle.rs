//! The Merkle tree over one-period keys (formerly a §2b candidate, subsumed).

use pq_kes::leaf::Ed25519Leaf;
use pq_kes::merkle::{Merkle6, MerkleKes};
use pq_kes::sum::Kes;

/// 8 periods, small enough to exhaust in a test.
type Small = MerkleKes<Ed25519Leaf, 3>;

#[test]
fn periods_and_capacity() {
    assert_eq!(Small::PERIODS, 8);
    assert_eq!(Merkle6::<Ed25519Leaf>::PERIODS, 64);
}

#[test]
fn signs_and_verifies_in_every_period() {
    let (mut sk, pk) = Small::keygen(&[5u8; 32]);

    for period in 0..8 {
        let msg = format!("header at period {period}");
        let sig = sk.sign(msg.as_bytes());
        assert!(
            Small::verify(&pk, period, msg.as_bytes(), &sig),
            "period {period} failed to verify"
        );
        if period < 7 {
            sk.update().expect("evolve");
        }
    }

    assert!(sk.update().is_err(), "exhausted after the last period");
}

/// The period selects the leaf, so the authentication path only reaches the
/// root at the period the signature was made in. This is what stops a
/// compromised key from reaching backwards.
#[test]
fn a_signature_does_not_verify_for_another_period() {
    let (mut sk, pk) = Small::keygen(&[6u8; 32]);
    sk.update().unwrap();
    let sig = sk.sign(b"header");

    assert!(Small::verify(&pk, 1, b"header", &sig));
    assert!(!Small::verify(&pk, 0, b"header", &sig));
    assert!(!Small::verify(&pk, 2, b"header", &sig));
    assert!(!Small::verify(&pk, 8, b"header", &sig), "past the last period");
}

#[test]
fn a_tampered_message_fails() {
    let (mut sk, pk) = Small::keygen(&[7u8; 32]);
    let sig = sk.sign(b"header");
    assert!(!Small::verify(&pk, 0, b"other header", &sig));
}

/// Substituting a public key the signer never committed to must fail at the
/// path rather than at the signature check.
#[test]
fn a_foreign_public_key_fails() {
    let (mut sk, pk) = Small::keygen(&[8u8; 32]);
    let (mut other, _) = Small::keygen(&[9u8; 32]);

    let mut sig = sk.sign(b"header");
    let foreign = other.sign(b"header");
    sig.vk = foreign.vk;
    sig.inner = foreign.inner;

    assert!(!Small::verify(&pk, 0, b"header", &sig));
}

#[test]
fn ed25519_signature_size() {
    // 64 B signature + 32 B public key + one 32 B sibling per level.
    let (mut sk, _pk) = Small::keygen(&[3u8; 32]);
    let sig = Small::sig_bytes(&sk.sign(b"header"));
    assert_eq!(sig.len(), 64 + 32 + 3 * 32);
}

#[cfg(feature = "mldsa")]
#[test]
fn mldsa_signature_size_matches_the_report() {
    use pq_kes::leaf::MlDsa44Leaf;

    let (mut sk, pk) = Merkle6::<MlDsa44Leaf>::keygen(&[4u8; 32]);
    let sig = sk.sign(b"header");
    assert!(Merkle6::<MlDsa44Leaf>::verify(&pk, 0, b"header", &sig));

    // 2420 B ML-DSA signature + one 1312 B public key + six 32 B siblings,
    // against 5364 B for the sum composition over the same leaf (§2b).
    let len = Merkle6::<MlDsa44Leaf>::sig_bytes(&sig).len();
    assert_eq!(len, 2420 + 1312 + 6 * 32);
    assert_eq!(len, 3924);
}
