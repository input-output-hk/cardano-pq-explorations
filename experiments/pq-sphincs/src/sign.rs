//! Top-level keygen / sign / verify (sign.c in the reference).
//!
//! Key formats match the reference exactly:
//!   sk: SK.seed || SK.prf || PK.seed || PK.root   (4n bytes)
//!   pk: PK.seed || PK.root                        (2n bytes)

use crate::address::{Addr, TYPE_HASHTREE, TYPE_WOTS, TYPE_WOTSPK};
use crate::fors::{fors_pk_from_sig, fors_sign};
use crate::hash::{gen_message_random, hash_message, thash, Ctx, ThashMode};
use crate::merkle::{merkle_gen_root, merkle_sign};
use crate::params::Params;
use crate::utils::compute_root;
use crate::wots::wots_pk_from_sig;

fn validate(params: &Params, mode: ThashMode) {
    params.validate();
    if mode == ThashMode::Sha2Simple {
        // The reference switches to SHA-512 for n >= 24; not ported.
        assert!(params.n < 24, "Sha2Simple only supports level-1 sizes (n < 24)");
    }
}

/// Deterministic keypair from a 3n-byte seed (SK.seed || SK.prf || PK.seed).
pub fn seed_keypair(params: &Params, mode: ThashMode, seed: &[u8]) -> (Vec<u8>, Vec<u8>) {
    validate(params, mode);
    let n = params.n;
    assert_eq!(seed.len(), params.seed_bytes());

    let ctx = Ctx {
        params,
        mode,
        pub_seed: seed[2 * n..3 * n].to_vec(),
        sk_seed: seed[..n].to_vec(),
    };

    let mut root = vec![0u8; n];
    merkle_gen_root(&mut root, &ctx);

    let mut sk = Vec::with_capacity(params.sk_bytes());
    sk.extend_from_slice(seed);
    sk.extend_from_slice(&root);

    let mut pk = Vec::with_capacity(params.pk_bytes());
    pk.extend_from_slice(&seed[2 * n..3 * n]);
    pk.extend_from_slice(&root);

    (pk, sk)
}

/// Detached signature. `optrand` (n bytes) is the randomizer input; pass
/// fresh randomness for hedged signing or a fixed value for deterministic
/// signing (the KAT flow supplies it from the NIST DRBG).
pub fn sign_detached(params: &Params, mode: ThashMode, sk: &[u8], m: &[u8], optrand: &[u8]) -> Vec<u8> {
    validate(params, mode);
    let n = params.n;
    assert_eq!(sk.len(), params.sk_bytes());
    assert_eq!(optrand.len(), n);

    let sk_prf = &sk[n..2 * n];
    let pk = &sk[2 * n..4 * n];

    let ctx = Ctx {
        params,
        mode,
        pub_seed: sk[2 * n..3 * n].to_vec(),
        sk_seed: sk[..n].to_vec(),
    };

    let mut sig = vec![0u8; params.sig_bytes()];

    // R
    gen_message_random(&ctx, &mut sig[..n], sk_prf, optrand, m);

    let (mhash, mut tree, mut idx_leaf) = hash_message(&ctx, &sig[..n], pk, m);

    let mut wots_addr = Addr::new();
    let mut tree_addr = Addr::new();
    wots_addr.set_type(TYPE_WOTS);
    tree_addr.set_type(TYPE_HASHTREE);

    wots_addr.set_tree(tree);
    wots_addr.set_keypair(idx_leaf);

    // FORS
    let mut root = vec![0u8; n];
    let fors_end = n + params.fors_bytes();
    fors_sign(&mut sig[n..fors_end], &mut root, &mhash, &ctx, &wots_addr);

    // Hypertree
    let mut offset = fors_end;
    let layer_bytes = params.wots_bytes() + params.tree_height() as usize * n;
    for i in 0..params.d {
        tree_addr.set_layer(i);
        tree_addr.set_tree(tree);

        wots_addr.copy_subtree_from(&tree_addr);
        wots_addr.set_keypair(idx_leaf);

        merkle_sign(
            &mut sig[offset..offset + layer_bytes],
            &mut root,
            &ctx,
            &wots_addr,
            &mut tree_addr,
            idx_leaf,
        );
        offset += layer_bytes;

        idx_leaf = (tree & ((1 << params.tree_height()) - 1)) as u32;
        tree >>= params.tree_height();
    }

    sig
}

/// Verifies a detached signature.
pub fn verify_detached(params: &Params, mode: ThashMode, sig: &[u8], m: &[u8], pk: &[u8]) -> bool {
    validate(params, mode);
    let n = params.n;
    if sig.len() != params.sig_bytes() || pk.len() != params.pk_bytes() {
        return false;
    }
    let pub_root = &pk[n..];

    let ctx = Ctx {
        params,
        mode,
        pub_seed: pk[..n].to_vec(),
        sk_seed: Vec::new(),
    };

    let mut wots_addr = Addr::new();
    let mut tree_addr = Addr::new();
    let mut wots_pk_addr = Addr::new();
    wots_addr.set_type(TYPE_WOTS);
    tree_addr.set_type(TYPE_HASHTREE);
    wots_pk_addr.set_type(TYPE_WOTSPK);

    let (mhash, mut tree, mut idx_leaf) = hash_message(&ctx, &sig[..n], pk, m);

    wots_addr.set_tree(tree);
    wots_addr.set_keypair(idx_leaf);

    let mut root = vec![0u8; n];
    let fors_end = n + params.fors_bytes();
    fors_pk_from_sig(&mut root, &sig[n..fors_end], &mhash, &ctx, &wots_addr);

    let mut wots_pk = vec![0u8; params.wots_bytes()];
    let mut leaf = vec![0u8; n];
    let mut offset = fors_end;
    for i in 0..params.d {
        tree_addr.set_layer(i);
        tree_addr.set_tree(tree);

        wots_addr.copy_subtree_from(&tree_addr);
        wots_addr.set_keypair(idx_leaf);

        wots_pk_addr.copy_keypair_from(&wots_addr);

        let prev_root = root.clone();
        wots_pk_from_sig(&mut wots_pk, &sig[offset..], &prev_root, &ctx, &mut wots_addr);
        offset += params.wots_bytes();

        thash(&mut leaf, &wots_pk, &ctx, &wots_pk_addr);

        compute_root(
            &mut root,
            &leaf,
            idx_leaf,
            0,
            &sig[offset..],
            params.tree_height(),
            &ctx,
            &mut tree_addr,
        );
        offset += params.tree_height() as usize * n;

        idx_leaf = (tree & ((1 << params.tree_height()) - 1)) as u32;
        tree >>= params.tree_height();
    }

    root == pub_root
}
