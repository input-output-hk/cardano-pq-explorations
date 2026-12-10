//// SLH-DSA-128s-shaped signature verification over truncated blake2b
//// (n = 16 B), using only Plutus builtins. Faithful to FIPS 205 in
//// *structure and sizes*, simplified in hashing (byte-prefix domain
//// separation instead of ADRS; blake2b-256 truncated to 16 B; simplified
//// message digest) — PoC only, for cost measurement.
////
//// WARNING: this is NOT FIPS 205 — do not deploy it. The hashing is not
//// the standard's (no PK.seed keying, no ADRS tweaks, non-standard
//// H_msg), so its keys and signatures are incompatible with every
//// standard SLH-DSA implementation, it has no conformance vectors, and
//// its security has none of FIPS 205's analysis behind it. It exists
//// only as the measurement baseline that prices the simplifications
//// (README finding 8). For anything real, use slhdsa/fips.ak — the
//// byte-conformant FIPS 205 verifier — at +5% mem / +47% cpu.
////
//// Parameters (the 128s set): n = 16, h = 63, d = 7 layers, h' = 9,
//// FORS: k = 14 trees of height a = 12, WOTS+: w = 16, len = 35.
////
//// Signature layout (7,856 B — identical to FIPS 205 slh-dsa-128s):
////   [0,16)        R           (randomizer)
////   [16,2928)     FORS        14 x (sk_reveal 16 B + auth 12x16 B)
////   [2928,7856)   hypertree   7 x (WOTS sig 35x16 B + auth 9x16 B)
////
//// Verify: digest(R, pk_root, msg) -> (md, idx_tree, idx_leaf);
//// FORS roots from md -> fors_pk; then 7 XMSS layers: WOTS chains from
//// digits of the running message, leaf, 9-level auth walk; final root
//// must equal pk_root (16 B).
////
//// Implementation notes (all byte-identical to the naive version; the
//// CEK machine charges ~100 mem / 16k cpu per step, so on-chain cost is
//// dominated by interpreter step count, not data size):
////   - WOTS chains are unrolled into 15 shared-tail step functions
////     (c0..c14) behind a 4-deep dispatch — no counter arithmetic or
////     loop test in the ~1,900 executed steps;
////   - WOTS digits are read a byte at a time (two chains per byte) and
////     the checksum nibble-sum accumulates in the same pass;
////   - FORS trees are processed in pairs (3 md bytes -> two indices);
////   - auth walks carry the absolute sibling offset;
////   - index extraction uses the bytearray_to_integer builtin (CIP-121).

use aiken/builtin.{
  append_bytearray, blake2b_256, bytearray_to_integer, cons_bytearray,
  index_bytearray, slice_bytearray,
}

const fors_pairs = 7

const fors_height = 12

const layers = 7

const tree_height = 9

/// 2^54 — the tree-index space (h - h' bits... h minus one layer of leaves).
const two_pow_54 = 18014398509481984

fn h16(x: ByteArray) -> ByteArray {
  slice_bytearray(0, 16, blake2b_256(x))
}

