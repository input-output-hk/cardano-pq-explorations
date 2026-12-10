//! SP 800-230 (128-24) support: the set's derived constants against the
//! draft's Table 1, plus a sign/verify roundtrip on a shrunken set with the
//! same shape (d = 1, w = 4) so the test stays fast.

use pq_sphincs::*;

#[test]
fn slh_dsa_128_24_matches_sp800_230_table_1() {
    let p = Params::slh_dsa_128_24();
    p.validate();
    assert_eq!(p.sig_bytes(), 3856);
    assert_eq!(p.pk_bytes(), 32);
    // m = 21: 18 digest bytes (k*a = 144 bits), 0 tree bytes (d = 1),
    // 3 leaf bytes (h' = 22).
    assert_eq!(p.fors_msg_bytes(), 18);
    assert_eq!(p.wots_len(), 64 + 4);
}

#[test]
fn w32_roundtrip() {
    // log2(w) = 5 does not divide 8 (the FD24 E-2 shape): exercises the
    // bit-stream base_2b path, including the zero-padded final chunk.
    let p = Params { n: 16, full_height: 8, d: 2, fors_height: 8, fors_trees: 8, w: 32 };
    p.validate();
    assert_eq!(p.wots_len(), 26 + 2);
    let seed: Vec<u8> = (0..p.seed_bytes() as u8).collect();
    let (pk, sk) = seed_keypair(&p, ThashMode::Sha2Simple, &seed);
    let msg = b"w32 bit-stream roundtrip";
    let sig = sign_detached(&p, ThashMode::Sha2Simple, &sk, msg, &vec![9u8; p.n]);
    assert!(verify_detached(&p, ThashMode::Sha2Simple, &sig, msg, &pk));
    let mut tampered = sig.clone();
    let off = sig.len() - 3;
    tampered[off] ^= 1;
    assert!(!verify_detached(&p, ThashMode::Sha2Simple, &tampered, msg, &pk));
}

#[test]
fn d1_w4_roundtrip() {
    // Same shape as 128-24 (single layer, w = 4), small enough to run in
    // a debug test: h = 8, six FORS trees of 2^8.
    let p = Params { n: 16, full_height: 8, d: 1, fors_height: 8, fors_trees: 6, w: 4 };
    p.validate();
    let seed: Vec<u8> = (0..p.seed_bytes() as u8).collect();
    for mode in [ThashMode::ShakeSimple, ThashMode::Sha2Simple] {
        let (pk, sk) = seed_keypair(&p, mode, &seed);
        let msg = b"sp800-230 shape roundtrip";
        let sig = sign_detached(&p, mode, &sk, msg, &vec![7u8; p.n]);
        assert_eq!(sig.len(), p.sig_bytes());
        assert!(verify_detached(&p, mode, &sig, msg, &pk));
        assert!(!verify_detached(&p, mode, &sig, b"other message", &pk));
        let mut tampered = sig.clone();
        tampered[p.n + 1] ^= 1;
        assert!(!verify_detached(&p, mode, &tampered, msg, &pk));
    }
}

#[test]
fn cached_signing_matches_uncached() {
    // Cached top-tree signing must produce byte-identical signatures for
    // d = 1 (whole hypertree cached) and d = 2 (top layer cached, bottom
    // subtree rebuilt), at both FD24 2^10 shapes used by pq-kes.
    for p in [
        Params { n: 16, full_height: 9, d: 1, fors_height: 8, fors_trees: 11, w: 16 },
        Params { n: 16, full_height: 16, d: 2, fors_height: 8, fors_trees: 10, w: 16 },
    ] {
        let seed: Vec<u8> = (0..p.seed_bytes() as u8).collect();
        let mode = ThashMode::Sha2Simple;
        let (pk, sk) = seed_keypair(&p, mode, &seed);
        let (pk2, sk2, top) = seed_keypair_cached(&p, mode, &seed);
        assert_eq!(pk, pk2);
        assert_eq!(sk, sk2);
        for i in 0..4u8 {
            let msg = [i; 40];
            let optrand = vec![i; p.n];
            let a = sign_detached(&p, mode, &sk, &msg, &optrand);
            let b = sign_detached_cached(&p, mode, &sk2, &msg, &optrand, &top);
            assert_eq!(a, b);
            assert!(verify_detached(&p, mode, &b, &msg, &pk));
        }
    }
}
