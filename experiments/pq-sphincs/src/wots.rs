//! WOTS+ (wots.c / wotsx1.c in the reference).

use crate::address::{Addr, TYPE_WOTS, TYPE_WOTSPRF};
use crate::hash::{prf_addr, thash, thash_inplace, u64_to_bytes, Ctx};
use crate::params::Params;

/// Interprets `input` as a bit stream of base-w integers: FIPS 205's
/// base_2b, which also handles log2(w) values that do not divide 8
/// (e.g. w = 32, used by the FD24 E-2 set). For w = 4/16/256 the output
/// is identical to the reference's byte-aligned base_w.
fn base_w(output: &mut [u32], input: &[u8], p: &Params) {
    let logw = p.logw();
    let mut in_idx = 0;
    let mut total: u32 = 0;
    let mut bits = 0;
    for out in output.iter_mut() {
        while bits < logw {
            // When log2(w) does not divide 8, the final chunk can run past
            // the input; the input is treated as zero-padded on the right.
            total = (total << 8) | input.get(in_idx).copied().unwrap_or(0) as u32;
            in_idx += 1;
            bits += 8;
        }
        bits -= logw;
        *out = (total >> bits) & (p.w - 1);
    }
}

fn wots_checksum(csum_base_w: &mut [u32], msg_base_w: &[u32], p: &Params) {
    let len2 = p.wots_len2();
    let logw = p.logw();
    let mut csum: u64 = 0;
    for &a in msg_base_w {
        csum += (p.w - 1 - a) as u64;
    }
    // Shift so the expected empty zero bits are the least significant.
    csum <<= (8 - ((len2 as u32 * logw) % 8)) % 8;
    let mut csum_bytes = vec![0u8; (len2 * logw as usize).div_ceil(8)];
    u64_to_bytes(&mut csum_bytes, csum);
    base_w(csum_base_w, &csum_bytes, p);
}

/// Chain lengths (message part plus checksum part) for an n-byte message.
pub fn chain_lengths(p: &Params, msg: &[u8]) -> Vec<u32> {
    let mut lengths = vec![0u32; p.wots_len()];
    let (msg_part, csum_part) = lengths.split_at_mut(p.wots_len1());
    base_w(msg_part, msg, p);
    wots_checksum(csum_part, msg_part, p);
    lengths
}

/// Iterates the chaining function `steps` times starting from position
/// `start`, in place.
pub(crate) fn gen_chain(value: &mut [u8], start: u32, steps: u32, ctx: &Ctx, addr: &mut Addr) {
    let w = ctx.params.w;
    let mut i = start;
    while i < start + steps && i < w {
        addr.set_hash(i);
        thash_inplace(value, ctx, addr);
        i += 1;
    }
}

/// Recovers a WOTS public key (len*n bytes) from a signature and message.
pub fn wots_pk_from_sig(pk: &mut [u8], sig: &[u8], msg: &[u8], ctx: &Ctx, addr: &mut Addr) {
    let p = ctx.params;
    let n = p.n;
    let lengths = chain_lengths(p, msg);

    for (i, &start) in lengths.iter().enumerate() {
        addr.set_chain(i as u32);
        pk[i * n..(i + 1) * n].copy_from_slice(&sig[i * n..(i + 1) * n]);
        gen_chain(&mut pk[i * n..(i + 1) * n], start, p.w - 1 - start, ctx, addr);
    }
}

/// Generates the WOTS leaf (the hash of the public key) at `leaf_idx`.
/// When `leaf_idx == sign_leaf`, the intermediate chain values selected by
/// `steps` are written into `wots_sig` — pk generation and signing share one
/// chain traversal, as in wotsx1.c. The number of chains is `steps.len()`,
/// so the same routine serves WOTS (len1+len2) and WOTS+C (len1 only).
#[allow(clippy::too_many_arguments)]
pub fn wots_gen_leaf(
    dest: &mut [u8],
    ctx: &Ctx,
    leaf_idx: u32,
    sign_leaf: u32,
    steps: &[u32],
    wots_sig: &mut [u8],
    leaf_addr: &mut Addr,
    pk_addr: &mut Addr,
) {
    let p = ctx.params;
    let n = p.n;
    let signing = leaf_idx == sign_leaf;

    leaf_addr.set_keypair(leaf_idx);
    pk_addr.set_keypair(leaf_idx);

    let mut pk_buffer = vec![0u8; steps.len() * n];
    for i in 0..steps.len() {
        let buffer = &mut pk_buffer[i * n..(i + 1) * n];
        let wots_k = if signing { Some(steps[i]) } else { None };

        leaf_addr.set_chain(i as u32);
        leaf_addr.set_hash(0);
        leaf_addr.set_type(TYPE_WOTSPRF);
        prf_addr(buffer, ctx, leaf_addr);
        leaf_addr.set_type(TYPE_WOTS);

        let mut k = 0u32;
        loop {
            if wots_k == Some(k) {
                wots_sig[i * n..(i + 1) * n].copy_from_slice(buffer);
            }
            if k == p.w - 1 {
                break;
            }
            leaf_addr.set_hash(k);
            thash_inplace(buffer, ctx, leaf_addr);
            k += 1;
        }
    }

    thash(dest, &pk_buffer, ctx, pk_addr);
}
