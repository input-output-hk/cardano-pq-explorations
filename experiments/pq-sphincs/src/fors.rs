//! FORS (fors.c in the reference).

use crate::address::{Addr, TYPE_FORSPK, TYPE_FORSPRF, TYPE_FORSTREE};
use crate::hash::{prf_addr, thash, Ctx};
use crate::params::Params;
use crate::utils::{compute_root, treehash};

/// Interprets `m` as fors_trees unsigned fors_height-bit integers,
/// bit-order exactly as message_to_indices in the reference.
pub fn message_to_indices(p: &Params, m: &[u8]) -> Vec<u32> {
    let mut indices = vec![0u32; p.fors_trees as usize];
    let mut offset = 0usize;
    for idx in indices.iter_mut() {
        for j in 0..p.fors_height {
            *idx ^= (((m[offset >> 3] >> (offset & 0x7)) & 1) as u32) << j;
            offset += 1;
        }
    }
    indices
}

fn fors_gen_leaf(leaf: &mut [u8], ctx: &Ctx, addr_idx: u32, leaf_addr: &mut Addr) {
    leaf_addr.set_tree_index(addr_idx);
    leaf_addr.set_type(TYPE_FORSPRF);
    prf_addr(leaf, ctx, leaf_addr);

    leaf_addr.set_type(TYPE_FORSTREE);
    let sk = leaf.to_vec();
    thash(leaf, &sk, ctx, leaf_addr);
}

/// Signs an n-byte-aligned message digest; writes the FORS signature into
/// `sig` and the FORS public key into `pk`.
pub fn fors_sign(sig: &mut [u8], pk: &mut [u8], m: &[u8], ctx: &Ctx, fors_addr: &Addr) {
    let p = ctx.params;
    let n = p.n;
    let indices = message_to_indices(p, m);
    let mut roots = vec![0u8; p.fors_trees as usize * n];

    let mut fors_tree_addr = Addr::new();
    let mut fors_leaf_addr = Addr::new();
    let mut fors_pk_addr = Addr::new();
    fors_tree_addr.copy_keypair_from(fors_addr);
    fors_leaf_addr.copy_keypair_from(fors_addr);
    fors_pk_addr.copy_keypair_from(fors_addr);
    fors_pk_addr.set_type(TYPE_FORSPK);

    let entry = (p.fors_height as usize + 1) * n;
    for i in 0..p.fors_trees as usize {
        let idx_offset = (i as u32) << p.fors_height;
        let sig_i = &mut sig[i * entry..(i + 1) * entry];

        fors_tree_addr.set_tree_height(0);
        fors_tree_addr.set_tree_index(indices[i] + idx_offset);
        fors_tree_addr.set_type(TYPE_FORSPRF);

        // Include the secret key part that produces the selected leaf node.
        prf_addr(&mut sig_i[..n], ctx, &fors_tree_addr);
        fors_tree_addr.set_type(TYPE_FORSTREE);

        let (root_i, auth_path) = {
            let (_, rest) = sig_i.split_at_mut(n);
            (&mut roots[i * n..(i + 1) * n], rest)
        };
        treehash(
            root_i,
            auth_path,
            indices[i],
            idx_offset,
            p.fors_height,
            |dest, idx| fors_gen_leaf(dest, ctx, idx, &mut fors_leaf_addr),
            ctx,
            &mut fors_tree_addr,
        );
    }

    // Hash horizontally across all tree roots to derive the public key.
    thash(pk, &roots, ctx, &fors_pk_addr);
}

/// Derives the FORS public key from a signature (verification path).
pub fn fors_pk_from_sig(pk: &mut [u8], sig: &[u8], m: &[u8], ctx: &Ctx, fors_addr: &Addr) {
    let p = ctx.params;
    let n = p.n;
    let indices = message_to_indices(p, m);
    let mut roots = vec![0u8; p.fors_trees as usize * n];
    let mut leaf = vec![0u8; n];

    let mut fors_tree_addr = Addr::new();
    let mut fors_pk_addr = Addr::new();
    fors_tree_addr.copy_keypair_from(fors_addr);
    fors_pk_addr.copy_keypair_from(fors_addr);
    fors_tree_addr.set_type(TYPE_FORSTREE);
    fors_pk_addr.set_type(TYPE_FORSPK);

    let entry = (p.fors_height as usize + 1) * n;
    for i in 0..p.fors_trees as usize {
        let idx_offset = (i as u32) << p.fors_height;
        let sig_i = &sig[i * entry..(i + 1) * entry];

        fors_tree_addr.set_tree_height(0);
        fors_tree_addr.set_tree_index(indices[i] + idx_offset);

        // Derive the leaf from the included secret key part.
        thash(&mut leaf, &sig_i[..n], ctx, &fors_tree_addr);

        compute_root(
            &mut roots[i * n..(i + 1) * n],
            &leaf,
            indices[i],
            idx_offset,
            &sig_i[n..],
            p.fors_height,
            ctx,
            &mut fors_tree_addr,
        );
    }

    thash(pk, &roots, ctx, &fors_pk_addr);
}
