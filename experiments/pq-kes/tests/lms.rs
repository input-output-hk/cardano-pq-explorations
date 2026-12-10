//! LMS as the leaf scheme of the sum composition, and byte-conformance of
//! the verifier against RFC 8554's own test vector.

use pq_kes::lms::Lms;
use pq_kes::sum::{Kes, Sum2, Sum6};
use pq_kes::sum_cached::CachedSum;

/// 4 periods of 32 one-time signatures, W = 4. H = 5 is the smallest height
/// RFC 8554 assigns a typecode.
type SmallW4 = Sum2<Lms<4, 5>>;
/// The same at W = 8.
type SmallW8 = Sum2<Lms<8, 5>>;

/// The verifier against RFC 8554 Appendix F, Test Case 2, level 0: an
/// `LMS_SHA256_M32_H10 / LMOTS_SHA256_N32_W4` signature — exactly the
/// deployment geometry — over the serialized level-1 public key. The vector
/// is parsed from its transcription in `hash-sigs-plutus`, which was itself
/// checked against the RFC, so a typo cannot enter here independently.
#[test]
fn verify_is_byte_conformant_to_rfc_8554_appendix_f() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hash-sigs-plutus/lib/vectors_lms_reference.ak"
    );
    let text = std::fs::read_to_string(path)
        .expect("RFC 8554 Appendix F vector: experiments/hash-sigs-plutus must be checked out");

    let field = |name: &str| -> Vec<u8> {
        let at = text
            .find(&format!("pub const {name}"))
            .unwrap_or_else(|| panic!("constant {name} not found"));
        let start = text[at..].find("#\"").expect("hex literal") + at + 2;
        let end = text[start..].find('"').expect("closing quote") + start;
        let hex = &text[start..end];
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    };

    let msg = field("msg");
    let c = field("c");
    let y = field("y");
    let ident = field("ident");
    let root = field("root");
    let auth = field("path");
    assert_eq!((msg.len(), c.len(), y.len()), (56, 32, 67 * 32));
    assert_eq!((ident.len(), root.len(), auth.len()), (16, 32, 10 * 32));

    // Assemble the RFC wire formats: pk = lmstype || otstype || I || T[1],
    // sig = q || (otstype || C || y) || lmstype || path.
    let mut pk = 6u32.to_be_bytes().to_vec();
    pk.extend_from_slice(&3u32.to_be_bytes());
    pk.extend_from_slice(&ident);
    pk.extend_from_slice(&root);

    let mut sig = 3u32.to_be_bytes().to_vec(); // q = 3
    sig.extend_from_slice(&3u32.to_be_bytes());
    sig.extend_from_slice(&c);
    sig.extend_from_slice(&y);
    sig.extend_from_slice(&6u32.to_be_bytes());
    sig.extend_from_slice(&auth);

    assert!(Lms::<4, 10>::verify_bytes(&pk, &msg, &sig));

    // Any tampering must fail: message, signature body, public key.
    let mut bad = msg.clone();
    bad[0] ^= 1;
    assert!(!Lms::<4, 10>::verify_bytes(&pk, &bad, &sig));

    let mut bad = sig.clone();
    bad[100] ^= 1;
    assert!(!Lms::<4, 10>::verify_bytes(&pk, &msg, &bad));

    let mut bad = pk.clone();
    bad[30] ^= 1;
    assert!(!Lms::<4, 10>::verify_bytes(&bad, &msg, &sig));
}

#[test]
fn signs_and_verifies_across_periods_at_both_widths() {
    let (mut sk4, pk4) = SmallW4::keygen(&[5u8; 32]);
    let (mut sk8, pk8) = SmallW8::keygen(&[5u8; 32]);

    for period in 0..4 {
        for i in 0..4 {
            let msg = format!("header {period}/{i}");
            let a = sk4.sign(msg.as_bytes());
            let b = sk8.sign(msg.as_bytes());
            assert!(SmallW4::verify(&pk4, period, msg.as_bytes(), &a));
            assert!(SmallW8::verify(&pk8, period, msg.as_bytes(), &b));
            assert!(!SmallW4::verify(&pk4, period, b"other", &a));
        }
        if period < 3 {
            sk4.update().unwrap();
            sk8.update().unwrap();
        }
    }

    assert!(sk4.update().is_err(), "exhausted after the last period");
}

/// A stateful leaf must survive the compact round trip with its one-time
/// counter intact, exactly as the XMSS leaf does.
#[test]
fn a_reloaded_leaf_does_not_reuse_one_time_keys() {
    type Cached = CachedSum<Lms<4, 5>, 2>;
    let (mut sk, pk) = Cached::keygen(&[9u8; 32]);
    let a = sk.sign(b"one");
    let b = sk.sign(b"two");
    assert_eq!((a.inner.q, b.inner.q), (0, 1));

    let compact = sk.save_compact();
    assert_eq!(compact.spent, 2);
    let (mut loaded, root) = Cached::load(&compact);
    assert_eq!(root, pk);

    let c = loaded.sign(b"three");
    assert_eq!(c.inner.q, 2, "counter reset on reload");
    assert!(Cached::verify(&pk, 0, b"three", &c));
}

#[test]
fn sizes_match_the_rfc_arithmetic() {
    // RFC 8554 §5.4: 4 + (4 + 32 + p*32) + 4 + h*32.
    let (mut sk, _pk) = SmallW4::keygen(&[7u8; 32]);
    let inner = 4 + (4 + 32 + 67 * 32) + 4 + 5 * 32;
    assert_eq!(
        SmallW4::sig_bytes(&sk.sign(b"header")).len(),
        inner + 2 * 56 + 2 * 32
    );

    let (mut sk, _pk) = SmallW8::keygen(&[7u8; 32]);
    let inner = 4 + (4 + 32 + 34 * 32) + 4 + 5 * 32;
    assert_eq!(
        SmallW8::sig_bytes(&sk.sign(b"header")).len(),
        inner + 2 * 56 + 2 * 32
    );

    // At the deployment geometry, Sum6 over H = 10 trees:
    let w4 = (4 + (4 + 32 + 67 * 32) + 4 + 10 * 32) + 2 * 56 + 5 * 2 * 32;
    let w8 = (4 + (4 + 32 + 34 * 32) + 4 + 10 * 32) + 2 * 56 + 5 * 2 * 32;
    assert_eq!(w4, 2940);
    assert_eq!(w8, 1884);
    let _ = Sum6::<Lms<4, 10>>::PERIODS; // the aliases exist
}
