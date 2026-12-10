//! PORS with forced pruning (Abri-Katz, eprint 2025/2069): one left-filled
//! Merkle tree of t leaves (t need not be a power of two), a hash-derived
//! k-subset of leaves per signature, Octopus-merged authentication, and a
//! counter ground until the merged auth set fits in m_max nodes.
//!
//! No reference implementation exists; the byte-level choices here define
//! the wire format and are documented in PORS-FP-FORMAT.md.
//!
//! Tree shape: h = ceil(log2 t), s = t - 2^(h-1). Leaves 0..2s sit at the
//! deepest level ("deep", children of level-(h-1) positions 0..s); leaves
//! 2s..t sit directly at level h-1, position i - s ("shallow"). Node
//! hashing binds the position via the address (height, index); leaves use
//! (0, global leaf index) at whichever depth they live.

use sha3::digest::XofReader;

use crate::address::{Addr, TYPE_FORSPRF, TYPE_FORSTREE};
use crate::hash::{prf_addr, shake256_xof, thash, Ctx, ThashMode};
use crate::params_fp::ParamsFp;

/// Per-trial output of the H2 hash-to-subset: hypertree position plus the
/// sorted k-subset of leaf indices.
pub struct FpIndices {
    pub tree: u64,
    pub leaf_idx: u32,
    pub subset: Vec<u32>,
}

/// Byte stream backing H2: SHAKE256(R || pk || m || counter_be4) for the
/// SHAKE modes, MGF1-SHA-256(R || PK.seed || SHA-256(R || pk || m ||
/// counter_be4)) for Sha2Simple (mirroring the H_msg constructions).
enum XStream {
    Shake(Box<dyn XofReader>),
    Mgf1 { seed: Vec<u8>, block: [u8; 32], counter: u32, pos: usize },
}

impl XStream {
    fn new(ctx: &Ctx, r: &[u8], pk: &[u8], m: &[u8], counter: u32) -> Self {
        match ctx.mode {
            ThashMode::ShakeRobust | ThashMode::ShakeSimple => {
                XStream::Shake(Box::new(shake256_xof(&[r, pk, m, &counter.to_be_bytes()])))
            }
            ThashMode::Sha2Simple => {
                let inner = crate::hash::sha256_parts(&[r, pk, m, &counter.to_be_bytes()]);
                let n = ctx.params.n;
                let mut seed = Vec::with_capacity(2 * n + 32);
                seed.extend_from_slice(r);
                seed.extend_from_slice(&pk[..n]);
                seed.extend_from_slice(&inner);
                XStream::Mgf1 { seed, block: [0u8; 32], counter: 0, pos: 32 }
            }
        }
    }

    fn read(&mut self, out: &mut [u8]) {
        match self {
            XStream::Shake(reader) => reader.read(out),
            XStream::Mgf1 { seed, block, counter, pos } => {
                for byte in out.iter_mut() {
                    if *pos == 32 {
                        *block = crate::hash::sha256_parts(&[seed, &counter.to_be_bytes()]);
                        *counter += 1;
                        *pos = 0;
                    }
                    *byte = block[*pos];
                    *pos += 1;
                }
            }
        }
    }
}

/// Derives (tree, leaf_idx, subset) for one counter trial. The hypertree
/// position is read first with the same masking as H_msg; then leaf
/// indices are rejection-sampled as ceil(log2 t)-bit big-endian chunks
/// (values >= t and duplicates are skipped) until k distinct indices are
/// collected. Returned subset is sorted ascending.
pub fn fp_sample(ctx: &Ctx, fp: &ParamsFp, r: &[u8], pk: &[u8], m: &[u8], counter: u32) -> FpIndices {
    let p = ctx.params;
    let mut stream = XStream::new(ctx, r, pk, m, counter);

    let tree_bits = p.tree_height() * (p.d - 1);
    let tree_bytes = (tree_bits as usize).div_ceil(8);
    let leaf_bits = p.tree_height();
    let leaf_bytes = (leaf_bits as usize).div_ceil(8);

    let mut buf = vec![0u8; tree_bytes.max(leaf_bytes).max(8)];

    let tree = if tree_bits == 0 {
        0
    } else {
        stream.read(&mut buf[..tree_bytes]);
        crate::hash::bytes_to_u64(&buf[..tree_bytes]) & (u64::MAX >> (64 - tree_bits))
    };

    stream.read(&mut buf[..leaf_bytes]);
    let leaf_idx =
        (crate::hash::bytes_to_u64(&buf[..leaf_bytes]) as u32) & (u32::MAX >> (32 - leaf_bits));

    // Rejection-sample the k-subset.
    let b = 32 - (fp.t - 1).leading_zeros(); // ceil(log2 t)
    let chunk = (b as usize).div_ceil(8);
    let mask = (1u64 << b) - 1;
    let mut subset = std::collections::BTreeSet::new();
    while subset.len() < fp.k as usize {
        stream.read(&mut buf[..chunk]);
        let v = (crate::hash::bytes_to_u64(&buf[..chunk]) & mask) as u32;
        if v < fp.t {
            subset.insert(v);
        }
    }

    FpIndices { tree, leaf_idx, subset: subset.into_iter().collect() }
}

