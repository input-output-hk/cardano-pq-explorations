//! Merkle tree operations over RFC 8391's `RAND_HASH`.
//!
//! Used by `xmss`, one tree per period. The address passed in is what
//! separates one use from another, so these functions carry no policy of their
//! own; `xmss_single` predates this module and still builds its tree inline.

use crate::adrs::Adrs;
use crate::wots::{self, Tweaks};

/// Build a tree from its leaves, returning every level, `levels[0]` being the
/// leaves and the last holding the single root.
pub fn build(leaves: Vec<[u8; 32]>, tw: &Tweaks, mut adrs: Adrs) -> Vec<Vec<[u8; 32]>> {
    let mut levels = vec![leaves];
    let mut height = 0u32;
    while levels.last().unwrap().len() > 1 {
        let below = levels.last().unwrap();
        let mut up = Vec::with_capacity(below.len() / 2);
        adrs.set_tree_height(height);
        for (i, pair) in below.chunks(2).enumerate() {
            adrs.set_tree_index(i as u32);
            up.push(wots::rand_hash(&pair[0], &pair[1], tw, &mut adrs));
        }
        levels.push(up);
        height += 1;
    }
    levels
}

/// Walk an authentication path from a leaf up to a root.
pub fn climb(
    mut node: [u8; 32],
    mut index: u32,
    path: &[[u8; 32]],
    tw: &Tweaks,
    mut adrs: Adrs,
) -> [u8; 32] {
    for (level, sibling) in path.iter().enumerate() {
        adrs.set_tree_height(level as u32);
        adrs.set_tree_index(index >> 1);
        node = if index & 1 == 0 {
            wots::rand_hash(&node, sibling, tw, &mut adrs)
        } else {
            wots::rand_hash(sibling, &node, tw, &mut adrs)
        };
        index >>= 1;
    }
    node
}

/// Sibling hashes from a leaf up to the root.
pub fn auth_path(levels: &[Vec<[u8; 32]>], mut index: u32, height: u32) -> Vec<[u8; 32]> {
    let mut path = Vec::with_capacity(height as usize);
    for level in levels.iter().take(height as usize) {
        path.push(level[(index ^ 1) as usize]);
        index >>= 1;
    }
    path
}

/// The root of a built tree.
pub fn root(levels: &[Vec<[u8; 32]>]) -> [u8; 32] {
    levels.last().unwrap()[0]
}