/// Verify an SLH-DSA-128s-shaped signature (7,856 B) against a 16-byte
/// public root. `msg` may be any length (it is hashed into the digest).
pub fn verify(msg: ByteArray, sig: ByteArray, pk_root: ByteArray) -> Bool {
  let r = slice_bytearray(0, 16, sig)
  let digest =
    slice_bytearray(
      0,
      30,
      blake2b_256(
        append_bytearray(
          #"06",
          append_bytearray(r, append_bytearray(pk_root, msg)),
        ),
      ),
    )
  let md = slice_bytearray(0, 21, digest)
  let idx_tree =
    bytearray_to_integer(True, slice_bytearray(21, 7, digest)) % two_pow_54
  let idx_leaf =
    bytearray_to_integer(True, slice_bytearray(28, 2, digest)) % 512
  // global leaf index over all h = 63 bits: 6 x 9 tree bits + 9 leaf bits
  let big_idx = idx_tree * 512 + idx_leaf
  let fors_pk = fors(md, sig, 0, #"")
  ht_walk(fors_pk, sig, 0, big_idx) == pk_root
}

// ---- FORS: k = 14 trees of height 12 over the 168 bits of md ----

/// Trees come in pairs: 3 bytes of md hold the two 12-bit leaf indices
/// of trees 2p and 2p+1.
fn fors(md: ByteArray, sig: ByteArray, p: Int, acc: ByteArray) -> ByteArray {
  if p == fors_pairs {
    h16(append_bytearray(#"05", acc))
  } else {
    let b0 = index_bytearray(md, 3 * p)
    let b1 = index_bytearray(md, 3 * p + 1)
    let b2 = index_bytearray(md, 3 * p + 2)
    let t = 2 * p
    let off = 16 + t * 208
    let r0 = fors_root(sig, t, off, b0 * 16 + b1 / 16)
    let r1 = fors_root(sig, t + 1, off + 208, b1 % 16 * 256 + b2)
    fors(md, sig, p + 1, append_bytearray(acc, append_bytearray(r0, r1)))
  }
}

/// Leaf from the revealed sk at `off`, then the 12-level auth walk.
fn fors_root(sig: ByteArray, t: Int, off: Int, idx: Int) -> ByteArray {
  let leaf =
    h16(cons_bytearray(3, cons_bytearray(t, slice_bytearray(off, 16, sig))))
  fors_walk(
    leaf,
    idx,
    off + 16,
    cons_bytearray(4, cons_bytearray(t, #"")),
    0,
    sig,
  )
}

fn fors_walk(
  node: ByteArray,
  idx: Int,
  pos: Int,
  pre2: ByteArray,
  lvl: Int,
  sig: ByteArray,
) -> ByteArray {
  if lvl == fors_height {
    node
  } else {
    let sib = slice_bytearray(pos, 16, sig)
    let children =
      if idx % 2 == 0 {
        append_bytearray(node, sib)
      } else {
        append_bytearray(sib, node)
      }
    let parent =
      slice_bytearray(
        0,
        16,
        blake2b_256(append_bytearray(pre2, cons_bytearray(lvl, children))),
      )
    fors_walk(parent, idx / 2, pos + 16, pre2, lvl + 1, sig)
  }
}

// ---- Hypertree: 7 XMSS layers (WOTS+ w=16 over 16-B messages) ----

fn ht_walk(m: ByteArray, sig: ByteArray, layer: Int, idx: Int) -> ByteArray {
  if layer == layers {
    m
  } else {
    let base = 2928 + layer * 704
    let prew = cons_bytearray(0, cons_bytearray(layer, #""))
    let wpk = wots_pk(m, sig, base, 0, prew, 0, #"")
    let leaf = h16(cons_bytearray(1, cons_bytearray(layer, wpk)))
    let root =
      xmss_walk(
        leaf,
        idx % 512,
        base + 560,
        cons_bytearray(2, cons_bytearray(layer, #"")),
        0,
        sig,
      )
    ht_walk(root, sig, layer + 1, idx / 512)
  }
}

fn xmss_walk(
  node: ByteArray,
  idx: Int,
  pos: Int,
  pre2: ByteArray,
  lvl: Int,
  sig: ByteArray,
) -> ByteArray {
  if lvl == tree_height {
    node
  } else {
    let sib = slice_bytearray(pos, 16, sig)
    let children =
      if idx % 2 == 0 {
        append_bytearray(node, sib)
      } else {
        append_bytearray(sib, node)
      }
    let parent =
      slice_bytearray(
        0,
        16,
        blake2b_256(append_bytearray(pre2, cons_bytearray(lvl, children))),
      )
    xmss_walk(parent, idx / 2, pos + 16, pre2, lvl + 1, sig)
  }
}

/// Recompute the 35 WOTS+ chain ends for 16-byte message `m`: one byte
/// of `m` per iteration (chains 2j and 2j+1), accumulating the nibble
/// sum for the checksum; the 3 checksum chains run once the 16 message
/// bytes are done (csum = 480 - sum, max 480, split into 3 nibbles).
fn wots_pk(
  m: ByteArray,
  sig: ByteArray,
  pos: Int,
  j: Int,
  prew: ByteArray,
  nsum: Int,
  acc: ByteArray,
) -> ByteArray {
  if j == 16 {
    let csum = 480 - nsum
    let e32 = chain(slice_bytearray(pos, 16, sig), pre3(prew, 32), csum / 256)
    let e33 =
      chain(slice_bytearray(pos + 16, 16, sig), pre3(prew, 33), csum / 16 % 16)
    let e34 =
      chain(slice_bytearray(pos + 32, 16, sig), pre3(prew, 34), csum % 16)
    append_bytearray(acc, append_bytearray(e32, append_bytearray(e33, e34)))
  } else {
    let b = index_bytearray(m, j)
    let hi = b / 16
    let lo = b % 16
    let i = 2 * j
    let e0 = chain(slice_bytearray(pos, 16, sig), pre3(prew, i), hi)
    let e1 = chain(slice_bytearray(pos + 16, 16, sig), pre3(prew, i + 1), lo)
    wots_pk(
      m,
      sig,
      pos + 32,
      j + 1,
      prew,
      nsum + hi + lo,
      append_bytearray(acc, append_bytearray(e0, e1)),
    )
  }
}

/// (0, layer, i) — fixed for all steps of chain i; `prew` = (0, layer),
/// built once per hypertree layer.
fn pre3(prew: ByteArray, i: Int) -> ByteArray {
  append_bytearray(prew, cons_bytearray(i, #""))
}

/// WOTS chain from digit `d` to the chain end (step 15), unrolled into
/// shared-tail step functions: chain from d runs steps d, d+1, .., 14.
/// The dispatch is a 4-comparison binary search on d.
fn chain(x: ByteArray, pre: ByteArray, d: Int) -> ByteArray {
  if d < 8 {
    if d < 4 {
      if d < 2 {
        if d == 0 {
          c0(x, pre)
        } else {
          c1(x, pre)
        }
      } else if d == 2 {
        c2(x, pre)
      } else {
        c3(x, pre)
      }
    } else if d < 6 {
      if d == 4 {
        c4(x, pre)
      } else {
        c5(x, pre)
      }
    } else if d == 6 {
      c6(x, pre)
    } else {
      c7(x, pre)
    }
  } else if d < 12 {
    if d < 10 {
      if d == 8 {
        c8(x, pre)
      } else {
        c9(x, pre)
      }
    } else if d == 10 {
      c10(x, pre)
    } else {
      c11(x, pre)
    }
  } else if d < 14 {
    if d == 12 {
      c12(x, pre)
    } else {
      c13(x, pre)
    }
  } else if d == 14 {
    c14(x, pre)
  } else {
    x
  }
}

fn c0(x: ByteArray, pre: ByteArray) -> ByteArray {
  c1(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(0, x))),
    ),
    pre,
  )
}

fn c1(x: ByteArray, pre: ByteArray) -> ByteArray {
  c2(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(1, x))),
    ),
    pre,
  )
}

fn c2(x: ByteArray, pre: ByteArray) -> ByteArray {
  c3(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(2, x))),
    ),
    pre,
  )
}

fn c3(x: ByteArray, pre: ByteArray) -> ByteArray {
  c4(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(3, x))),
    ),
    pre,
  )
}

