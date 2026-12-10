//! The generic sum composition must reproduce mainnet's `Sum6KES` when
//! instantiated with an Ed25519 leaf. If it does, the ML-DSA numbers from the
//! same code can be trusted, and any size difference is attributable to the
//! leaf alone.

use pq_kes::leaf::Ed25519Leaf;
use pq_kes::sum::{Kes, Sum6};

#[test]
fn sum6_over_ed25519_has_64_periods() {
    assert_eq!(Sum6::<Ed25519Leaf>::PERIODS, 64);
}

#[test]
fn sum6_over_ed25519_signature_is_448_bytes() {
    let seed = [7u8; 32];
    let (mut sk, _pk) = Sum6::<Ed25519Leaf>::keygen(&seed);
    let sig = sk.sign(b"header");

    // 64 B Ed25519 signature + 6 levels x 2 x 32 B public keys.
    assert_eq!(Sum6::<Ed25519Leaf>::sig_bytes(&sig).len(), 448);
}

#[test]
fn signs_and_verifies_in_every_period() {
    let seed = [9u8; 32];
    let (mut sk, pk) = Sum6::<Ed25519Leaf>::keygen(&seed);

    for period in 0..64 {
        let msg = format!("header at period {period}");
        let sig = sk.sign(msg.as_bytes());
        assert!(
            Sum6::<Ed25519Leaf>::verify(&pk, period, msg.as_bytes(), &sig),
            "period {period} failed to verify"
        );
        // A signature must not verify against the wrong period.
        assert!(!Sum6::<Ed25519Leaf>::verify(&pk, (period + 1) % 64, msg.as_bytes(), &sig));

        if period < 63 {
            sk.update().expect("evolve");
        }
    }

    assert!(sk.update().is_err(), "key should be exhausted after 64 periods");
}

#[cfg(feature = "mldsa")]
#[test]
fn sum6_over_mldsa_size() {
    use pq_kes::leaf::MlDsa44Leaf;

    let seed = [3u8; 32];
    let (mut sk, pk) = Sum6::<MlDsa44Leaf>::keygen(&seed);
    let sig = sk.sign(b"header");
    assert!(Sum6::<MlDsa44Leaf>::verify(&pk, 0, b"header", &sig));

    // 2420 B ML-DSA signature + one innermost pair of 1312 B public keys +
    // five upper levels of 32 B pairs, so about 5.4 KB (PQ-PRAOS §2b).
    let len = Sum6::<MlDsa44Leaf>::sig_bytes(&sig).len();
    assert_eq!(len, 2420 + 2 * 1312 + 5 * 2 * 32);
}
