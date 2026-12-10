//! XMSS as the leaf scheme of the sum composition.

use pq_kes::leaf::PeriodScheme;
use pq_kes::sum::{Kes, Sum2, Sum6};
use pq_kes::xmss::Xmss;

/// 8 one-time keys per period, small enough to exhaust.
type Period = Xmss<3>;
/// 4 periods of 8 signatures.
type Small = Sum2<Period>;

#[test]
fn composes_like_any_other_leaf() {
    assert_eq!(Small::PERIODS, 4);
    assert_eq!(Sum6::<Period>::PERIODS, 64);
}

#[test]
fn signs_and_verifies_across_periods() {
    let (mut sk, pk) = Small::keygen(&[5u8; 32]);

    for period in 0..4 {
        for i in 0..8 {
            let msg = format!("header {period}/{i}");
            let sig = sk.sign(msg.as_bytes());
            assert!(
                Small::verify(&pk, period, msg.as_bytes(), &sig),
                "period {period} signature {i} failed"
            );
        }
        if period < 3 {
            sk.update().expect("evolve");
        }
    }

    assert!(sk.update().is_err(), "exhausted after the last period");
}

#[test]
fn a_signature_does_not_verify_for_another_period() {
    let (mut sk, pk) = Small::keygen(&[6u8; 32]);
    sk.update().unwrap();
    let sig = sk.sign(b"header");

    assert!(Small::verify(&pk, 1, b"header", &sig));
    assert!(!Small::verify(&pk, 0, b"header", &sig));
    assert!(!Small::verify(&pk, 2, b"header", &sig));
}

#[test]
fn a_tampered_message_fails() {
    let (mut sk, pk) = Small::keygen(&[7u8; 32]);
    let sig = sk.sign(b"header");
    assert!(!Small::verify(&pk, 0, b"other header", &sig));
}

/// The property this shape exists for: the leaf's own bytes are a complete
/// RFC 8391 XMSS signature, verifiable against `(root, SEED)` alone, with no
/// reference to the composition above it.
#[test]
fn a_period_verifies_as_a_standalone_xmss_key() {
    let (mut sk, pk) = Period::keygen(&[9u8; 32]);

    for i in 0..8 {
        let msg = format!("header {i}");
        let sig = Period::sign(&mut sk, msg.as_bytes());
        assert!(Period::verify(&pk, msg.as_bytes(), &sig));
        assert!(!Period::verify(&pk, b"something else", &sig));

        // `idx_sig || r || sig_ots || auth`, RFC 8391 §4.1.8's
        // `4 + n + (len + h) * n`.
        assert_eq!(Period::sig_bytes(&sig).len(), 4 + 32 + (67 + 3) * 32);
        assert_eq!(sig.index, i);
    }

    // The public key is root plus SEED, which is why the innermost level of
    // the composition carries 64 bytes per child rather than 32.
    assert_eq!(Period::pk_bytes(&pk).len(), 64);
}

#[test]
fn a_period_is_exhausted_after_its_one_time_keys() {
    let (mut sk, _pk) = Period::keygen(&[10u8; 32]);
    for i in 0..8 {
        let _ = Period::sign(&mut sk, format!("header {i}").as_bytes());
    }
    // The ninth would reuse a one-time key, which leaks the secret. The
    // composition never asks for it, because the period ends first.
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Period::sign(&mut sk, b"one too many")
    }))
    .is_err());
}

#[test]
fn signature_size_at_the_deployment_geometry() {
    // Small stand-in: 4 sum levels' worth of arithmetic with H = 3.
    let (mut sk, _pk) = Small::keygen(&[8u8; 32]);
    let len = Small::sig_bytes(&sk.sign(b"header")).len();
    // Two 64 B leaf public keys at the innermost level, then one level of
    // 32 B hash pairs above it.
    let inner = 4 + 32 + (67 + 3) * 32;
    assert_eq!(len, inner + 2 * 64 + 2 * 32);

    // At P = 6, H = 10: a 2500 B inner signature, two 64 B leaf public keys at
    // the innermost level, and 32 B hash pairs on the five levels above.
    assert_eq!(
        (4 + 32 + (67 + 10) * 32) + 2 * 64 + 5 * 2 * 32,
        2948,
        "256 B more than the single tree's 2692, the price of the conformance claim"
    );
}
