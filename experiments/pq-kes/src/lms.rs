//! LMS (RFC 8554) as the leaf scheme of the sum composition.
//!
//! The same object as XMSS — one-time chains under a Merkle tree, an index
//! naming the leaf — with three differences that all matter here. A chain
//! step is `H(I || q || i || j || tmp)`, 55 bytes, exactly one SHA-256
//! compression: no PRF-derived key, no bitmask, against the four compressions
//! of XMSS's robust chaining. The leaf public key is one hash over the chain
//! ends, replacing the 66-call L-tree. And SP 800-208 approves a Winternitz
//! choice, where XMSS is locked to w = 16: `W = 4` matches XMSS's sizes at a
//! fraction of its hash count, and `W = 8` halves the one-time signature (34
//! chains of 255 steps instead of 67 of 15), trading keygen and verify time
//! for the smallest signature of any candidate measured.
//!
//! The message digest binds `(I, q)`, both in the public key, so the
//! root-ordering problem the XMSS shapes had to design around does not exist:
//! a period's bytes are a stock RFC 8554 signature, verifiable by any
//! conformant implementation. `tests/lms.rs` checks the verifier against the
//! RFC's own Appendix F vector (test case 2, level 0: exactly the
//! `H = 10`, `W = 4` deployment geometry).
//!
//! What is ours rather than the RFC's: the seed schedule. `I` and the OTS
//! secrets derive from the leaf seed the sum composition hands us, in the
//! *shape* of SP 800-208 Appendix A but not its exact ordinals, so external
//! key-generation vectors will not reproduce — the same caveat as every other
//! shape in this crate, for the same forward-security reason. Verification
//! has no such caveat; it is the standard's algorithm over the standard's
//! bytes.

use crate::leaf::PeriodScheme;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

const D_PBLC: u16 = 0x8080;
const D_MESG: u16 = 0x8181;
const D_LEAF: u16 = 0x8282;
const D_INTR: u16 = 0x8383;

fn sha(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&h.finalize());
    out
}

/// SHA-256 truncated to `N` bytes: RFC 8554's hash at `N = 32`, RFC 9708's
/// SHA-256/192 at `N = 24`, and an experimental 128-bit instantiation at
/// `N = 16` (the width FIPS 205 uses for its level-1 sets).
fn shan<const N: usize>(parts: &[&[u8]]) -> [u8; N] {
    let full = sha(parts);
    let mut out = [0u8; N];
    out.copy_from_slice(&full[..N]);
    out
}

/// Chains per one-time key: `8n/w` message digits plus the checksum digits
/// (RFC 8554 §4.1; RFC 9708 for n = 24). Computed rather than tabulated so
/// the same code serves n = 32, 24 and the experimental 16.
const fn p_of(w: u32, n: usize) -> usize {
    let u = 8 * n / w as usize;
    let mut smax = u as u32 * ((1u32 << w) - 1);
    let mut bits = 0u32;
    while smax > 0 {
        bits += 1;
        smax >>= 1;
    }
    u + ((bits + w - 1) / w) as usize
}

/// Checksum left-shift: the checksum occupies the top `len2 * w` bits of a
/// 16-bit field (RFC 8554 §4.1).
const fn ls_of(w: u32, n: usize) -> u32 {
    let len2 = (p_of(w, n) - 8 * n / w as usize) as u32;
    16 - len2 * w
}

/// Private-use typecode for a (parameter, geometry) pair no RFC defines:
/// `0xFFFF` ‖ n ‖ x, so that no conformant verifier mistakes it for a
/// standard object and the bytes still say what they are.
const fn experimental(n: usize, x: u32) -> u32 {
    0xFFFF_0000 | ((n as u32) << 8) | x
}

/// LM-OTS typecodes: RFC 8554 §4.1 (n = 32), RFC 9708 (n = 24).
const fn otstype_of(w: u32, n: usize) -> u32 {
    match (n, w) {
        (32, 4) => 3, // LMOTS_SHA256_N32_W4
        (32, 8) => 4, // LMOTS_SHA256_N32_W8
        (24, 4) => 7, // LMOTS_SHA256_N24_W4
        (24, 8) => 8, // LMOTS_SHA256_N24_W8
        (16, 4) | (16, 8) => experimental(n, w),
        _ => panic!("only W = 4 and W = 8 at n = 32, 24, 16 are implemented"),
    }
}

/// LMS typecodes: RFC 8554 §5.1 (n = 32), RFC 9708 (n = 24). Height 17 is
/// the slot-indexed leaf's geometry (129,600 slots per period, `slot_lms`)
/// and no RFC height, so it carries a private-use code at every n.
const fn lmstype_of(h: u32, n: usize) -> u32 {
    match (n, h) {
        (32, 5) => 5,
        (32, 10) => 6,
        (32, 15) => 7,
        (32, 20) => 8,
        (32, 25) => 9,
        (24, 5) => 10,
        (24, 10) => 11,
        (24, 15) => 12,
        (24, 20) => 13,
        (24, 25) => 14,
        (32, 17) | (24, 17) | (16, _) => experimental(n, h),
        _ => panic!("unsupported LMS height"),
    }
}

