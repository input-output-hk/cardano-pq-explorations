//! The hash family of RFC 8391 §5.1, plus SP 800-208's key-generation PRF.
//!
//! RFC 8391 does not call one hash function; it calls five, separated by a
//! 32-byte prefix so that a value produced in one role can never be reused in
//! another. `F` hashes a chain step, `H` an internal node, `H_msg` the
//! message, `PRF` produces the per-position key and bitmask, and SP 800-208
//! adds `PRF_keygen` (domain 4) for deriving WOTS+ secret keys.
//!
//! The underlying primitive is Blake2b-256 by default, which is what
//! `Sum6KES` uses today, or SHA-256 under `--features sha2`, which is what
//! SP 800-208 approves. The domain separation, addresses and construction are
//! the standard's either way, so the two differ only in the primitive and the
//! benchmark prices that choice on its own.
//!
//! It is worth pricing, because the usual reasoning does not survive contact
//! with the hardware. Blake2b is the faster of the two in software, but this
//! workload is millions of one- and two-block hashes, and any CPU with SHA-NI
//! computes those on dedicated instructions while Blake2b stays in software.
//! On such a machine the approved hash wins comfortably, so conformance here
//! costs nothing (PQ-PRAOS §2b).

#[cfg(not(feature = "sha2"))]
mod primitive {
    use blake2::digest::consts::U32;
    use blake2::{Blake2b, Digest};

    pub type State = Blake2b<U32>;

    pub fn new() -> State {
        State::new()
    }

    pub fn absorb(state: &mut State, bytes: &[u8]) {
        state.update(bytes);
    }

    pub fn finish(state: State) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(&state.finalize());
        out
    }
}

#[cfg(feature = "sha2")]
mod primitive {
    use sha2::{Digest, Sha256};

    pub type State = Sha256;

    pub fn new() -> State {
        State::new()
    }

    pub fn absorb(state: &mut State, bytes: &[u8]) {
        state.update(bytes);
    }

    pub fn finish(state: State) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(&state.finalize());
        out
    }
}

fn digest(parts: &[&[u8]]) -> [u8; 32] {
    let mut state = primitive::new();
    for p in parts {
        primitive::absorb(&mut state, p);
    }
    primitive::finish(state)
}

/// Hash the concatenation of `parts`. Used by the sum composition, which has
/// no domain-separation scheme of its own.
pub fn hash(parts: &[&[u8]]) -> [u8; 32] {
    digest(parts)
}

/// `toByte(x, 32)`: the domain separator prefixing each member of the family.
const fn domain(x: u8) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[31] = x;
    out
}

const D_F: [u8; 32] = domain(0);
const D_H: [u8; 32] = domain(1);
const D_HMSG: [u8; 32] = domain(2);
const D_PRF: [u8; 32] = domain(3);
const D_PRF_KEYGEN: [u8; 32] = domain(4);

/// `F(KEY, M)`: one WOTS+ chain step.
pub fn f(key: &[u8; 32], m: &[u8; 32]) -> [u8; 32] {
    digest(&[&D_F, key, m])
}

/// `H(KEY, M)`: one internal node, over a 2n-byte input.
pub fn h(key: &[u8; 32], m: &[u8; 64]) -> [u8; 32] {
    digest(&[&D_H, key, m])
}

/// `H_msg(KEY, M)`: the message digest, keyed by `r || root || idx`.
pub fn h_msg(key: &[u8; 96], m: &[u8]) -> [u8; 32] {
    digest(&[&D_HMSG, key, m])
}

/// `PRF(KEY, ADRS)`, computed from first principles.
///
/// Correct but wasteful in bulk: see [`Prf`], which is what the WOTS+ and tree
/// code actually calls. Kept as the reference the optimised path is tested
/// against.
pub fn prf(key: &[u8; 32], adrs: &[u8; 32]) -> [u8; 32] {
    digest(&[&D_PRF, key, adrs])
}

/// `PRF(SEED, .)` with the seed already absorbed.
///
/// Every `PRF` call in a key generation, a signature or a verification uses
/// the same key: the public seed. So every one of them re-hashes the same
/// leading `D_PRF || SEED`, which is 64 bytes, which is exactly one SHA-256
/// block. Absorbing it once and cloning the state per call leaves each `PRF`
/// with a single 32-byte tail to compress instead of 96 bytes, halving the
/// compression count.
///
/// This changes no output. `prf_matches_the_precomputed_form` checks that
/// against [`prf`], and it is the same precomputation the SPHINCS+ and XMSS
/// reference implementations make.
#[derive(Clone)]
pub struct Prf(primitive::State);

impl Prf {
    pub fn new(key: &[u8; 32]) -> Self {
        let mut state = primitive::new();
        primitive::absorb(&mut state, &D_PRF);
        primitive::absorb(&mut state, key);
        Prf(state)
    }

    pub fn eval(&self, adrs: &[u8; 32]) -> [u8; 32] {
        let mut state = self.0.clone();
        primitive::absorb(&mut state, adrs);
        primitive::finish(state)
    }
}

/// `PRF_keygen(S, SEED || ADRS)`: WOTS+ secret keys, SP 800-208 §6.2.
///
/// The standard requires secret keys be derived pseudorandomly rather than
/// stored, which is what makes a 32-byte seed sufficient state for a tree of
/// 2^16 leaves.
pub fn prf_keygen(sk_seed: &[u8; 32], pub_seed: &[u8; 32], adrs: &[u8; 32]) -> [u8; 32] {
    digest(&[&D_PRF_KEYGEN, sk_seed, pub_seed, adrs])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_separate_the_family() {
        let key = [1u8; 32];
        let m = [2u8; 32];
        let mut wide = [0u8; 64];
        wide[..32].copy_from_slice(&m);
        wide[32..].copy_from_slice(&m);

        // Same key, same bytes, different role: the outputs must not collide.
        assert_ne!(f(&key, &m), prf(&key, &m));
        assert_ne!(f(&key, &m), prf_keygen(&key, &key, &m));
        assert_ne!(h(&key, &wide), prf(&key, &m));
    }

    #[test]
    fn domain_separator_is_big_endian() {
        assert_eq!(D_PRF[31], 3);
        assert_eq!(D_PRF[..31], [0u8; 31]);
    }

    /// The whole value of `Prf` rests on it being the same function as `prf`.
    #[test]
    fn prf_matches_the_precomputed_form() {
        for k in 0u8..8 {
            let key = [k.wrapping_mul(31); 32];
            let precomputed = Prf::new(&key);
            for a in 0u8..8 {
                let adrs = [a.wrapping_mul(17); 32];
                assert_eq!(precomputed.eval(&adrs), prf(&key, &adrs));
            }
        }
    }
}
