//! Runtime-parameterised SPHINCS+ framework.
//!
//! SPHINCS+C / PORS+FP proof of concept (see PARAMETERS.md): a plain
//! SPHINCS+ core, ported from the official reference implementation and
//! validated against its KAT vectors, structured so the OTS and FTS
//! components can be swapped for WOTS+C and PORS+FP.

pub mod address;
pub mod cached;
pub mod fors;
pub mod hash;
pub mod merkle;
pub mod merkle_c;
pub mod params;
pub mod params_c;
pub mod params_fp;
pub mod pors;
pub mod sign;
pub mod sign_c;
pub mod sign_fp;
pub mod utils;
pub mod wots;
pub mod wots_c;

pub use hash::ThashMode;
pub use params::Params;
pub use params_c::ParamsC;
pub use params_fp::ParamsFp;
pub use cached::{seed_keypair_cached, sign_detached_cached, TopTree};
pub use sign::{seed_keypair, sign_detached, verify_detached};
pub use sign_c::{seed_keypair_c, sign_detached_c, verify_detached_c};
pub use sign_fp::{seed_keypair_fp, sign_detached_fp, verify_detached_fp};

#[cfg(test)]
mod tests {
    use super::*;

    /// Tiny parameter set for fast round trips.
    fn tiny() -> Params {
        Params { n: 16, full_height: 6, d: 3, fors_height: 4, fors_trees: 8, w: 16 }
    }

    #[test]
    fn roundtrip_tiny_robust() {
        roundtrip(tiny(), ThashMode::ShakeRobust);
    }

    #[test]
    fn roundtrip_tiny_simple() {
        roundtrip(tiny(), ThashMode::ShakeSimple);
    }

    #[test]
    fn roundtrip_tiny_sha2() {
        roundtrip(tiny(), ThashMode::Sha2Simple);
    }

    #[test]
    fn roundtrip_tiny_w256() {
        let mut p = tiny();
        p.w = 256;
        roundtrip(p, ThashMode::ShakeRobust);
    }

    fn roundtrip(p: Params, mode: ThashMode) {
        let seed: Vec<u8> = (0..p.seed_bytes() as u8).collect();
        let optrand = vec![7u8; p.n];
        let (pk, sk) = seed_keypair(&p, mode, &seed);
        assert_eq!(pk.len(), p.pk_bytes());
        assert_eq!(sk.len(), p.sk_bytes());

        let msg = b"attack at dawn";
        let sig = sign_detached(&p, mode, &sk, msg, &optrand);
        assert_eq!(sig.len(), p.sig_bytes());
        assert!(verify_detached(&p, mode, &sig, msg, &pk));

        // Any single bit flip in message or signature must invalidate.
        assert!(!verify_detached(&p, mode, &sig, b"attack at dusk", &pk));
        let mut bad = sig.clone();
        bad[0] ^= 1;
        assert!(!verify_detached(&p, mode, &bad, msg, &pk));
        let mut bad = sig;
        let last = bad.len() - 1;
        bad[last] ^= 0x80;
        assert!(!verify_detached(&p, mode, &bad, msg, &pk));
    }

    fn tiny_c() -> ParamsC {
        // 8 * 16 / 4 = 32 digits consume all 128 bits: zero_bits = 0.
        ParamsC {
            base: Params { n: 16, full_height: 6, d: 3, fors_height: 4, fors_trees: 8, w: 16 },
            wots_zero_bits: 0,
            fors_zero_last_bits: 6,
        }
    }

    #[test]
    fn roundtrip_tiny_spc() {
        for mode in [ThashMode::ShakeRobust, ThashMode::ShakeSimple, ThashMode::Sha2Simple] {
            let pc = tiny_c();
            let seed: Vec<u8> = (0..pc.seed_bytes() as u8).collect();
            let optrand = vec![7u8; pc.base.n];
            let (pk, sk) = seed_keypair_c(&pc, mode, &seed);

            let msg = b"attack at dawn";
            let sig = sign_detached_c(&pc, mode, &sk, msg, &optrand).unwrap();
            assert_eq!(sig.len(), pc.sig_bytes());
            assert!(verify_detached_c(&pc, mode, &sig, msg, &pk));

            assert!(!verify_detached_c(&pc, mode, &sig, b"attack at dusk", &pk));
            let mut bad = sig.clone();
            bad[0] ^= 1;
            assert!(!verify_detached_c(&pc, mode, &bad, msg, &pk));
            // Tampering with the FORS counter must invalidate.
            let mut bad = sig.clone();
            bad[pc.base.n] ^= 1;
            assert!(!verify_detached_c(&pc, mode, &bad, msg, &pk));
            // Tampering with a WOTS counter must invalidate.
            let mut bad = sig;
            let last = bad.len() - 1;
            bad[last] ^= 1;
            assert!(!verify_detached_c(&pc, mode, &bad, msg, &pk));
        }
    }

