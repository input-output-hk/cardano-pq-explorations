//! Hash-function instantiations of the SPHINCS+ hash families:
//! SHAKE256 (hash_shake.c, thash_shake_{robust,simple}.c) and SHA-256
//! (hash_sha2.c, thash_sha2_simple.c). SHA-256 only supports n <= 24
//! (level 1), where the reference never switches to SHA-512.

use sha2::{Digest, Sha256};
use sha3::digest::{ExtendableOutput, Update, XofReader};
use sha3::Shake256;

use crate::address::Addr;
use crate::params::Params;

/// Primitive × tweak flavour of the tweakable hash T(PK.seed, ADRS, msg).
///
/// Robust first derives an MGF1 bitmask from (PK.seed, ADRS) and XORs it
/// into the input before hashing, so each thash costs 2+ primitive calls;
/// its proof needs only second-preimage resistance. Simple hashes the
/// prefix-keyed input directly (1 call) under a stronger assumption.
/// FIPS 205 standardized simple only; robust exists here because the
/// SPHINCS+C fork and its KAT vectors use it.
///
/// The SHA-256 variant keys with PK.seed padded to a full block (a
/// midstate the reference caches; we recompute) and uses the compressed
/// 22-byte ADRS, and on SHA-NI hardware each call is several times cheaper
/// than a Keccak permutation — hence `Sha2Simple` is the
/// production-relevant mode. SHA-256 supports n <= 24 only (no SHA-512
/// switch, see module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThashMode {
    ShakeRobust,
    ShakeSimple,
    Sha2Simple,
}

const SHA256_BLOCK_BYTES: usize = 64;
const SHA256_OUTPUT_BYTES: usize = 32;

/// Global hash-invocation counter for the benchmark harness. Counts one
/// per primitive call (SHAKE256 finalize or SHA-256 digest), regardless of
/// input length — so a robust thash counts 2, MGF1 counts one per block.
/// Not a compression-function count; conventions differ per cost model.
pub mod stats {
    use std::sync::atomic::{AtomicU64, Ordering};

    static HASH_CALLS: AtomicU64 = AtomicU64::new(0);

    pub fn reset() {
        HASH_CALLS.store(0, Ordering::Relaxed);
    }

    pub fn hash_calls() -> u64 {
        HASH_CALLS.load(Ordering::Relaxed)
    }

    #[inline]
    pub(crate) fn bump() {
        HASH_CALLS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Signing/verification context: parameters, seeds, thash flavour.
/// `sk_seed` is empty when verifying.
pub struct Ctx<'a> {
    pub params: &'a Params,
    pub mode: ThashMode,
    pub pub_seed: Vec<u8>,
    pub sk_seed: Vec<u8>,
}

fn shake256(out: &mut [u8], parts: &[&[u8]]) {
    stats::bump();
    let mut h = Shake256::default();
    for p in parts {
        h.update(p);
    }
    h.finalize_xof().read(out);
}

/// Incremental SHAKE256 reader over the concatenated parts (the PORS+FP
/// hash-to-subset stream reads from this on demand).
pub fn shake256_xof(parts: &[&[u8]]) -> impl XofReader {
    stats::bump();
    let mut h = Shake256::default();
    for p in parts {
        h.update(p);
    }
    h.finalize_xof()
}

pub fn sha256_parts(parts: &[&[u8]]) -> [u8; SHA256_OUTPUT_BYTES] {
    stats::bump();
    let mut h = Sha256::new();
    for p in parts {
        Digest::update(&mut h, p);
    }
    h.finalize().into()
}

/// MGF1-SHA-256 (sha2.c in the reference).
fn mgf1_256(out: &mut [u8], seed: &[u8]) {
    let mut counter = 0u32;
    for chunk in out.chunks_mut(SHA256_OUTPUT_BYTES) {
        let block = sha256_parts(&[seed, &counter.to_be_bytes()]);
        chunk.copy_from_slice(&block[..chunk.len()]);
        counter += 1;
    }
}

/// pub_seed zero-padded to one SHA-256 block, hashed before every SHA-2
/// thash/PRF call (the reference caches this as a midstate; we recompute).
fn sha2_seed_block(pub_seed: &[u8]) -> [u8; SHA256_BLOCK_BYTES] {
    let mut block = [0u8; SHA256_BLOCK_BYTES];
    block[..pub_seed.len()].copy_from_slice(pub_seed);
    block
}

/// HMAC-SHA-256, truncated by the caller (gen_message_random in hash_sha2.c).
fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; SHA256_OUTPUT_BYTES] {
    assert!(key.len() <= SHA256_BLOCK_BYTES);
    let mut ipad = [0x36u8; SHA256_BLOCK_BYTES];
    let mut opad = [0x5cu8; SHA256_BLOCK_BYTES];
    for (i, &k) in key.iter().enumerate() {
        ipad[i] ^= k;
        opad[i] ^= k;
    }
    let mut h = Sha256::new();
    Digest::update(&mut h, ipad);
    for p in parts {
        Digest::update(&mut h, p);
    }
    let inner: [u8; 32] = h.finalize().into();
    sha256_parts(&[&opad, &inner])
}