fn c4(x: ByteArray, pre: ByteArray) -> ByteArray {
  c5(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(4, x))),
    ),
    pre,
  )
}

fn c5(x: ByteArray, pre: ByteArray) -> ByteArray {
  c6(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(5, x))),
    ),
    pre,
  )
}

fn c6(x: ByteArray, pre: ByteArray) -> ByteArray {
  c7(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(6, x))),
    ),
    pre,
  )
}

fn c7(x: ByteArray, pre: ByteArray) -> ByteArray {
  c8(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(7, x))),
    ),
    pre,
  )
}

fn c8(x: ByteArray, pre: ByteArray) -> ByteArray {
  c9(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(8, x))),
    ),
    pre,
  )
}

fn c9(x: ByteArray, pre: ByteArray) -> ByteArray {
  c10(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(9, x))),
    ),
    pre,
  )
}

fn c10(x: ByteArray, pre: ByteArray) -> ByteArray {
  c11(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(10, x))),
    ),
    pre,
  )
}

fn c11(x: ByteArray, pre: ByteArray) -> ByteArray {
  c12(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(11, x))),
    ),
    pre,
  )
}

fn c12(x: ByteArray, pre: ByteArray) -> ByteArray {
  c13(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(12, x))),
    ),
    pre,
  )
}

fn c13(x: ByteArray, pre: ByteArray) -> ByteArray {
  c14(
    slice_bytearray(
      0,
      16,
      blake2b_256(append_bytearray(pre, cons_bytearray(13, x))),
    ),
    pre,
  )
}

fn c14(x: ByteArray, pre: ByteArray) -> ByteArray {
  slice_bytearray(
    0,
    16,
    blake2b_256(append_bytearray(pre, cons_bytearray(14, x))),
  )
}
