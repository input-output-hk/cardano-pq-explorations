//! Signing with the top hypertree tree cached.
//!
//! Key generation already builds the whole top-layer tree (layer d - 1,
//! tree 0) to obtain PK.root; the reference then throws it away and every
//! signature rebuilds it. A signer that keeps it (`TopTree`, 2^(h/d + 1) - 1
//! public nodes, so 16-130 KB at the reduced-budget geometries) pays only the
//! one selected WOTS leaf plus the lower layers per signature. This is the
//! "cache part or all of the hypertree" that SP 800-230 permits, and it is
//! what a KES leaf gets for free because the sum composition regenerates
//! each period's key from its seed anyway (`pq-kes`).
//!
//! Nothing in the cache is secret: the nodes are hashes of WOTS public keys.
//! FORS instances are per hypertree leaf and cannot be pre-built.
//!
//! Wire format is identical to `sign_detached`: a cached signature verifies
//! with `verify_detached`.

use crate::address::{Addr, TYPE_HASHTREE, TYPE_WOTS, TYPE_WOTSPK};
use crate::fors::fors_sign;
use crate::hash::{gen_message_random, hash_message, thash, Ctx, ThashMode};
use crate::merkle::merkle_sign;
use crate::params::Params;
use crate::wots::{chain_lengths, wots_gen_leaf};

/// All nodes of the top-layer tree in heap layout: node 1 is the root,
/// node i has children 2i and 2i + 1, leaves occupy 2^h .. 2^(h+1).
#[derive(Clone)]
pub struct TopTree {
    n: usize,
    height: u32,
    nodes: Vec<u8>,
}

impl TopTree {
    fn node(&self, i: usize) -> &[u8] {
        &self.nodes[i * self.n..(i + 1) * self.n]
    }

    pub fn root(&self) -> &[u8] {
        self.node(1)
    }

    /// Cache size in bytes.
    pub fn bytes(&self) -> usize {
        self.nodes.len()
    }

    /// Authentication path for `leaf_idx`, bottom level first.
    fn auth_path(&self, leaf_idx: u32, out: &mut [u8]) {
        let n = self.n;
        let mut idx = (1usize << self.height) + leaf_idx as usize;
        for lvl in 0..self.height as usize {
            out[lvl * n..(lvl + 1) * n].copy_from_slice(self.node(idx ^ 1));
            idx >>= 1;
        }
    }
}

fn build_top_tree(ctx: &Ctx) -> TopTree {
    let p = ctx.params;
    let n = p.n;
    let height = p.tree_height();
    let leaves = 1usize << height;
    let mut nodes = vec![0u8; 2 * leaves * n];

    let mut wots_addr = Addr::new();
    wots_addr.set_layer(p.d - 1);
    wots_addr.set_type(TYPE_WOTS);
    let mut leaf_addr = Addr::new();
    let mut pk_addr = Addr::new();
    leaf_addr.copy_subtree_from(&wots_addr);
    pk_addr.copy_subtree_from(&wots_addr);
    pk_addr.set_type(TYPE_WOTSPK);

    // Leaves: full WOTS public keys, no signature extraction.
    let steps = vec![0u32; p.wots_len()];
    let mut unused_sig = vec![0u8; p.wots_bytes()];
    for idx in 0..leaves {
        let dest = &mut nodes[(leaves + idx) * n..(leaves + idx + 1) * n];
        wots_gen_leaf(dest, ctx, idx as u32, u32::MAX, &steps, &mut unused_sig, &mut leaf_addr, &mut pk_addr);
    }

    // Internal nodes, bottom up, addressed exactly as treehash does.
    let mut tree_addr = Addr::new();
    tree_addr.set_layer(p.d - 1);
    tree_addr.set_type(TYPE_HASHTREE);
    let mut parent = vec![0u8; n];
    for lvl in 1..=height {
        let count = 1usize << (height - lvl);
        for i in 0..count {
            let node = count + i;
            tree_addr.set_tree_height(lvl);
            tree_addr.set_tree_index(i as u32);
            let children = nodes[2 * node * n..(2 * node + 2) * n].to_vec();
            thash(&mut parent, &children, ctx, &tree_addr);
            nodes[node * n..(node + 1) * n].copy_from_slice(&parent);
        }
    }

    TopTree { n, height, nodes }
}