/// Octopus traversal on the left-filled tree: the ordered list of sibling
/// nodes needed to authenticate `subset` (sorted leaf indices). Labels are
/// (level, position) with level 0 = the deep-leaf level and level v >= 1
/// the internal level whose nodes are 2^v-leaf subtree roots. Emission
/// order — bottom-up, ascending position within a level — is the wire
/// order of the signature's auth values.
pub fn octopus_auth_labels(fp: &ParamsFp, subset: &[u32]) -> Vec<(u32, u32)> {
    let h = fp.tree_h();
    let s = fp.s();
    let two_s = 2 * s;

    let mut auth = Vec::new();

    // Deep leaves: pair or emit the missing sibling; parents at level 1.
    let mut cur: Vec<u32> = Vec::new();
    let deep: Vec<u32> = subset.iter().copied().filter(|&i| i < two_s).collect();
    let mut i = 0;
    while i < deep.len() {
        let pos = deep[i];
        if i + 1 < deep.len() && deep[i + 1] == pos ^ 1 {
            i += 2;
        } else {
            auth.push((0, pos ^ 1));
            i += 1;
        }
        cur.push(pos >> 1);
    }
    // Shallow leaves live at level-1 positions i - s (all >= s, beyond any
    // deep parent, so the concatenation stays sorted).
    cur.extend(subset.iter().copied().filter(|&i| i >= two_s).map(|i| i - s));

    for v in 1..h {
        let mut next = Vec::new();
        let mut i = 0;
        while i < cur.len() {
            let pos = cur[i];
            if i + 1 < cur.len() && cur[i + 1] == pos ^ 1 {
                i += 2;
            } else {
                auth.push((v, pos ^ 1));
                i += 1;
            }
            next.push(pos >> 1);
        }
        cur = next;
    }
    assert!(cur.len() == 1 && cur[0] == 0, "octopus traversal did not collapse to the root");
    auth
}

fn leaf_addr(fts_addr: &Addr, i: u32, addr_type: u8) -> Addr {
    let mut a = *fts_addr;
    a.set_type(addr_type);
    a.set_tree_height(0);
    a.set_tree_index(i);
    a
}

fn node_addr(fts_addr: &Addr, level: u32, pos: u32) -> Addr {
    let mut a = *fts_addr;
    a.set_type(TYPE_FORSTREE);
    a.set_tree_height(level);
    a.set_tree_index(pos);
    a
}

fn leaf_value(out: &mut [u8], ctx: &Ctx, fts_addr: &Addr, i: u32) {
    prf_addr(out, ctx, &leaf_addr(fts_addr, i, TYPE_FORSPRF));
    let sk = out.to_vec();
    thash(out, &sk, ctx, &leaf_addr(fts_addr, i, TYPE_FORSTREE));
}

/// The full tree, level by level: `deep` holds the 2s deepest leaves,
/// `levels[v-1]` the level-v nodes (v = 1..=h), so `levels[h-1]` is the root.
pub struct PorsTree {
    pub deep: Vec<u8>,
    pub levels: Vec<Vec<u8>>,
}

impl PorsTree {
    pub fn root(&self) -> &[u8] {
        self.levels.last().unwrap()
    }

    fn value(&self, n: usize, level: u32, pos: u32) -> &[u8] {
        let (arr, p) = if level == 0 {
            (&self.deep, pos as usize)
        } else {
            (&self.levels[level as usize - 1], pos as usize)
        };
        &arr[p * n..(p + 1) * n]
    }
}

/// Builds the whole tree from the seed (the signer's 3t-hash cost).
pub fn build_tree(ctx: &Ctx, fp: &ParamsFp, fts_addr: &Addr) -> PorsTree {
    let n = ctx.params.n;
    let h = fp.tree_h();
    let s = fp.s();
    let two_s = 2 * s;
    let level1_len = 1usize << (h - 1);

    let mut deep = vec![0u8; two_s as usize * n];
    for i in 0..two_s {
        leaf_value(&mut deep[i as usize * n..(i as usize + 1) * n], ctx, fts_addr, i);
    }

    let mut level1 = vec![0u8; level1_len * n];
    for p in 0..level1_len as u32 {
        let out = &mut level1[p as usize * n..(p as usize + 1) * n];
        if p < s {
            let children = &deep[2 * p as usize * n..(2 * p as usize + 2) * n];
            thash(out, children, ctx, &node_addr(fts_addr, 1, p));
        } else {
            // Shallow leaf: global index p + s.
            leaf_value(out, ctx, fts_addr, p + s);
        }
    }

    let mut levels = vec![level1];
    for v in 2..=h {
        let prev = levels.last().unwrap();
        let len = prev.len() / (2 * n);
        let mut level = vec![0u8; len * n];
        for p in 0..len {
            let children = &prev[2 * p * n..(2 * p + 2) * n];
            thash(&mut level[p * n..(p + 1) * n], children, ctx, &node_addr(fts_addr, v, p as u32));
        }
        levels.push(level);
    }

    PorsTree { deep, levels }
}

