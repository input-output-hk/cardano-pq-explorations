//! Stateless reduced-budget SLH-DSA as the per-period leaf.
//!
//! The hash-based leaves in this crate (`lms`, `xmss`) are trees of one-time
//! keys, many-time within a period only through a counter the signer must
//! never lose or rewind (`PeriodScheme::keygen_at`, `spent`). A few-time
//! SLH-DSA leaf sized for a 2^10 signature budget gives the same many-time
//! property statelessly: the message digest picks the hypertree leaf and
//! FORS instance pseudorandomly, so state loss costs nothing and two
//! signatures in one slot are harmless. Budget overuse only erodes security
//! gradually (the paper's "overuse safety" column), there is no reuse
//! cliff. A saturated pool signs ~13 headers per period (PQ-PRAOS 2b), so
//! 2^10 is ~80x headroom.
//!
//! Parameter sets are Fluhrer-Dang's 2^10 selections ([FD24] Tables 36-38,
//! category 1, w = 16), run on `pq-sphincs` with SHA-256-simple. Key
//! generation keeps the top hypertree tree it builds anyway
//! (`pq_sphincs::TopTree`, 8-130 KB of public nodes), so signing costs the
//! FORS instance plus one WOTS leaf, not a tree rebuild. Signing is
//! deterministic (optrand = PK.seed, the reference's deterministic mode).
//! The 32-byte public key (PK.seed || PK.root) is already a commitment, so
//! the hashed compact composition's base case coincides with the raw one,
//! as for Ed25519.

use core::marker::PhantomData;

use pq_sphincs::{
    seed_keypair_cached, sign_detached_cached, verify_detached, Params, ThashMode, TopTree,
};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::leaf::PeriodScheme;

const MODE: ThashMode = ThashMode::Sha2Simple;

/// One FD24 parameter set.
pub trait Fd24Set {
    const NAME: &'static str;
    fn params() -> Params;
}

/// bb-6: h9 d1 w16, FORS 11 x 2^14; 3,360 B, 457 verify hashes, 5x overuse
/// safety (112 bits at 2^12.35). Table 37.
pub struct Bb6;
impl Fd24Set for Bb6 {
    const NAME: &'static str = "SLH-DSA bb-6";
    fn params() -> Params {
        Params { n: 16, full_height: 9, d: 1, fors_height: 14, fors_trees: 11, w: 16 }
    }
}

/// bb-18: h16 d2 w16, FORS 10 x 2^13; 3,632 B, 720 verify hashes, 75x
/// overuse safety (112 bits at 2^16.24). Table 37.
pub struct Bb18;
impl Fd24Set for Bb18 {
    const NAME: &'static str = "SLH-DSA bb-18";
    fn params() -> Params {
        Params { n: 16, full_height: 16, d: 2, fors_height: 13, fors_trees: 10, w: 16 }
    }
}

/// cc-9: h12 d1 w16, FORS 9 x 2^15; 3,072 B, 439 verify hashes, 12x overuse
/// safety (112 bits at 2^13.69). Table 38.
pub struct Cc9;
impl Fd24Set for Cc9 {
    const NAME: &'static str = "SLH-DSA cc-9";
    fn params() -> Params {
        Params { n: 16, full_height: 12, d: 1, fors_height: 15, fors_trees: 9, w: 16 }
    }
}

/// aa-1: h12 d2 w16, FORS 17 x 2^9; 4,048 B, 746 verify hashes, 6x overuse
/// safety (112 bits at 2^12.65). Table 36, the 10^5-hash signing bound: the
/// fast-signer end of the family, paying ~1 kB over cc-9 for it.
pub struct Aa1;
impl Fd24Set for Aa1 {
    const NAME: &'static str = "SLH-DSA aa-1";
    fn params() -> Params {
        Params { n: 16, full_height: 12, d: 2, fors_height: 9, fors_trees: 17, w: 16 }
    }
}

pub struct Fd24<S: Fd24Set>(PhantomData<S>);

/// SK.seed || SK.prf || PK.seed || PK.root (64 B) plus the public top tree.
pub struct Fd24Sk {
    sk: Vec<u8>,
    top: TopTree,
}

impl Drop for Fd24Sk {
    fn drop(&mut self) {
        self.sk.zeroize();
    }
}

/// Expands the composition's 32-byte period seed into SK.seed || SK.prf ||
/// PK.seed, domain-separated so the three never coincide.
fn expand(seed: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    for label in [b"slh.sk.seed" as &[u8], b"slh.sk.prf", b"slh.pk.seed"] {
        let h = Sha256::new().chain_update(seed).chain_update(label).finalize();
        out.extend_from_slice(&h[..16]);
    }
    out
}

impl<S: Fd24Set> PeriodScheme for Fd24<S> {
    type SecretKey = Fd24Sk;
    type PublicKey = [u8; 32];
    type Signature = Vec<u8>;

    const NAME: &'static str = S::NAME;

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        let p = S::params();
        let (pk, sk, top) = seed_keypair_cached(&p, MODE, &expand(seed));
        let mut pk32 = [0u8; 32];
        pk32.copy_from_slice(&pk);
        (Fd24Sk { sk, top }, pk32)
    }

    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature {
        let p = S::params();
        let optrand = sk.sk[32..48].to_vec();
        sign_detached_cached(&p, MODE, &sk.sk, msg, &optrand, &sk.top)
    }

    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool {
        verify_detached(&S::params(), MODE, sig, msg, pk)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        pk.to_vec()
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        sig.clone()
    }
    // keygen_at / spent: the defaults. Nothing to count.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<S: Fd24Set>() {
        let seed = [3u8; 32];
        let (mut sk, pk) = Fd24::<S>::keygen(&seed);
        let sig = Fd24::<S>::sign(&mut sk, b"header");
        assert_eq!(sig.len(), S::params().sig_bytes());
        assert!(Fd24::<S>::verify(&pk, b"header", &sig));
        assert!(!Fd24::<S>::verify(&pk, b"other", &sig));
        // Stateless: regenerating from the seed reproduces the key exactly.
        let (mut sk2, pk2) = Fd24::<S>::keygen_at(&seed, 7);
        assert_eq!(pk, pk2);
        assert_eq!(Fd24::<S>::sign(&mut sk2, b"header"), sig);
        assert_eq!(Fd24::<S>::spent(&sk2), 0);
    }

    #[test]
    fn bb6_roundtrip() {
        roundtrip::<Bb6>();
    }

    #[test]
    fn bb18_roundtrip() {
        roundtrip::<Bb18>();
    }

    #[test]
    fn cc9_roundtrip() {
        roundtrip::<Cc9>();
    }

    #[test]
    fn aa1_roundtrip() {
        roundtrip::<Aa1>();
    }
}
