//! Hypertree subtree signing (merkle.c in the reference).

use crate::address::{Addr, TYPE_HASHTREE, TYPE_WOTSPK};
use crate::hash::Ctx;
use crate::utils::treehash;
use crate::wots::{chain_lengths, wots_gen_leaf};

/// Generates a Merkle signature: WOTS signature on `root` (in), followed by
/// the authentication path; overwrites `root` with this subtree's root.
/// Pass `idx_leaf == u32::MAX` to skip signature generation (key generation).
pub fn merkle_sign(
    sig: &mut [u8],
    root: &mut [u8],
    ctx: &Ctx,
    wots_addr: &Addr,
    tree_addr: &mut Addr,
    idx_leaf: u32,
) {
    let p = ctx.params;
    let steps = chain_lengths(p, root);
    let (wots_sig, auth_path) = sig.split_at_mut(p.wots_bytes());

    tree_addr.set_type(TYPE_HASHTREE);
    let mut leaf_addr = Addr::new();
    let mut pk_addr = Addr::new();
    leaf_addr.copy_subtree_from(wots_addr);
    pk_addr.copy_subtree_from(wots_addr);
    pk_addr.set_type(TYPE_WOTSPK);

    treehash(
        root,
        auth_path,
        idx_leaf,
        0,
        p.tree_height(),
        |dest, idx| {
            wots_gen_leaf(dest, ctx, idx, idx_leaf, &steps, wots_sig, &mut leaf_addr, &mut pk_addr)
        },
        ctx,
        tree_addr,
    );
}

/// Root node of the top-most subtree (key generation).
pub fn merkle_gen_root(root: &mut [u8], ctx: &Ctx) {
    let p = ctx.params;
    let mut sig = vec![0u8; p.wots_bytes() + p.tree_height() as usize * p.n];
    let mut top_tree_addr = Addr::new();
    let mut wots_addr = Addr::new();

    top_tree_addr.set_layer(p.d - 1);
    wots_addr.set_layer(p.d - 1);

    merkle_sign(&mut sig, root, ctx, &wots_addr, &mut top_tree_addr, u32::MAX);
}
