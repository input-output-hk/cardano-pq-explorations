//! Top-level PORS+FP keygen / sign / verify over a WOTS+C hypertree
//! (the paper's Table 6 / KN25 headline combination).
//!
//! Signature layout:
//!   R [n] || fp_counter [4] || k secrets [k*n, ascending leaf index] ||
//!   auth values [m_max*n, Octopus traversal order, zero-padded] ||
//!   d x ( WOTS+C sig [len1*n] || auth path [h/d * n] || wots_counter [4] )
//!
//! The fp_counter counts from 0 (paper Algorithm 2), unlike the WOTS+C
//! counters which count from 1 with 0 as the reject marker.

use crate::address::{Addr, TYPE_HASHTREE, TYPE_WOTS, TYPE_WOTSPK};
use crate::hash::{gen_message_random, thash, Ctx, ThashMode};
use crate::merkle_c::merkle_sign_c;
use crate::params_c::COUNTER_SIZE;
use crate::params_fp::ParamsFp;
use crate::pors::{fp_sample, fts_root_from_sig, fts_sign, octopus_auth_labels};
use crate::sign_c::seed_keypair_c;
use crate::utils::compute_root;
use crate::wots_c::wots_c_pk_from_sig;

/// Grinding budget for the forced-pruning counter (our choice; the paper
/// leaves the loop unbounded).
pub const MAX_FP_TRIALS: u32 = 1 << 30;

/// Keys are identical to SPHINCS+C's (the hypertree is unchanged).
pub fn seed_keypair_fp(fp: &ParamsFp, mode: ThashMode, seed: &[u8]) -> (Vec<u8>, Vec<u8>) {
    fp.validate();
    seed_keypair_c(&fp.pc, mode, seed)
}

/// Detached PORS+FP signature; None if a grinding budget is exhausted.
pub fn sign_detached_fp(
    fp: &ParamsFp,
    mode: ThashMode,
    sk: &[u8],
    m: &[u8],
    optrand: &[u8],
) -> Option<Vec<u8>> {
    fp.validate();
    let p = &fp.pc.base;
    let n = p.n;
    assert_eq!(sk.len(), fp.sk_bytes());
    assert_eq!(optrand.len(), n);

    let sk_prf = &sk[n..2 * n];
    let pk = &sk[2 * n..4 * n];
    let ctx = Ctx { params: p, mode, pub_seed: sk[2 * n..3 * n].to_vec(), sk_seed: sk[..n].to_vec() };

    let mut sig = vec![0u8; fp.sig_bytes()];

    let mut r = vec![0u8; n];
    gen_message_random(&ctx, &mut r, sk_prf, optrand, m);
    sig[..n].copy_from_slice(&r);

    // Forced-pruning grind: each counter re-samples both the hypertree
    // position and the subset; accept when the Octopus set fits.
    let mut counter = 0u32;
    let indices = loop {
        let indices = fp_sample(&ctx, fp, &r, pk, m, counter);
        if octopus_auth_labels(fp, &indices.subset).len() <= fp.m_max as usize {
            break indices;
        }
        counter += 1;
        if counter >= MAX_FP_TRIALS {
            return None;
        }
    };
    sig[n..n + COUNTER_SIZE].copy_from_slice(&counter.to_be_bytes());

    let (mut tree, mut idx_leaf) = (indices.tree, indices.leaf_idx);

    let mut wots_addr = Addr::new();
    let mut tree_addr = Addr::new();
    wots_addr.set_type(TYPE_WOTS);
    tree_addr.set_type(TYPE_HASHTREE);

    wots_addr.set_tree(tree);
    wots_addr.set_keypair(idx_leaf);

    // FTS: the address scheme mirrors fors_sign (keypair fields copied).
    let mut fts_addr = Addr::new();
    fts_addr.copy_keypair_from(&wots_addr);

    let mut root = vec![0u8; n];
    let fts_start = n + COUNTER_SIZE;
    let fts_end = fts_start + (fp.k as usize + fp.m_max as usize) * n;
    fts_sign(&mut sig[fts_start..fts_end], &mut root, &indices.subset, &ctx, fp, &fts_addr);

    // WOTS+C hypertree, as in SPHINCS+C.
    let mut offset = fts_end;
    let tree_bytes = fp.pc.wots_bytes() + p.tree_height() as usize * n;
    for i in 0..p.d {
        tree_addr.set_layer(i);
        tree_addr.set_tree(tree);

        wots_addr.copy_subtree_from(&tree_addr);
        wots_addr.set_keypair(idx_leaf);

        let wots_counter = merkle_sign_c(
            &mut sig[offset..offset + tree_bytes],
            &mut root,
            &ctx,
            &fp.pc,
            &wots_addr,
            &mut tree_addr,
            idx_leaf,
        );
        if wots_counter == 0 {
            return None;
        }
        offset += tree_bytes;
        sig[offset..offset + COUNTER_SIZE].copy_from_slice(&wots_counter.to_be_bytes());
        offset += COUNTER_SIZE;

        idx_leaf = (tree & ((1 << p.tree_height()) - 1)) as u32;
        tree >>= p.tree_height();
    }

    Some(sig)
}