/// `coef(S, i, w)` (RFC 8554 §3.1.3): the i-th w-bit digit of S, high bits
/// first within each byte.
fn coef(s: &[u8], i: usize, w: u32) -> u8 {
    let per_byte = 8 / w as usize;
    let byte = s[i / per_byte];
    let shift = 8 - w * ((i % per_byte) as u32 + 1);
    (byte >> shift) & ((1u16 << w) - 1) as u8
}

/// The p chain positions for a message digest: the digits of
/// `Q || u16str(cksm(Q))` (RFC 8554 §4.5).
fn digits<const W: u32, const N: usize>(q_digest: &[u8; N]) -> Vec<u8> {
    let max = ((1u16 << W) - 1) as u32;
    let mut sum: u32 = 0;
    for i in 0..(8 * N / W as usize) {
        sum += max - coef(q_digest, i, W) as u32;
    }
    let cksm = ((sum << ls_of(W, N)) as u16).to_be_bytes();

    let mut v = vec![0u8; N + 2];
    v[..N].copy_from_slice(q_digest);
    v[N..].copy_from_slice(&cksm);
    (0..p_of(W, N)).map(|i| coef(&v, i, W)).collect()
}

/// Walk one chain from position `from` to position `to` (RFC 8554
/// Algorithms 4a/4b): each step is a single 55-byte hash.
fn chain<const N: usize>(
    i: &[u8; 16],
    q: u32,
    idx: u16,
    mut tmp: [u8; N],
    from: u8,
    to: u8,
) -> [u8; N] {
    for j in from..to {
        tmp = shan::<N>(&[i, &q.to_be_bytes(), &idx.to_be_bytes(), &[j], &tmp]);
    }
    tmp
}

/// One LMS tree per period, `2^H` one-time keys of `W`-bit Winternitz chains.
pub struct Lms<const W: u32, const H: u32, const N: usize = 32>;

/// Secret state: the seed everything derives from, plus the public tree.
pub struct LmsSk<const W: u32, const H: u32, const N: usize = 32> {
    i: [u8; 16],
    /// OTS secrets and randomizers derive from this. Zeroized on drop.
    seed: [u8; 32],
    /// The tree as RFC 8554 numbers it: 1-indexed heap, `t[1]` the root,
    /// leaves at `t[2^H + q]`. Public data.
    t: Vec<[u8; N]>,
    /// One-time keys already spent.
    used: u32,
}

impl<const W: u32, const H: u32, const N: usize> Drop for LmsSk<W, H, N> {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

/// Public key, the fields of RFC 8554 §5.3: typecodes, identifier, root.
#[derive(Clone, PartialEq)]
pub struct LmsPk<const N: usize = 32> {
    pub lmstype: u32,
    pub otstype: u32,
    pub i: [u8; 16],
    pub t1: [u8; N],
}

/// Signature, the fields of RFC 8554 §5.4:
/// `q || (otstype || C || y) || lmstype || path`.
#[derive(Clone)]
pub struct LmsSig<const N: usize = 32> {
    pub q: u32,
    pub c: [u8; N],
    pub y: Vec<[u8; N]>,
    pub path: Vec<[u8; N]>,
}

impl<const W: u32, const H: u32, const N: usize> LmsSk<W, H, N> {
    /// OTS secret `x_q[i]`, derived rather than stored, in the shape of
    /// SP 800-208 Appendix A.
    fn x(&self, q: u32, i: usize) -> [u8; N] {
        shan::<N>(&[
            &self.i,
            &q.to_be_bytes(),
            &(i as u16).to_be_bytes(),
            &[0xff],
            &self.seed,
        ])
    }

    /// The per-signature randomizer, derived so signing is deterministic and
    /// a reloaded key signs identically.
    fn c(&self, q: u32) -> [u8; N] {
        shan::<N>(&[
            &self.i,
            &q.to_be_bytes(),
            &0xfffdu16.to_be_bytes(),
            &[0xff],
            &self.seed,
        ])
    }

