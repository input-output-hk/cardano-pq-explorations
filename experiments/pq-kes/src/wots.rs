//! WOTS+ one-time signatures, the leaves of the XMSS candidate.
//!
//! RFC 8391 §3, with secret keys derived per SP 800-208 §6.2. Parameters are
//! n = 32, w = 16, so len1 = 64 message chains, len2 = 3 checksum chains, and
//! a 67 x 32 = 2144-byte signature.
//!
//! The chaining function is the standard's *robust* form: every step derives
//! a key and a bitmask from the public seed and the address of that exact
//! step, then computes `F(KEY, x XOR BM)`. That is three hash calls per step
//! where a plain `H(seed || addr || x)` would be one, and since a
//! verification walks about 500 steps it is most of what verification costs.
//! Substituting the cheap form would make the scheme look roughly three times
//! faster than the standard allows.
//!
//! The property the size argument rests on is unchanged: verification
//! recovers the public key from the signature by finishing each chain, so no
//! leaf public key needs to travel.

use crate::adrs::{Adrs, TYPE_LTREE};
use crate::hash::{f, h, prf_keygen, Prf};

/// Winternitz parameter.
pub const W: usize = 16;
/// Chains covering the 256-bit message digest, four bits each.
pub const L1: usize = 64;
/// Chains covering the checksum.
pub const L2: usize = 3;
/// Total chains.
pub const L: usize = L1 + L2;
/// Serialized signature length.
pub const SIG_LEN: usize = L * 32;

/// One WOTS+ signature: one chain value per position.
pub type WotsSig = [[u8; 32]; L];

/// The public seed, and the `PRF` keyed by it with its state precomputed.
///
/// Carried together because almost every call needs both, and because the
/// precomputation is worth doing once per operation rather than once per hash:
/// see [`Prf`].
#[derive(Clone)]
pub struct Tweaks {
    pub pub_seed: [u8; 32],
    prf: Prf,
}

impl Tweaks {
    pub fn new(pub_seed: &[u8; 32]) -> Self {
        Tweaks {
            pub_seed: *pub_seed,
            prf: Prf::new(pub_seed),
        }
    }
}

/// Split a digest into base-16 digits, then append the checksum digits.
///
/// RFC 8391 computes the checksum digits by shifting `csum` left by
/// `(8 - (len2 * lg(w)) mod 8) mod 8` = 4 bits, serializing to two bytes and
/// taking three base-16 digits. For these parameters that is exactly the
/// three nibbles of `csum`, which is what the loop below extracts; `csum` is
/// at most 64 * 15 = 960, so it never overflows them.
fn digits(msg: &[u8; 32]) -> [u8; L] {
    let mut out = [0u8; L];
    for (i, byte) in msg.iter().enumerate() {
        out[2 * i] = byte >> 4;
        out[2 * i + 1] = byte & 0x0f;
    }

    // The checksum stops an adversary from advancing chains: raising any
    // message digit lowers the checksum, which would require walking some
    // checksum chain backwards.
    let mut csum: u32 = 0;
    for d in out.iter().take(L1) {
        csum += (W as u32 - 1) - *d as u32;
    }
    for i in 0..L2 {
        out[L1 + i] = ((csum >> (4 * (L2 - 1 - i))) & 0x0f) as u8;
    }
    out
}

/// Advance a chain value `steps` times from position `start` (RFC 8391
/// Algorithm 2). `adrs` must already name the leaf and the chain.
fn chain(mut x: [u8; 32], start: u8, steps: u8, tw: &Tweaks, adrs: &mut Adrs) -> [u8; 32] {
    for i in 0..steps {
        adrs.set_hash((start + i) as u32);

        adrs.set_key_and_mask(0);
        let key = tw.prf.eval(adrs.as_bytes());
        adrs.set_key_and_mask(1);
        let bm = tw.prf.eval(adrs.as_bytes());

        for (b, m) in x.iter_mut().zip(bm.iter()) {
            *b ^= m;
        }
        x = f(&key, &x);
    }
    x
}