/// Verifies a detached PORS+FP signature, enforcing the forced-pruning
/// condition (|Octopus| <= m_max), zero padding, and the WOTS+C checks.
pub fn verify_detached_fp(fp: &ParamsFp, mode: ThashMode, sig: &[u8], m: &[u8], pk: &[u8]) -> bool {
    fp.validate();
    let p = &fp.pc.base;
    let n = p.n;
    if sig.len() != fp.sig_bytes() || pk.len() != fp.pk_bytes() {
        return false;
    }
    let pub_root = &pk[n..];
    let ctx = Ctx { params: p, mode, pub_seed: pk[..n].to_vec(), sk_seed: Vec::new() };

    let counter = u32::from_be_bytes(sig[n..n + COUNTER_SIZE].try_into().unwrap());
    let indices = fp_sample(&ctx, fp, &sig[..n], pk, m, counter);
    let (mut tree, mut idx_leaf) = (indices.tree, indices.leaf_idx);

    let mut wots_addr = Addr::new();
    let mut tree_addr = Addr::new();
    let mut wots_pk_addr = Addr::new();
    wots_addr.set_type(TYPE_WOTS);
    tree_addr.set_type(TYPE_HASHTREE);
    wots_pk_addr.set_type(TYPE_WOTSPK);

    wots_addr.set_tree(tree);
    wots_addr.set_keypair(idx_leaf);

    let mut fts_addr = Addr::new();
    fts_addr.copy_keypair_from(&wots_addr);

    let mut root = vec![0u8; n];
    let fts_start = n + COUNTER_SIZE;
    let fts_end = fts_start + (fp.k as usize + fp.m_max as usize) * n;
    if fts_root_from_sig(&mut root, &sig[fts_start..fts_end], &indices.subset, &ctx, fp, &fts_addr)
        .is_none()
    {
        return false;
    }

    let mut wots_pk = vec![0u8; fp.pc.wots_bytes()];
    let mut leaf = vec![0u8; n];
    let mut offset = fts_end;
    for i in 0..p.d {
        tree_addr.set_layer(i);
        tree_addr.set_tree(tree);

        wots_addr.copy_subtree_from(&tree_addr);
        wots_addr.set_keypair(idx_leaf);

        wots_pk_addr.copy_keypair_from(&wots_addr);

        let counter_off = offset + fp.pc.wots_bytes() + p.tree_height() as usize * n;
        let wots_counter =
            u32::from_be_bytes(sig[counter_off..counter_off + COUNTER_SIZE].try_into().unwrap());
        if wots_counter == 0 {
            return false;
        }

        let prev_root = root.clone();
        wots_c_pk_from_sig(
            &mut wots_pk,
            &sig[offset..],
            &prev_root,
            wots_counter,
            &ctx,
            &fp.pc,
            &mut wots_addr,
        );
        offset += fp.pc.wots_bytes();

        thash(&mut leaf, &wots_pk, &ctx, &wots_pk_addr);

        compute_root(
            &mut root,
            &leaf,
            idx_leaf,
            0,
            &sig[offset..],
            p.tree_height(),
            &ctx,
            &mut tree_addr,
        );
        offset += p.tree_height() as usize * n + COUNTER_SIZE;

        idx_leaf = (tree & ((1 << p.tree_height()) - 1)) as u32;
        tree >>= p.tree_height();
    }

    root == pub_root
}