/// PRF(pub_seed, sk_seed, addr).
pub fn prf_addr(out: &mut [u8], ctx: &Ctx, addr: &Addr) {
    match ctx.mode {
        ThashMode::ShakeRobust | ThashMode::ShakeSimple => {
            shake256(out, &[&ctx.pub_seed, addr.bytes(), &ctx.sk_seed]);
        }
        ThashMode::Sha2Simple => {
            let digest = sha256_parts(&[
                &sha2_seed_block(&ctx.pub_seed),
                &addr.compressed(),
                &ctx.sk_seed,
            ]);
            out.copy_from_slice(&digest[..ctx.params.n]);
        }
    }
}

/// R = PRF_msg(SK.prf, optrand, m).
pub fn gen_message_random(ctx: &Ctx, r: &mut [u8], sk_prf: &[u8], optrand: &[u8], m: &[u8]) {
    match ctx.mode {
        ThashMode::ShakeRobust | ThashMode::ShakeSimple => {
            shake256(r, &[sk_prf, optrand, m]);
        }
        ThashMode::Sha2Simple => {
            let mac = hmac_sha256(sk_prf, &[optrand, m]);
            r.copy_from_slice(&mac[..ctx.params.n]);
        }
    }
}

/// H_msg: digest plus hypertree/leaf indices from (R, pk, m).
pub fn hash_message(ctx: &Ctx, r: &[u8], pk: &[u8], m: &[u8]) -> (Vec<u8>, u64, u32) {
    let p = ctx.params;
    let tree_bits = p.tree_height() * (p.d - 1);
    let tree_bytes = tree_bits.div_ceil(8) as usize;
    let leaf_bits = p.tree_height();
    let leaf_bytes = leaf_bits.div_ceil(8) as usize;
    let fors_msg_bytes = p.fors_msg_bytes();

    let mut buf = vec![0u8; fors_msg_bytes + tree_bytes + leaf_bytes];
    match ctx.mode {
        ThashMode::ShakeRobust | ThashMode::ShakeSimple => {
            shake256(&mut buf, &[r, pk, m]);
        }
        ThashMode::Sha2Simple => {
            // MGF1-SHA-256(R || PK.seed || SHA-256(R || pk || m)).
            let inner = sha256_parts(&[r, pk, m]);
            let mut seed = Vec::with_capacity(2 * p.n + SHA256_OUTPUT_BYTES);
            seed.extend_from_slice(r);
            seed.extend_from_slice(&pk[..p.n]);
            seed.extend_from_slice(&inner);
            mgf1_256(&mut buf, &seed);
        }
    }

    let digest = buf[..fors_msg_bytes].to_vec();

    let tree = if p.d == 1 {
        0
    } else {
        bytes_to_u64(&buf[fors_msg_bytes..fors_msg_bytes + tree_bytes])
            & (u64::MAX >> (64 - tree_bits))
    };

    let leaf_idx = (bytes_to_u64(&buf[fors_msg_bytes + tree_bytes..]) as u32)
        & (u32::MAX >> (32 - leaf_bits));

    (digest, tree, leaf_idx)
}

/// Tweakable hash over `input` (a multiple of n bytes). `out` is n bytes.
pub fn thash(out: &mut [u8], input: &[u8], ctx: &Ctx, addr: &Addr) {
    // Not redundant: out.len() sets the SHAKE squeeze length, so a wrong
    // size would silently truncate/extend the digest instead of panicking.
    assert_eq!(out.len(), ctx.params.n);
    match ctx.mode {
        ThashMode::ShakeRobust => {
            let mut bitmask = vec![0u8; input.len()];
            shake256(&mut bitmask, &[&ctx.pub_seed, addr.bytes()]);
            for (b, m) in bitmask.iter_mut().zip(input) {
                *b ^= m;
            }
            shake256(out, &[&ctx.pub_seed, addr.bytes(), &bitmask]);
        }
        ThashMode::ShakeSimple => {
            shake256(out, &[&ctx.pub_seed, addr.bytes(), input]);
        }
        ThashMode::Sha2Simple => {
            let digest =
                sha256_parts(&[&sha2_seed_block(&ctx.pub_seed), &addr.compressed(), input]);
            out.copy_from_slice(&digest[..ctx.params.n]);
        }
    }
}

