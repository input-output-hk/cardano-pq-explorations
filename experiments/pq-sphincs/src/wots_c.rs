//! WOTS+C (wots.c in the SPHINCS+C fork): checksum chains removed; instead
//! the n-byte message is compressed once more through a type-7 tweakable
//! hash carrying a ground counter, and the digest is only valid when its
//! digit sum equals the public constant S_{w,n} and its trailing
//! `wots_zero_bits` bits are zero.

use crate::address::{Addr, TYPE_COMPRESS_WOTS};
use crate::hash::{thash_bitmask, thash_with_bitmask, Ctx};
use crate::params_c::ParamsC;
use crate::wots::gen_chain;

/// LSB-first base-w extraction (the fork's rewritten base_w, which supports
/// any log2(w) <= 8; same bit order as FORS's message_to_indices).
pub fn base_w_lsb(output: &mut [u32], input: &[u8], logw: u32) {
    let mut offset = 0usize;
    for out in output.iter_mut() {
        *out = 0;
        for j in 0..logw {
            *out ^= (((input[offset >> 3] >> (offset & 0x7)) & 0x1) as u32) << j;
            offset += 1;
        }
    }
}

/// Digits and their checksum for a compressed digest.
pub fn chain_lengths_c(pc: &ParamsC, digest: &[u8]) -> (Vec<u32>, u32) {
    let mut lengths = vec![0u32; pc.wots_len()];
    base_w_lsb(&mut lengths, digest, pc.base.logw());
    let csum = lengths.iter().map(|&a| pc.base.w - 1 - a).sum();
    (lengths, csum)
}

/// The type-7 compression address for the WOTS+C keypair addressed by
/// `wots_addr` (layer, tree, keypair copied; counter still zero).
pub fn compress_addr(wots_addr: &Addr) -> Addr {
    let mut addr = Addr::new();
    addr.set_type(TYPE_COMPRESS_WOTS);
    addr.copy_keypair_from(wots_addr);
    addr
}

/// Does `digest` satisfy the WOTS+C conditions?
pub fn digest_ok(pc: &ParamsC, digest: &[u8], csum: u32) -> bool {
    csum == pc.wanted_checksum() && digest[pc.base.n - 1] & pc.wots_zero_mask() == 0
}

/// Recovers a WOTS+C public key (len*n bytes) from a signature, message and
/// counter. On a failed checksum or zero-bits condition the public key is
/// zeroed, which cascades to a root mismatch (the fork zeroes only the
/// first 2n bytes and leaves the rest uninitialised; zeroing everything is
/// the deterministic version of the same rejection).
pub fn wots_c_pk_from_sig(
    pk: &mut [u8],
    sig: &[u8],
    msg: &[u8],
    counter: u32,
    ctx: &Ctx,
    pc: &ParamsC,
    addr: &mut Addr,
) {
    let n = pc.base.n;

    let mut cmp_addr = compress_addr(addr);
    let bitmask = thash_bitmask(ctx, &cmp_addr, 1);
    cmp_addr.set_counter(counter);
    let mut digest = vec![0u8; n];
    thash_with_bitmask(&mut digest, msg, ctx, &cmp_addr, &bitmask);

    let (lengths, csum) = chain_lengths_c(pc, &digest);

    if !digest_ok(pc, &digest, csum) {
        pk.fill(0);
        return;
    }

    for (i, &start) in lengths.iter().enumerate() {
        addr.set_chain(i as u32);
        pk[i * n..(i + 1) * n].copy_from_slice(&sig[i * n..(i + 1) * n]);
        gen_chain(&mut pk[i * n..(i + 1) * n], start, pc.base.w - 1 - start, ctx, addr);
    }
}

/// Signing-side counter search (the loop in the fork's merkle_sign): finds
/// the counter making `msg`'s compressed digest valid and returns it with
/// the chain lengths, or None if the trial budget is exhausted.
pub fn find_counter(
    pc: &ParamsC,
    ctx: &Ctx,
    msg: &[u8],
    wots_addr: &Addr,
) -> Option<(u32, Vec<u32>)> {
    let n = pc.base.n;
    let mut cmp_addr = compress_addr(wots_addr);
    let bitmask = thash_bitmask(ctx, &cmp_addr, 1);
    let mut digest = vec![0u8; n];

    let mut counter = 0u32;
    loop {
        counter += 1;
        if counter > pc.max_wots_trials() {
            return None;
        }
        cmp_addr.set_counter(counter);
        thash_with_bitmask(&mut digest, msg, ctx, &cmp_addr, &bitmask);
        if digest[n - 1] & pc.wots_zero_mask() == 0 {
            let (lengths, csum) = chain_lengths_c(pc, &digest);
            if csum == pc.wanted_checksum() {
                return Some((counter, lengths));
            }
        }
    }
}
