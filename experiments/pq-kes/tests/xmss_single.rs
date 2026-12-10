//! The hash-based candidate as a single tree.
//!
//! Small geometries here so the tests stay fast; the deployment shape
//! (P = 6, L = 10) is exercised by the benchmark.

use pq_kes::sum::Kes;
use pq_kes::xmss_single::XmssKes;

/// 4 periods of 8 signatures.
type Small = XmssKes<2, 3>;

#[test]
fn periods_and_capacity() {
    assert_eq!(Small::PERIODS, 4);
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
fn signature_does_not_verify_for_another_period() {
    let (mut sk, pk) = Small::keygen(&[6u8; 32]);
    sk.update().unwrap(); // now in period 1

    let sig = sk.sign(b"header");
    assert!(Small::verify(&pk, 1, b"header", &sig));

    // The slot fixes the block of leaves that may sign, so the same signature
    // must not pass as though it came from another period. This is the
    // property that keeps a compromised key from reaching backwards.
    assert!(!Small::verify(&pk, 0, b"header", &sig));
    assert!(!Small::verify(&pk, 2, b"header", &sig));
}

#[test]
fn a_tampered_message_fails() {
    let (mut sk, pk) = Small::keygen(&[7u8; 32]);
    let sig = sk.sign(b"header");
    assert!(!Small::verify(&pk, 0, b"other header", &sig));
}

#[test]
fn signature_length_matches_rfc_8391() {
    // RFC 8391 §4.1.8: `4 + n + (len + h) * n`, for the index, the message
    // randomizer, the WOTS+ signature and the auth path. 2^4 leaves rather
    // than 2^16 here, but the length depends only on the tree height and the
    // WOTS+ parameters, so the arithmetic has the same shape.
    type Tiny = XmssKes<2, 2>;
    let (mut sk, _pk) = Tiny::keygen(&[8u8; 32]);
    let sig = Tiny::sig_bytes(&sk.sign(b"header"));
    assert_eq!(sig.len(), 4 + 32 + (67 + 4) * 32);

    // At the deployment geometry P = 6, L = 10 the same formula gives:
    assert_eq!(4 + 32 + (67 + 16) * 32, 2692);
}

/// The randomizer is per-index, so two signatures from the same key carry
/// different `r`. Without it the message digest would be an unkeyed hash and
/// the scheme would rest on plain collision resistance.
#[test]
fn each_index_gets_its_own_randomizer() {
    let (mut sk, _pk) = Small::keygen(&[11u8; 32]);
    let a = sk.sign(b"header");
    let b = sk.sign(b"header");
    assert_ne!(a.r, b.r);
    assert_ne!(a.index, b.index);
}

/// The digest binds the index, so a signature cannot be relabelled to another
/// leaf even where the auth path would still reach the root.
#[test]
fn a_relabelled_index_fails() {
    let (mut sk, pk) = Small::keygen(&[12u8; 32]);
    let mut sig = sk.sign(b"header");
    assert!(Small::verify(&pk, 0, b"header", &sig));

    sig.index += 1;
    assert!(!Small::verify(&pk, 0, b"header", &sig));
}
