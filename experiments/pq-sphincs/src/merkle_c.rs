//! Hypertree subtree signing for SPHINCS+C (merkle.c in the fork): grind
//! the WOTS+C counter for the root being signed, then run the ordinary
//! treehash with the resulting chain lengths.

use crate::address::{Addr, TYPE_HASHTREE, TYPE_WOTSPK};
use crate::hash::Ctx;
use crate::params_c::ParamsC;
use crate::utils::treehash;
use crate::wots::wots_gen_leaf;
use crate::wots_c::{chain_lengths_c, find_counter};

/// WOTS+C signature on `root` (in) plus authentication path; `root` is
/// overwritten with the subtree root. Returns the ground counter, 0 on
/// search failure, matching the fork's counter_out convention. Pass
/// `idx_leaf == u32::MAX` for key generation (no signature, counter 0).
pub fn merkle_sign_c(
    sig: &mut [u8],
    root: &mut [u8],
    ctx: &Ctx,
    pc: &ParamsC,
    wots_addr: &Addr,
    tree_addr: &mut Addr,
    idx_leaf: u32,
) -> u32 {
    let p = &pc.base;
    let (counter, steps) = if idx_leaf != u32::MAX {
        let mut search_addr = Addr::new();
        search_addr.copy_subtree_from(wots_addr);
        search_addr.set_keypair(idx_leaf);
        match find_counter(pc, ctx, root, &search_addr) {
            Some((counter, steps)) => (counter, steps),
            None => return 0,
        }
    } else {
        (0, chain_lengths_c(pc, root).0)
    };

    let (wots_sig, auth_path) = sig.split_at_mut(pc.wots_bytes());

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

    counter
}

/// Root node of the top-most subtree (key generation).
pub fn merkle_gen_root_c(root: &mut [u8], ctx: &Ctx, pc: &ParamsC) {
    let p = &pc.base;
    let mut sig = vec![0u8; pc.wots_bytes() + p.tree_height() as usize * p.n];
    let mut top_tree_addr = Addr::new();
    let mut wots_addr = Addr::new();

    top_tree_addr.set_layer(p.d - 1);
    wots_addr.set_layer(p.d - 1);

    merkle_sign_c(&mut sig, root, ctx, pc, &wots_addr, &mut top_tree_addr, u32::MAX);
}