/// In-place variant for chain iteration: value <- thash(value).
pub fn thash_inplace(value: &mut [u8], ctx: &Ctx, addr: &Addr) {
    let mut out = vec![0u8; ctx.params.n];
    thash(&mut out, value, ctx, addr);
    value.copy_from_slice(&out);
}

/// Bitmask for a split thash over `blocks` n-byte inputs
/// (thash_init_bitmask in the SPHINCS+C fork). The WOTS+C grind computes
/// this once with the counter field still zero, then varies only the
/// counter in `thash_with_bitmask`. All-zero for the simple flavours.
pub fn thash_bitmask(ctx: &Ctx, addr: &Addr, blocks: usize) -> Vec<u8> {
    let mut bitmask = vec![0u8; blocks * ctx.params.n];
    if ctx.mode == ThashMode::ShakeRobust {
        shake256(&mut bitmask, &[&ctx.pub_seed, addr.bytes()]);
    }
    bitmask
}

/// Second half of the split thash (thash_fin in the fork): the address may
/// have changed (counter set) since the bitmask was generated.
pub fn thash_with_bitmask(out: &mut [u8], input: &[u8], ctx: &Ctx, addr: &Addr, bitmask: &[u8]) {
    match ctx.mode {
        ThashMode::ShakeRobust | ThashMode::ShakeSimple => {
            let masked: Vec<u8> = input.iter().zip(bitmask).map(|(a, b)| a ^ b).collect();
            shake256(out, &[&ctx.pub_seed, addr.bytes(), &masked]);
        }
        ThashMode::Sha2Simple => {
            let masked: Vec<u8> = input.iter().zip(bitmask).map(|(a, b)| a ^ b).collect();
            let digest =
                sha256_parts(&[&sha2_seed_block(&ctx.pub_seed), &addr.compressed(), &masked]);
            out.copy_from_slice(&digest[..ctx.params.n]);
        }
    }
}

/// FORS+C H_msg (hash_with_counter in the fork): SHAKE256(R || pk || m ||
/// counter_be4), squeezing zeroed-prefix || FORS digest || tree || leaf.
/// Returns None when the first `fors_zero_last_bits` (taken as the low bits
/// of the big-endian value of the zeroed prefix) are not all zero.
pub fn hash_message_c(
    ctx: &Ctx,
    zeroed_bytes: usize,
    zero_bits: u32,
    r: &[u8],
    pk: &[u8],
    m: &[u8],
    counter: u32,
) -> Option<(Vec<u8>, u64, u32)> {
    let p = ctx.params;
    let tree_bits = p.tree_height() * (p.d - 1);
    let tree_bytes = (tree_bits as usize).div_ceil(8);
    let leaf_bits = p.tree_height();
    let leaf_bytes = (leaf_bits as usize).div_ceil(8);
    let fors_msg_bytes = p.fors_msg_bytes();

    let mut buf = vec![0u8; zeroed_bytes + fors_msg_bytes + tree_bytes + leaf_bytes];
    match ctx.mode {
        ThashMode::ShakeRobust | ThashMode::ShakeSimple => {
            shake256(&mut buf, &[r, pk, m, &counter.to_be_bytes()]);
        }
        ThashMode::Sha2Simple => {
            // Mirrors the fork's hash_sha2.c: the counter joins the inner
            // seed hash, digest via MGF1 as in plain SPHINCS+.
            let inner = sha256_parts(&[r, pk, m, &counter.to_be_bytes()]);
            let mut seed = Vec::with_capacity(2 * p.n + SHA256_OUTPUT_BYTES);
            seed.extend_from_slice(r);
            seed.extend_from_slice(&pk[..p.n]);
            seed.extend_from_slice(&inner);
            mgf1_256(&mut buf, &seed);
        }
    }

    let mask = (1u64 << zero_bits) - 1;
    if bytes_to_u64(&buf[..zeroed_bytes]) & mask != 0 {
        return None;
    }

    let digest = buf[zeroed_bytes..zeroed_bytes + fors_msg_bytes].to_vec();
    let rest = &buf[zeroed_bytes + fors_msg_bytes..];

    let tree = bytes_to_u64(&rest[..tree_bytes]) & (u64::MAX >> (64 - tree_bits));
    let leaf_idx =
        (bytes_to_u64(&rest[tree_bytes..]) as u32) & (u32::MAX >> (32 - leaf_bits));

    Some((digest, tree, leaf_idx))
}

pub fn bytes_to_u64(input: &[u8]) -> u64 {
    let mut r = 0u64;
    for &b in input {
        r = (r << 8) | b as u64;
    }
    r
}

pub fn u64_to_bytes(out: &mut [u8], mut value: u64) {
    for b in out.iter_mut().rev() {
        *b = value as u8;
        value >>= 8;
    }
}