    /// Produce the signature one-time key `q` would make, without spending
    /// it. Benchmarking only: reusing a one-time key leaks the secret.
    pub fn sign_at(&self, q: u32, msg: &[u8]) -> LmsSig<N> {
        let c = self.c(q);
        let q_digest = shan::<N>(&[&self.i, &q.to_be_bytes(), &D_MESG.to_be_bytes(), &c, msg]);
        let a = digits::<W, N>(&q_digest);

        let y = (0..p_of(W, N))
            .map(|i| chain::<N>(&self.i, q, i as u16, self.x(q, i), 0, a[i]))
            .collect();

        let node = (1u32 << H) + q;
        let path = (0..H)
            .map(|level| self.t[((node >> level) ^ 1) as usize])
            .collect();

        LmsSig { q, c, y, path }
    }
}

/// The verification core (RFC 8554 §5.4.2 / §4.6), over the parsed fields.
fn verify_core<const W: u32, const H: u32, const N: usize>(
    i: &[u8; 16],
    t1: &[u8; N],
    msg: &[u8],
    sig: &LmsSig<N>,
) -> bool {
    if sig.q >= 1 << H || sig.y.len() != p_of(W, N) || sig.path.len() != H as usize {
        return false;
    }

    // Recover the one-time public key candidate Kc from the signature by
    // finishing every chain.
    let q_digest = shan::<N>(&[i, &sig.q.to_be_bytes(), &D_MESG.to_be_bytes(), &sig.c, msg]);
    let a = digits::<W, N>(&q_digest);
    let end = ((1u16 << W) - 1) as u8;

    let mut kc: Vec<u8> = Vec::with_capacity(22 + p_of(W, N) * N);
    kc.extend_from_slice(i);
    kc.extend_from_slice(&sig.q.to_be_bytes());
    kc.extend_from_slice(&D_PBLC.to_be_bytes());
    for (idx, y) in sig.y.iter().enumerate() {
        kc.extend_from_slice(&chain::<N>(i, sig.q, idx as u16, *y, a[idx], end));
    }
    let k = shan::<N>(&[&kc]);

    // Walk the path from the leaf to the candidate root (Algorithm 6a).
    let mut node = (1u32 << H) + sig.q;
    let mut tmp = shan::<N>(&[i, &node.to_be_bytes(), &D_LEAF.to_be_bytes(), &k]);
    for sibling in &sig.path {
        let parent = (node / 2).to_be_bytes();
        tmp = if node & 1 == 1 {
            shan::<N>(&[i, &parent, &D_INTR.to_be_bytes(), sibling, &tmp])
        } else {
            shan::<N>(&[i, &parent, &D_INTR.to_be_bytes(), &tmp, sibling])
        };
        node /= 2;
    }

    tmp == *t1
}

impl<const W: u32, const H: u32, const N: usize> Lms<W, H, N> {
    /// Verify from the RFC wire formats: a `24 + n`-byte public key and a
    /// full signature, typecodes checked. This is the entry point the
    /// Appendix F conformance test drives.
    pub fn verify_bytes(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool {
        let p = p_of(W, N);
        let h = H as usize;
        if pk.len() != 24 + N || sig.len() != 4 + (4 + N + p * N) + 4 + h * N {
            return false;
        }

        let u32at = |b: &[u8], at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap());
        if u32at(pk, 0) != lmstype_of(H, N)
            || u32at(pk, 4) != otstype_of(W, N)
            || u32at(sig, 4) != otstype_of(W, N)
            || u32at(sig, 8 + N + p * N) != lmstype_of(H, N)
        {
            return false;
        }

        let mut i = [0u8; 16];
        i.copy_from_slice(&pk[8..24]);
        let arr = |b: &[u8]| -> [u8; N] { b.try_into().unwrap() };
        let t1 = arr(&pk[24..24 + N]);
        let c = arr(&sig[8..8 + N]);
        let y = sig[8 + N..8 + N + p * N].chunks(N).map(arr).collect();
        let path = sig[12 + N + p * N..].chunks(N).map(arr).collect();

        let parsed = LmsSig {
            q: u32at(sig, 0),
            c,
            y,
            path,
        };
        verify_core::<W, H, N>(&i, &t1, msg, &parsed)
    }
}

impl<const W: u32, const H: u32, const N: usize> PeriodScheme for Lms<W, H, N> {
    type SecretKey = LmsSk<W, H, N>;
    type PublicKey = LmsPk<N>;
    type Signature = LmsSig<N>;

    const NAME: &'static str = match N {
        32 => "LMS",
        24 => "LMS/192",
        _ => "LMS/128",
    };