/// Writes the FTS body — k secrets (ascending leaf index) followed by the
/// Octopus auth values (traversal order) zero-padded to m_max entries —
/// and returns the tree root.
pub fn fts_sign(
    sig_fts: &mut [u8],
    root: &mut [u8],
    subset: &[u32],
    ctx: &Ctx,
    fp: &ParamsFp,
    fts_addr: &Addr,
) {
    let n = ctx.params.n;
    assert_eq!(sig_fts.len(), (fp.k as usize + fp.m_max as usize) * n);

    for (j, &i) in subset.iter().enumerate() {
        prf_addr(
            &mut sig_fts[j * n..(j + 1) * n],
            ctx,
            &leaf_addr(fts_addr, i, TYPE_FORSPRF),
        );
    }

    let tree = build_tree(ctx, fp, fts_addr);
    let labels = octopus_auth_labels(fp, subset);
    assert!(labels.len() <= fp.m_max as usize, "grind must guarantee m_max");

    let auth_out = &mut sig_fts[fp.k as usize * n..];
    auth_out.fill(0);
    for (j, &(level, pos)) in labels.iter().enumerate() {
        auth_out[j * n..(j + 1) * n].copy_from_slice(tree.value(n, level, pos));
    }

    root.copy_from_slice(tree.root());
}

/// Recomputes the tree root from an FTS body. Returns None when the
/// Octopus set exceeds m_max or the padding is not all zero (both grind /
/// well-formedness conditions the verifier must enforce).
pub fn fts_root_from_sig(
    root: &mut [u8],
    sig_fts: &[u8],
    subset: &[u32],
    ctx: &Ctx,
    fp: &ParamsFp,
    fts_addr: &Addr,
) -> Option<()> {
    let n = ctx.params.n;
    let h = fp.tree_h();
    let s = fp.s();
    let two_s = 2 * s;

    let labels = octopus_auth_labels(fp, subset);
    if labels.len() > fp.m_max as usize {
        return None;
    }
    let auth = &sig_fts[fp.k as usize * n..];
    // Zero padding is part of the format: unauthenticated bytes must not
    // be malleable.
    if auth[labels.len() * n..].iter().any(|&b| b != 0) {
        return None;
    }
    let mut auth_next = 0usize;
    let mut take_auth = || {
        let v = auth[auth_next * n..(auth_next + 1) * n].to_vec();
        auth_next += 1;
        v
    };

    // Chosen leaf values from the revealed secrets.
    let mut leaf = vec![0u8; n];
    let mut deep: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut shallow: Vec<(u32, Vec<u8>)> = Vec::new();
    for (j, &i) in subset.iter().enumerate() {
        let sk = &sig_fts[j * n..(j + 1) * n];
        thash(&mut leaf, sk, ctx, &leaf_addr(fts_addr, i, TYPE_FORSTREE));
        if i < two_s {
            deep.push((i, leaf.clone()));
        } else {
            shallow.push((i - s, leaf.clone()));
        }
    }

    // Bottom level: combine deep leaves into level-1 nodes.
    let mut cur: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut i = 0;
    while i < deep.len() {
        let (pos, ref val) = deep[i];
        let (left, right) = if i + 1 < deep.len() && deep[i + 1].0 == pos ^ 1 {
            let pair = (val.clone(), deep[i + 1].1.clone());
            i += 2;
            pair
        } else {
            let sib = take_auth();
            i += 1;
            if pos & 1 == 0 { (val.clone(), sib) } else { (sib, val.clone()) }
        };
        let mut parent = vec![0u8; n];
        let mut children = left;
        children.extend_from_slice(&right);
        thash(&mut parent, &children, ctx, &node_addr(fts_addr, 1, pos >> 1));
        cur.push((pos >> 1, parent));
    }
    cur.extend(shallow);

    for v in 1..h {
        let mut next = Vec::new();
        let mut i = 0;
        while i < cur.len() {
            let (pos, ref val) = cur[i];
            let (left, right) = if i + 1 < cur.len() && cur[i + 1].0 == pos ^ 1 {
                let pair = (val.clone(), cur[i + 1].1.clone());
                i += 2;
                pair
            } else {
                let sib = take_auth();
                i += 1;
                if pos & 1 == 0 { (val.clone(), sib) } else { (sib, val.clone()) }
            };
            let mut parent = vec![0u8; n];
            let mut children = left;
            children.extend_from_slice(&right);
            thash(&mut parent, &children, ctx, &node_addr(fts_addr, v + 1, pos >> 1));
            next.push((pos >> 1, parent));
        }
        cur = next;
    }

    // Unreachable from malicious input (the traversal bounds consumption);
    // firing means the signer and verifier traversals diverged.
    assert_eq!(auth_next, labels.len());
    if cur.len() != 1 || cur[0].0 != 0 {
        return None;
    }
    root.copy_from_slice(&cur[0].1);
    Some(())
}