/// Starting value of chain `j`, derived rather than stored (SP 800-208 §6.2).
fn chain_start(sk_seed: &[u8; 32], tw: &Tweaks, adrs: &mut Adrs, j: usize) -> [u8; 32] {
    adrs.set_chain(j as u32);
    adrs.set_hash(0);
    adrs.set_key_and_mask(0);
    prf_keygen(sk_seed, &tw.pub_seed, adrs.as_bytes())
}

/// The public key of a leaf: every chain walked to the end.
pub fn public_key(sk_seed: &[u8; 32], tw: &Tweaks, adrs: &mut Adrs) -> [[u8; 32]; L] {
    let mut pk = [[0u8; 32]; L];
    for (j, slot) in pk.iter_mut().enumerate() {
        let start = chain_start(sk_seed, tw, adrs, j);
        *slot = chain(start, 0, (W - 1) as u8, tw, adrs);
    }
    pk
}

/// Sign: stop each chain at the position its message digit names.
pub fn sign(sk_seed: &[u8; 32], tw: &Tweaks, adrs: &mut Adrs, msg: &[u8; 32]) -> WotsSig {
    let d = digits(msg);
    let mut sig = [[0u8; 32]; L];
    for (j, slot) in sig.iter_mut().enumerate() {
        let start = chain_start(sk_seed, tw, adrs, j);
        *slot = chain(start, 0, d[j], tw, adrs);
    }
    sig
}

/// Recover the public key from a signature by finishing every chain. This is
/// why no leaf public key travels in an XMSS signature.
pub fn public_key_from_sig(
    sig: &WotsSig,
    tw: &Tweaks,
    adrs: &mut Adrs,
    msg: &[u8; 32],
) -> [[u8; 32]; L] {
    let d = digits(msg);
    let mut pk = [[0u8; 32]; L];
    for (j, slot) in pk.iter_mut().enumerate() {
        adrs.set_chain(j as u32);
        *slot = chain(sig[j], d[j], (W as u8 - 1) - d[j], tw, adrs);
    }
    pk
}

/// Hash two nodes under a key and a pair of bitmasks (RFC 8391 Algorithm 7).
///
/// Used both here, to compress a public key, and by the main tree.
pub fn rand_hash(left: &[u8; 32], right: &[u8; 32], tw: &Tweaks, adrs: &mut Adrs) -> [u8; 32] {
    adrs.set_key_and_mask(0);
    let key = tw.prf.eval(adrs.as_bytes());
    adrs.set_key_and_mask(1);
    let bm0 = tw.prf.eval(adrs.as_bytes());
    adrs.set_key_and_mask(2);
    let bm1 = tw.prf.eval(adrs.as_bytes());

    let mut m = [0u8; 64];
    for i in 0..32 {
        m[i] = left[i] ^ bm0[i];
        m[32 + i] = right[i] ^ bm1[i];
    }
    h(&key, &m)
}

/// Compress a WOTS+ public key into the 32-byte value that sits at a tree
/// leaf (RFC 8391 Algorithm 8, `ltree`).
///
/// An unbalanced binary tree over the 67 chain values: 66 `rand_hash` calls,
/// where a single hash over their concatenation would give the same 32 bytes.
/// The standard's form is worth about 264 extra hash calls in every
/// verification.
pub fn ltree(pk: &[[u8; 32]; L], tw: &Tweaks, adrs: &mut Adrs) -> [u8; 32] {
    // Compressed in place in a stack copy: key generation calls this once per
    // leaf, so a heap allocation here would be 2^16 of them.
    let mut nodes = *pk;
    let mut len = L;
    let mut height = 0u32;
    adrs.set_tree_height(height);

    while len > 1 {
        for i in 0..len / 2 {
            adrs.set_tree_index(i as u32);
            nodes[i] = rand_hash(&nodes[2 * i], &nodes[2 * i + 1], tw, adrs);
        }
        if len % 2 == 1 {
            // Odd node out: lifted unchanged to the next level.
            nodes[len / 2] = nodes[len - 1];
        }
        len = len.div_ceil(2);
        height += 1;
        adrs.set_tree_height(height);
    }
    nodes[0]
}