    fn keygen(seed: &[u8; 32]) -> (Self::SecretKey, Self::PublicKey) {
        let mut i = [0u8; 16];
        i.copy_from_slice(&sha(&[seed, b"I"])[..16]);
        let ots_seed = sha(&[seed, b"seed"]);

        let mut sk = LmsSk::<W, H, N> {
            i,
            seed: ots_seed,
            t: vec![[0u8; N]; 2 << H],
            used: 0,
        };

        let end = ((1u16 << W) - 1) as u8;
        for q in 0..1u32 << H {
            // K = H(I || q || D_PBLC || chain ends): the one-time public key,
            // one hash where XMSS spends an L-tree.
            let mut kh: Vec<u8> = Vec::with_capacity(22 + p_of(W, N) * N);
            kh.extend_from_slice(&i);
            kh.extend_from_slice(&q.to_be_bytes());
            kh.extend_from_slice(&D_PBLC.to_be_bytes());
            for idx in 0..p_of(W, N) {
                kh.extend_from_slice(&chain::<N>(&i, q, idx as u16, sk.x(q, idx), 0, end));
            }
            let k = shan::<N>(&[&kh]);

            let node = (1u32 << H) + q;
            sk.t[node as usize] = shan::<N>(&[&i, &node.to_be_bytes(), &D_LEAF.to_be_bytes(), &k]);
        }
        for r in (1..1u32 << H).rev() {
            sk.t[r as usize] = shan::<N>(&[
                &i,
                &r.to_be_bytes(),
                &D_INTR.to_be_bytes(),
                &sk.t[2 * r as usize],
                &sk.t[2 * r as usize + 1],
            ]);
        }

        let pk = LmsPk {
            lmstype: lmstype_of(H, N),
            otstype: otstype_of(W, N),
            i,
            t1: sk.t[1],
        };
        (sk, pk)
    }

    fn sign(sk: &mut Self::SecretKey, msg: &[u8]) -> Self::Signature {
        assert!(
            sk.used < 1 << H,
            "period exhausted: {} one-time keys already spent",
            sk.used
        );
        let q = sk.used;
        sk.used += 1;
        sk.sign_at(q, msg)
    }

    fn verify(pk: &Self::PublicKey, msg: &[u8], sig: &Self::Signature) -> bool {
        pk.lmstype == lmstype_of(H, N)
            && pk.otstype == otstype_of(W, N)
            && verify_core::<W, H, N>(&pk.i, &pk.t1, msg, sig)
    }

    fn pk_bytes(pk: &Self::PublicKey) -> Vec<u8> {
        let mut out = pk.lmstype.to_be_bytes().to_vec();
        out.extend_from_slice(&pk.otstype.to_be_bytes());
        out.extend_from_slice(&pk.i);
        out.extend_from_slice(&pk.t1);
        out
    }

    fn sig_bytes(sig: &Self::Signature) -> Vec<u8> {
        let mut out = sig.q.to_be_bytes().to_vec();
        out.extend_from_slice(&otstype_of(W, N).to_be_bytes());
        out.extend_from_slice(&sig.c);
        for y in &sig.y {
            out.extend_from_slice(y);
        }
        out.extend_from_slice(&lmstype_of(H, N).to_be_bytes());
        for node in &sig.path {
            out.extend_from_slice(node);
        }
        out
    }

    fn keygen_at(seed: &[u8; 32], spent: u32) -> (Self::SecretKey, Self::PublicKey) {
        let (mut sk, pk) = Self::keygen(seed);
        sk.used = spent;
        (sk, pk)
    }

    fn spent(sk: &Self::SecretKey) -> u32 {
        sk.used
    }
}

#[cfg(test)]
mod param_tests {
    use super::*;

    #[test]
    fn chain_counts_and_shifts_match_the_rfcs() {
        // RFC 8554 (n = 32) and RFC 9708 (n = 24) tables, then the n = 16 extrapolation.
        assert_eq!((p_of(4, 32), ls_of(4, 32)), (67, 4));
        assert_eq!((p_of(8, 32), ls_of(8, 32)), (34, 0));
        assert_eq!((p_of(4, 24), ls_of(4, 24)), (51, 4));
        assert_eq!((p_of(8, 24), ls_of(8, 24)), (26, 0));
        assert_eq!((p_of(4, 16), ls_of(4, 16)), (35, 4));
        assert_eq!((p_of(8, 16), ls_of(8, 16)), (18, 0));
        assert_eq!(otstype_of(4, 24), 7);
        assert_eq!(lmstype_of(10, 24), 11);
    }

    #[test]
    fn n24_roundtrips_and_rejects() {
        let (mut sk, pk) = Lms::<4, 5, 24>::keygen(&[9u8; 32]);
        let sig = Lms::<4, 5, 24>::sign(&mut sk, b"m");
        assert_eq!(
            Lms::<4, 5, 24>::sig_bytes(&sig).len(),
            4 + 4 + 24 + 51 * 24 + 4 + 5 * 24
        );
        assert!(Lms::<4, 5, 24>::verify(&pk, b"m", &sig));
        assert!(!Lms::<4, 5, 24>::verify(&pk, b"n", &sig));
        assert!(Lms::<4, 5, 24>::verify_bytes(
            &Lms::<4, 5, 24>::pk_bytes(&pk),
            b"m",
            &Lms::<4, 5, 24>::sig_bytes(&sig)
        ));
    }
}
