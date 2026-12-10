//! Merkle-tree helpers (utils.c in the reference): compute_root and the
//! stack-based treehash, generic over the leaf generator.

use crate::address::Addr;
use crate::hash::{thash, Ctx};

/// Computes a root node given a leaf and an auth path. The address must be
/// complete other than tree_height and tree_index.
#[allow(clippy::too_many_arguments)]
pub fn compute_root(
    root: &mut [u8],
    leaf: &[u8],
    mut leaf_idx: u32,
    mut idx_offset: u32,
    auth_path: &[u8],
    tree_height: u32,
    ctx: &Ctx,
    addr: &mut Addr,
) {
    let n = ctx.params.n;
    let mut buffer = vec![0u8; 2 * n];
    let mut auth = auth_path;

    // If leaf_idx is odd, the current node is a right child and the auth
    // node goes on the left; otherwise the other way around.
    if leaf_idx & 1 == 1 {
        buffer[n..].copy_from_slice(leaf);
        buffer[..n].copy_from_slice(&auth[..n]);
    } else {
        buffer[..n].copy_from_slice(leaf);
        buffer[n..].copy_from_slice(&auth[..n]);
    }
    auth = &auth[n..];

    for i in 0..tree_height - 1 {
        leaf_idx >>= 1;
        idx_offset >>= 1;
        addr.set_tree_height(i + 1);
        addr.set_tree_index(leaf_idx + idx_offset);

        let mut parent = vec![0u8; n];
        thash(&mut parent, &buffer, ctx, addr);
        if leaf_idx & 1 == 1 {
            buffer[n..].copy_from_slice(&parent);
            buffer[..n].copy_from_slice(&auth[..n]);
        } else {
            buffer[..n].copy_from_slice(&parent);
            buffer[n..].copy_from_slice(&auth[..n]);
        }
        auth = &auth[n..];
    }

    leaf_idx >>= 1;
    idx_offset >>= 1;
    addr.set_tree_height(tree_height);
    addr.set_tree_index(leaf_idx + idx_offset);
    thash(root, &buffer, ctx, addr);
}

/// TreeHash: computes the root and the authentication path for `leaf_idx`.
/// `gen_leaf(dest, idx)` writes the leaf with global index `idx` (offset
/// already applied) into `dest`. Pass `leaf_idx = u32::MAX` to skip the auth
/// path (key generation).
#[allow(clippy::too_many_arguments)]
pub fn treehash<F: FnMut(&mut [u8], u32)>(
    root: &mut [u8],
    auth_path: &mut [u8],
    leaf_idx: u32,
    idx_offset: u32,
    tree_height: u32,
    mut gen_leaf: F,
    ctx: &Ctx,
    tree_addr: &mut Addr,
) {
    let n = ctx.params.n;
    let mut stack = vec![0u8; (tree_height as usize + 1) * n];
    let mut heights = vec![0u32; tree_height as usize + 1];
    let mut offset: usize = 0;

    for idx in 0..(1u32 << tree_height) {
        gen_leaf(&mut stack[offset * n..(offset + 1) * n], idx + idx_offset);
        offset += 1;
        heights[offset - 1] = 0;

        if leaf_idx ^ 0x1 == idx {
            auth_path[..n].copy_from_slice(&stack[(offset - 1) * n..offset * n]);
        }

        while offset >= 2 && heights[offset - 1] == heights[offset - 2] {
            let tree_idx = idx >> (heights[offset - 1] + 1);

            tree_addr.set_tree_height(heights[offset - 1] + 1);
            tree_addr.set_tree_index(tree_idx + (idx_offset >> (heights[offset - 1] + 1)));

            let mut parent = vec![0u8; n];
            thash(&mut parent, &stack[(offset - 2) * n..offset * n], ctx, tree_addr);
            stack[(offset - 2) * n..(offset - 1) * n].copy_from_slice(&parent);
            offset -= 1;
            heights[offset - 1] += 1;

            let h = heights[offset - 1];
            if leaf_idx != u32::MAX && (leaf_idx >> h) ^ 0x1 == tree_idx {
                auth_path[h as usize * n..(h as usize + 1) * n]
                    .copy_from_slice(&stack[(offset - 1) * n..offset * n]);
            }
        }
    }
    root.copy_from_slice(&stack[..n]);
}