    fn tiny_fp() -> ParamsFp {
        // Non-power-of-2 t exercises the left-filled tree: t = 48, h = 6,
        // s = 16, so leaves 0..32 are deep and 32..48 shallow.
        ParamsFp {
            pc: ParamsC {
                base: Params { n: 16, full_height: 6, d: 3, fors_height: 0, fors_trees: 0, w: 16 },
                wots_zero_bits: 0,
                fors_zero_last_bits: 0,
            },
            t: 48,
            k: 6,
            m_max: 24,
        }
    }

    #[test]
    fn roundtrip_tiny_fp() {
        for mode in [ThashMode::ShakeRobust, ThashMode::ShakeSimple, ThashMode::Sha2Simple] {
            let fp = tiny_fp();
            let seed: Vec<u8> = (0..fp.seed_bytes() as u8).collect();
            let optrand = vec![7u8; fp.pc.base.n];
            let (pk, sk) = seed_keypair_fp(&fp, mode, &seed);

            for msg in [b"attack at dawn".as_slice(), b"a".as_slice(), &[0u8; 100]] {
                let sig = sign_detached_fp(&fp, mode, &sk, msg, &optrand).unwrap();
                assert_eq!(sig.len(), fp.sig_bytes());
                assert!(verify_detached_fp(&fp, mode, &sig, msg, &pk));
                assert!(!verify_detached_fp(&fp, mode, &sig, b"other msg", &pk));

                // Bit flips anywhere must invalidate: R, counter, a secret,
                // an auth value, the padding, and the last WOTS counter.
                let n = fp.pc.base.n;
                let auth_start = n + 4 + fp.k as usize * n;
                for &pos in
                    &[0, n, n + 4, auth_start, auth_start + fp.m_max as usize * n - 1, sig.len() - 1]
                {
                    let mut bad = sig.clone();
                    bad[pos] ^= 1;
                    assert!(
                        !verify_detached_fp(&fp, mode, &bad, msg, &pk),
                        "flip at {pos} accepted"
                    );
                }
            }
        }
    }

    #[test]
    fn fp_octopus_matches_verify_consumption() {
        // The signer's auth-label traversal and the verifier's consumption
        // must agree for every subset shape; sweep with varied subsets.
        let fp = tiny_fp();
        let mode = ThashMode::ShakeSimple;
        let seed: Vec<u8> = (0..fp.seed_bytes() as u8).collect();
        let (pk, sk) = seed_keypair_fp(&fp, mode, &seed);
        for i in 0..32u32 {
            let msg = i.to_be_bytes();
            let optrand = vec![i as u8; fp.pc.base.n];
            let sig = sign_detached_fp(&fp, mode, &sk, &msg, &optrand).unwrap();
            assert!(verify_detached_fp(&fp, mode, &sig, &msg, &pk));
        }
    }

    #[test]
    fn sizes_match_reference_fp() {
        // Table 6 128s2 combination (WOTS+C + PORS+FP): 6096 bytes.
        let fp = ParamsFp::shake_128s2();
        fp.validate();
        assert_eq!(fp.sig_bytes(), 6096);
        // Paper 128s1 FTS: n*(k + m_max) + 4 = 16*(14+135)+4 = 2388.
        let fp = ParamsFp::shake_128s1_fts();
        fp.validate();
        assert_eq!(fp.fts_bytes(), 2388);
        assert_eq!(fp.tree_h(), 16);
        assert_eq!(fp.s(), 14 * (1 << 12) - (1 << 15));
    }

    #[test]
    fn sizes_match_reference_c() {
        // SPHINCS+C-128s (paper Table 2 / fork params header): 6304 bytes.
        let pc = ParamsC::shake_128s();
        pc.validate();
        assert_eq!(pc.sig_bytes(), 6304);
        assert_eq!(pc.wots_len(), 18);
        assert_eq!(pc.wanted_checksum(), 1143);
    }

    #[test]
    fn sizes_match_reference() {
        // SPX_BYTES for sphincs-shake-128s must be 7856 (FIPS 205 / reference).
        let p = Params::shake_128s();
        assert_eq!(p.sig_bytes(), 7856);
        assert_eq!(p.pk_bytes(), 32);
        assert_eq!(p.sk_bytes(), 64);
        assert_eq!(p.wots_len(), 35);
        // 128f: 17088 bytes.
        let f = Params::shake_128f();
        assert_eq!(f.sig_bytes(), 17088);
    }
}
