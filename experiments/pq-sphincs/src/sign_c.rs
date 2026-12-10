//! Top-level SPHINCS+C keygen / sign / verify (sign.c in the fork).
//!
//! Signature layout (sizes for the 128s set in brackets):
//!   R [n] || fors_counter [4] || FORS sig [k*(a+1)*n] ||
//!   d x ( WOTS+C sig [len1*n] || auth path [h/d * n] || wots_counter [4] )

use crate::address::{Addr, TYPE_HASHTREE, TYPE_WOTS, TYPE_WOTSPK};
use crate::fors::{fors_pk_from_sig, fors_sign};
use crate::hash::{gen_message_random, hash_message_c, thash, Ctx, ThashMode};
use crate::merkle_c::{merkle_gen_root_c, merkle_sign_c};
use crate::params_c::{ParamsC, COUNTER_SIZE};
use crate::utils::compute_root;
use crate::wots_c::wots_c_pk_from_sig;

fn make_ctx<'a>(pc: &'a ParamsC, mode: ThashMode, pub_seed: &[u8], sk_seed: &[u8]) -> Ctx<'a> {
    Ctx { params: &pc.base, mode, pub_seed: pub_seed.to_vec(), sk_seed: sk_seed.to_vec() }
}

/// Deterministic keypair from a 3n-byte seed; formats as in plain SPHINCS+.
pub fn seed_keypair_c(pc: &ParamsC, mode: ThashMode, seed: &[u8]) -> (Vec<u8>, Vec<u8>) {
    pc.validate();
    let n = pc.base.n;
    assert_eq!(seed.len(), pc.seed_bytes());

    let ctx = make_ctx(pc, mode, &seed[2 * n..3 * n], &seed[..n]);

    let mut root = vec![0u8; n];
    merkle_gen_root_c(&mut root, &ctx, pc);

    let mut sk = Vec::with_capacity(pc.sk_bytes());
    sk.extend_from_slice(seed);
    sk.extend_from_slice(&root);

    let mut pk = Vec::with_capacity(pc.pk_bytes());
    pk.extend_from_slice(&seed[2 * n..3 * n]);
    pk.extend_from_slice(&root);

    (pk, sk)
}

/// Detached SPHINCS+C signature. Returns None if either grinding budget is
/// exhausted (the fork returns -1), which has negligible probability for
/// sane parameters.
pub fn sign_detached_c(
    pc: &ParamsC,
    mode: ThashMode,
    sk: &[u8],
    m: &[u8],
    optrand: &[u8],
) -> Option<Vec<u8>> {
    pc.validate();
    let p = &pc.base;
    let n = p.n;
    assert_eq!(sk.len(), pc.sk_bytes());
    assert_eq!(optrand.len(), n);

    let sk_prf = &sk[n..2 * n];
    let pk = &sk[2 * n..4 * n];
    let ctx = make_ctx(pc, mode, &sk[2 * n..3 * n], &sk[..n]);

    let mut sig = vec![0u8; pc.sig_bytes()];

    // R
    let mut r = vec![0u8; n];
    gen_message_random(&ctx, &mut r, sk_prf, optrand, m);
    sig[..n].copy_from_slice(&r);

    // FORS+C counter search (counter starts at 1; 0 marks failure).
    let mut fors_counter = 0u32;
    let mut found = None;
    while found.is_none() {
        fors_counter += 1;
        if fors_counter > pc.max_fors_trials() {
            return None;
        }
        found = hash_message_c(
            &ctx,
            pc.fors_zeroed_bytes(),
            pc.fors_zero_last_bits,
            &r,
            pk,
            m,
            fors_counter,
        );
    }
    let (mhash, mut tree, mut idx_leaf) = found.unwrap();
    sig[n..n + COUNTER_SIZE].copy_from_slice(&fors_counter.to_be_bytes());

    let mut wots_addr = Addr::new();
    let mut tree_addr = Addr::new();
    wots_addr.set_type(TYPE_WOTS);
    tree_addr.set_type(TYPE_HASHTREE);

    wots_addr.set_tree(tree);
    wots_addr.set_keypair(idx_leaf);

    // FORS (unchanged component; the removed tree lives in the zero bits).
    let mut root = vec![0u8; n];
    let fors_start = n + COUNTER_SIZE;
    let fors_end = fors_start + p.fors_bytes();
    fors_sign(&mut sig[fors_start..fors_end], &mut root, &mhash, &ctx, &wots_addr);

    // Hypertree with per-layer WOTS+C counters.
    let mut offset = fors_end;
    let tree_bytes = pc.wots_bytes() + p.tree_height() as usize * n;
    for i in 0..p.d {
        tree_addr.set_layer(i);
        tree_addr.set_tree(tree);

        wots_addr.copy_subtree_from(&tree_addr);
        wots_addr.set_keypair(idx_leaf);

        let counter = merkle_sign_c(
            &mut sig[offset..offset + tree_bytes],
            &mut root,
            &ctx,
            pc,
            &wots_addr,
            &mut tree_addr,
            idx_leaf,
        );
        if counter == 0 {
            return None;
        }
        offset += tree_bytes;
        sig[offset..offset + COUNTER_SIZE].copy_from_slice(&counter.to_be_bytes());
        offset += COUNTER_SIZE;

        idx_leaf = (tree & ((1 << p.tree_height()) - 1)) as u32;
        tree >>= p.tree_height();
    }

    Some(sig)
}