/// `seed_keypair` that also returns the top tree it had to build anyway.
pub fn seed_keypair_cached(params: &Params, mode: ThashMode, seed: &[u8]) -> (Vec<u8>, Vec<u8>, TopTree) {
    params.validate();
    let n = params.n;
    assert_eq!(seed.len(), params.seed_bytes());
    let ctx = Ctx { params, mode, pub_seed: seed[2 * n..3 * n].to_vec(), sk_seed: seed[..n].to_vec() };

    let top = build_top_tree(&ctx);

    let mut sk = Vec::with_capacity(params.sk_bytes());
    sk.extend_from_slice(seed);
    sk.extend_from_slice(top.root());
    let mut pk = Vec::with_capacity(params.pk_bytes());
    pk.extend_from_slice(&seed[2 * n..3 * n]);
    pk.extend_from_slice(top.root());
    (pk, sk, top)
}

/// `sign_detached` with the top layer served from `top`: FORS and the lower
/// hypertree layers are computed as usual; the top layer costs one WOTS leaf.
pub fn sign_detached_cached(
    params: &Params,
    mode: ThashMode,
    sk: &[u8],
    m: &[u8],
    optrand: &[u8],
    top: &TopTree,
) -> Vec<u8> {
    params.validate();
    let n = params.n;
    assert_eq!(sk.len(), params.sk_bytes());
    assert_eq!(optrand.len(), n);
    assert_eq!(top.height, params.tree_height());
    assert_eq!(top.root(), &sk[3 * n..4 * n], "cache does not belong to this key");

    let sk_prf = &sk[n..2 * n];
    let pk = &sk[2 * n..4 * n];
    let ctx = Ctx { params, mode, pub_seed: sk[2 * n..3 * n].to_vec(), sk_seed: sk[..n].to_vec() };

    let mut sig = vec![0u8; params.sig_bytes()];
    gen_message_random(&ctx, &mut sig[..n], sk_prf, optrand, m);
    let (mhash, mut tree, mut idx_leaf) = hash_message(&ctx, &sig[..n], pk, m);

    let mut wots_addr = Addr::new();
    let mut tree_addr = Addr::new();
    wots_addr.set_type(TYPE_WOTS);
    tree_addr.set_type(TYPE_HASHTREE);
    wots_addr.set_tree(tree);
    wots_addr.set_keypair(idx_leaf);

    let mut root = vec![0u8; n];
    let fors_end = n + params.fors_bytes();
    fors_sign(&mut sig[n..fors_end], &mut root, &mhash, &ctx, &wots_addr);

    let mut offset = fors_end;
    let layer_bytes = params.wots_bytes() + params.tree_height() as usize * n;
    for i in 0..params.d {
        tree_addr.set_layer(i);
        tree_addr.set_tree(tree);
        wots_addr.copy_subtree_from(&tree_addr);
        wots_addr.set_keypair(idx_leaf);

        if i == params.d - 1 {
            // Top layer: sign `root` with the selected leaf's WOTS key and
            // read the auth path from the cache.
            let steps = chain_lengths(params, &root);
            let (wots_sig, auth_path) = sig[offset..offset + layer_bytes].split_at_mut(params.wots_bytes());
            let mut leaf_addr = Addr::new();
            let mut pk_addr = Addr::new();
            leaf_addr.copy_subtree_from(&wots_addr);
            pk_addr.copy_subtree_from(&wots_addr);
            pk_addr.set_type(TYPE_WOTSPK);
            let mut leaf = vec![0u8; n];
            wots_gen_leaf(&mut leaf, &ctx, idx_leaf, idx_leaf, &steps, wots_sig, &mut leaf_addr, &mut pk_addr);
            top.auth_path(idx_leaf, auth_path);
            root.copy_from_slice(top.root());
        } else {
            merkle_sign(&mut sig[offset..offset + layer_bytes], &mut root, &ctx, &wots_addr, &mut tree_addr, idx_leaf);
        }
        offset += layer_bytes;

        idx_leaf = (tree & ((1 << params.tree_height()) - 1)) as u32;
        tree >>= params.tree_height();
    }

    sig
}