/// Address for compressing the public key of the leaf at `leaf`.
pub fn ltree_adrs(leaf: u32) -> Adrs {
    let mut adrs = Adrs::new();
    adrs.set_type(TYPE_LTREE);
    adrs.set_ltree(leaf);
    adrs
}

pub fn serialize(sig: &WotsSig) -> Vec<u8> {
    let mut out = Vec::with_capacity(SIG_LEN);
    for chain in sig.iter() {
        out.extend_from_slice(chain);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adrs::TYPE_OTS;

    fn ots_adrs(leaf: u32) -> Adrs {
        let mut adrs = Adrs::new();
        adrs.set_type(TYPE_OTS);
        adrs.set_ots(leaf);
        adrs
    }

    #[test]
    fn parameters_match_rfc_8391_for_n32_w16() {
        assert_eq!(L1, 64);
        assert_eq!(L2, 3);
        assert_eq!(L, 67);
        assert_eq!(SIG_LEN, 2144);
    }

    /// The RFC computes the checksum digits by shifting left 4 bits,
    /// serializing to `ceil(len2 * lg(w) / 8)` = 2 bytes and taking `len2`
    /// base-w digits. Check the shortcut in `digits` against that literally.
    #[test]
    fn checksum_matches_the_rfc_procedure() {
        for seed in 0u8..32 {
            let msg = [seed.wrapping_mul(37); 32];
            let d = digits(&msg);

            let csum: u32 = d[..L1].iter().map(|x| (W as u32 - 1) - *x as u32).sum();
            let shifted = csum << 4;
            let bytes = [(shifted >> 8) as u8, shifted as u8];
            let expected = [bytes[0] >> 4, bytes[0] & 0x0f, bytes[1] >> 4];

            assert_eq!(&d[L1..], &expected);
        }
    }

    #[test]
    fn signature_recovers_the_public_key() {
        let tw = Tweaks::new(&[2u8; 32]);
        let sk_seed = [1u8; 32];
        let msg = [3u8; 32];

        let pk = public_key(&sk_seed, &tw, &mut ots_adrs(9));
        let sig = sign(&sk_seed, &tw, &mut ots_adrs(9), &msg);
        let recovered = public_key_from_sig(&sig, &tw, &mut ots_adrs(9), &msg);
        assert_eq!(pk, recovered);
    }

    #[test]
    fn a_different_message_recovers_a_different_key() {
        let tw = Tweaks::new(&[2u8; 32]);
        let sk_seed = [1u8; 32];
        let sig = sign(&sk_seed, &tw, &mut ots_adrs(9), &[3u8; 32]);
        let recovered = public_key_from_sig(&sig, &tw, &mut ots_adrs(9), &[4u8; 32]);
        assert_ne!(public_key(&sk_seed, &tw, &mut ots_adrs(9)), recovered);
    }

    /// The address is what stops a signature made at one leaf from passing at
    /// another, so the same secret seed must produce unrelated keys at
    /// different addresses.
    #[test]
    fn addresses_separate_leaves() {
        let tw = Tweaks::new(&[2u8; 32]);
        let sk_seed = [1u8; 32];
        assert_ne!(
            public_key(&sk_seed, &tw, &mut ots_adrs(0)),
            public_key(&sk_seed, &tw, &mut ots_adrs(1))
        );
    }

    #[test]
    fn ltree_compresses_to_one_node() {
        let tw = Tweaks::new(&[2u8; 32]);
        let pk = public_key(&[1u8; 32], &tw, &mut ots_adrs(0));
        let a = ltree(&pk, &tw, &mut ltree_adrs(0));
        // Deterministic, and address-dependent.
        assert_eq!(a, ltree(&pk, &tw, &mut ltree_adrs(0)));
        assert_ne!(a, ltree(&pk, &tw, &mut ltree_adrs(1)));
    }
}