/// Verifies a detached SPHINCS+C signature, enforcing both grind checks:
/// nonzero counters, zero digest bits (via hash_message_c) and the WOTS+C
/// digit-sum condition (via the zeroed-pk cascade in wots_c_pk_from_sig).
pub fn verify_detached_c(pc: &ParamsC, mode: ThashMode, sig: &[u8], m: &[u8], pk: &[u8]) -> bool {
    pc.validate();
    let p = &pc.base;
    let n = p.n;
    if sig.len() != pc.sig_bytes() || pk.len() != pc.pk_bytes() {
        return false;
    }
    let pub_root = &pk[n..];
    let ctx = make_ctx(pc, mode, &pk[..n], &[]);

    let fors_counter = u32::from_be_bytes(sig[n..n + COUNTER_SIZE].try_into().unwrap());
    if fors_counter == 0 {
        return false;
    }
    let Some((mhash, mut tree, mut idx_leaf)) = hash_message_c(
        &ctx,
        pc.fors_zeroed_bytes(),
        pc.fors_zero_last_bits,
        &sig[..n],
        pk,
        m,
        fors_counter,
    ) else {
        return false;
    };

    let mut wots_addr = Addr::new();
    let mut tree_addr = Addr::new();
    let mut wots_pk_addr = Addr::new();
    wots_addr.set_type(TYPE_WOTS);
    tree_addr.set_type(TYPE_HASHTREE);
    wots_pk_addr.set_type(TYPE_WOTSPK);

    wots_addr.set_tree(tree);
    wots_addr.set_keypair(idx_leaf);

    let mut root = vec![0u8; n];
    let fors_start = n + COUNTER_SIZE;
    let fors_end = fors_start + p.fors_bytes();
    fors_pk_from_sig(&mut root, &sig[fors_start..fors_end], &mhash, &ctx, &wots_addr);

    let mut wots_pk = vec![0u8; pc.wots_bytes()];
    let mut leaf = vec![0u8; n];
    let mut offset = fors_end;
    for i in 0..p.d {
        tree_addr.set_layer(i);
        tree_addr.set_tree(tree);

        wots_addr.copy_subtree_from(&tree_addr);
        wots_addr.set_keypair(idx_leaf);

        wots_pk_addr.copy_keypair_from(&wots_addr);

        let counter_off = offset + pc.wots_bytes() + p.tree_height() as usize * n;
        let counter =
            u32::from_be_bytes(sig[counter_off..counter_off + COUNTER_SIZE].try_into().unwrap());
        if counter == 0 {
            return false;
        }

        let prev_root = root.clone();
        wots_c_pk_from_sig(&mut wots_pk, &sig[offset..], &prev_root, counter, &ctx, pc, &mut wots_addr);
        offset += pc.wots_bytes();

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
