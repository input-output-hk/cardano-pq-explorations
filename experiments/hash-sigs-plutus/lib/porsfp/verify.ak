//// KN25 W+C+P+FP "cheap verify" (h24d2 w16) verification using only
//// Plutus builtins: a WOTS+C hypertree (Hülsing-Kudinov-Ronen-Yogev
//// compression, no checksum chains) certifying a PORS+FP few-time
//// instance (Abri-Katz forced pruning), at the Kudinov-Nick 2025
//// cheap-verify parameters with SHA-256-simple hashing. Byte-conformant
//// against pq-sphincs (the defining implementation — no other exists;
//// wire format in pq-sphincs/PORS-FP-FORMAT.md), whose PORS+FP layer is
//// validated statistically against the paper's exact |Octopus| PMF.
////
//// Parameters: n = 16, hypertree h = 24 / d = 2 (12-level trees),
//// WOTS+C w = 16 — 32 chains, required digit sum 240, no zero bits —
//// PORS tree t = 2^19 leaves, k = 8 reveals, m_max = 97 auth slots.
//// Signature budget 2^20. Signature 3,116 B; public key 32 B.
////
//// Signature layout (offsets in bytes):
////   [0,16)        R
////   [16,20)       forced-pruning counter (big-endian, counts from 0)
////   [20,148)      k = 8 revealed secrets, ascending leaf index
////   [148,1700)    m_max = 97 Octopus auth slots (traversal order,
////                 unused tail must be all-zero)
////   [1700,2408)   layer 0: WOTS+C sig (512) || auth path (192) ||
////                 WOTS+C counter (4, big-endian, != 0)
////   [2408,3116)   layer 1, same shape
////
//// Hashing (pq-sphincs Sha2Simple, the SPHINCS+ SHA-256 instantiation):
////   thash    = Trunc_16(SHA-256(PK.seed || toByte(0,48) || ADRS^c || M))
////   ADRS^c   = layer(1) || tree(8) || type(1) || keypair(4) ||
////              counter(4) || index(4)   — 22 bytes; the counter word is
////              the WOTS+C grind counter in type-7 addresses, else
////              000000 || chain-or-height byte
////   H2 (position + subset) = MGF1-SHA-256(R || PK.seed ||
////              SHA-256(R || pk || msg || fp_counter), read as a stream)
////
//// The H2 stream yields 12 bits of hypertree index, 12 bits of leaf
//// index, then 19-bit chunks rejection-sampled (duplicates skipped)
//// into the sorted 8-subset of PORS leaves. The Octopus walk merges the
//// 8 leaves bottom-up over 19 levels, consuming an auth slot whenever a
//// node's sibling is not itself on the walk; the verifier recounts the
//// consumed slots (<= 97, remainder zero — forced pruning is a
//// well-formedness condition, not advice).

use aiken/builtin.{
  append_bytearray, bytearray_to_integer, cons_bytearray, index_bytearray,
  integer_to_bytearray, length_of_bytearray, sha2_256, slice_bytearray,
}

/// PORS tree: t = 2^19 leaves, so 19 merge levels and 19-bit samples.
const pors_levels = 19

const pors_t = 524288

const subset_k = 8

const auth_slots = 97

/// Byte offsets of the signature regions.
const off_counter = 16

const off_secrets = 20

const off_auth = 148

const off_layer0 = 1700

const off_layer1 = 2408

const sig_len = 3116

/// WOTS+C: 32 chains of 4-bit digits summing to 240; 12-level trees.
const digit_sum = 240

const tree_height = 12

/// toByte(0, 64 - n): pads PK.seed to one SHA-256 block.
const zeros48 =
  #"000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"

const zeros8 = #"0000000000000000"

/// Verifies a detached W+C+P+FP signature over `msg` (pq-sphincs
/// verify_detached_fp, KN25 h24d2 w16, SHA-256-simple).
pub fn verify(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  and {
    length_of_bytearray(sig) == sig_len,
    {
      let pre64 = append_bytearray(pk_seed, zeros48)
      // H2 stream seed: R || PK.seed || SHA-256(R || pk || msg || ctr).
      let r = slice_bytearray(0, 16, sig)
      let inner =
        sha2_256(
          append_bytearray(
            r,
            append_bytearray(
              pk_seed,
              append_bytearray(
                pk_root,
                append_bytearray(msg, slice_bytearray(off_counter, 4, sig)),
              ),
            ),
          ),
        )
      let mseed = append_bytearray(r, append_bytearray(pk_seed, inner))
      let buf0 = grow(mseed, #"", 4)
      let tree = bytearray_to_integer(True, slice_bytearray(0, 2, buf0)) % 4096
      let leaf_idx =
        bytearray_to_integer(True, slice_bytearray(2, 2, buf0)) % 4096
      let subset = sample(mseed, buf0, 4, [], 0)
      // FTS address prefix: layer 0 || tree || FORS_TREE || keypair.
      let kp4 = integer_to_bytearray(True, 4, leaf_idx)
      let tree8 = integer_to_bytearray(True, 8, tree)
      let pre_0t = append_bytearray(pre64, cons_bytearray(0, tree8))
      let pre_f3 =
        append_bytearray(
          pre_0t,
          cons_bytearray(3, append_bytearray(kp4, #"000000")),
        )
      let leaves = fts_leaves(subset, 0, sig, pre_f3)
      let (fts_root, consumed) = fts_fold(leaves, 1, 0, sig, pre_f3)
      // Layer 0 sits at the same (layer, tree) as the FTS instance.
      let (nsum0, root0) =
        wots_layer(fts_root, pre_0t, kp4, leaf_idx, sig, off_layer0)
      // Layer 1: tree index 0, keypair = the 12 hypertree bits.
      let pre_1t = append_bytearray(pre64, cons_bytearray(1, zeros8))
      let (nsum1, root1) =
        wots_layer(
          root0,
          pre_1t,
          integer_to_bytearray(True, 4, tree),
          tree,
          sig,
          off_layer1,
        )
      and {
        // Forced pruning: |Octopus| <= m_max, zero tail (both malleability
        // guards — the auth region length is part of the format).
        consumed <= auth_slots,
        slice_bytearray(
          off_auth + consumed * 16,
          ( auth_slots - consumed ) * 16,
          sig,
        ) == integer_to_bytearray(True, ( auth_slots - consumed ) * 16, 0),
        // WOTS+C: counters count from 1 (0 is the reject marker) and the
        // compressed digest's digits must sum to exactly 240.
        bytearray_to_integer(True, slice_bytearray(off_layer0 + 704, 4, sig)) != 0,
        bytearray_to_integer(True, slice_bytearray(off_layer1 + 704, 4, sig)) != 0,
        nsum0 == digit_sum,
        nsum1 == digit_sum,
        root1 == pk_root,
      }
    },
  }
}

// ---- H2: MGF1-SHA-256 stream, lazily extended ----

/// Extends `buf` with 32-byte MGF1 blocks SHA-256(mseed || ctr) until it
/// holds at least `need` bytes.
pub fn grow(mseed: ByteArray, buf: ByteArray, need: Int) -> ByteArray {
  if length_of_bytearray(buf) >= need {
    buf
  } else {
    grow(
      mseed,
      append_bytearray(
        buf,
        sha2_256(
          append_bytearray(
            mseed,
            integer_to_bytearray(True, 4, length_of_bytearray(buf) / 32),
          ),
        ),
      ),
      need,
    )
  }
}

/// Rejection-samples 19-bit big-endian chunks into the sorted k-subset of
/// distinct PORS leaf indices (duplicates skipped; every masked value is
/// already < t since t = 2^19).
fn sample(
  mseed: ByteArray,
  buf: ByteArray,
  pos: Int,
  acc: List<Int>,
  count: Int,
) -> List<Int> {
  if count == subset_k {
    acc
  } else {
    let buf2 = grow(mseed, buf, pos + 3)
    let v = bytearray_to_integer(True, slice_bytearray(pos, 3, buf2)) % pors_t
    if member(acc, v) {
      sample(mseed, buf2, pos + 3, acc, count)
    } else {
      sample(mseed, buf2, pos + 3, insert(acc, v), count + 1)
    }
  }
}

fn member(xs: List<Int>, v: Int) -> Bool {
  when xs is {
    [] -> False
    [x, ..rest] -> x == v || member(rest, v)
  }
}

fn insert(xs: List<Int>, v: Int) -> List<Int> {
  when xs is {
    [] -> [v]
    [x, ..rest] ->
      if v < x {
        [v, ..xs]
      } else {
        let tail = insert(rest, v)
        [x, ..tail]
      }
  }
}

// ---- PORS+FP: leaves, then 19 Octopus merge levels ----

/// Leaf j = F over the j-th revealed secret, tree index = the leaf's
/// global index (t = 2^19 is a power of two: every leaf is "deep").
fn fts_leaves(
  subset: List<Int>,
  j: Int,
  sig: ByteArray,
  pre_f3: ByteArray,
) -> List<(Int, ByteArray)> {
  when subset is {
    [] -> []
    [i, ..rest] -> {
      let leaf =
        slice_bytearray(
          0,
          16,
          sha2_256(
            append_bytearray(
              pre_f3,
              cons_bytearray(
                0,
                append_bytearray(
                  integer_to_bytearray(True, 4, i),
                  slice_bytearray(off_secrets + j * 16, 16, sig),
                ),
              ),
            ),
          ),
        )
      let tail = fts_leaves(rest, j + 1, sig, pre_f3)
      [(i, leaf), ..tail]
    }
  }
}

/// Runs the 19 merge levels and returns (root, auth slots consumed).
/// Positions stay sorted and distinct at every level, so the walk always
/// terminates in the single node (0, root).
fn fts_fold(
  items: List<(Int, ByteArray)>,
  level: Int,
  consumed: Int,
  sig: ByteArray,
  pre_f3: ByteArray,
) -> (ByteArray, Int) {
  if level > pors_levels {
    expect [(0, root)] = items
    (root, consumed)
  } else {
    let (next, c) = merge_level(items, level, consumed, sig, pre_f3)
    fts_fold(next, level + 1, c, sig, pre_f3)
  }
}

/// One Octopus level: adjacent siblings on the walk merge for free, a
/// lone node consumes the next auth slot (sides by position parity).
fn merge_level(
  items: List<(Int, ByteArray)>,
  level: Int,
  consumed: Int,
  sig: ByteArray,
  pre_f3: ByteArray,
) -> (List<(Int, ByteArray)>, Int) {
  when items is {
    [] -> ([], consumed)
    [(p, node), ..rest] -> {
      let paired =
        when rest is {
          [(p2, _), ..] -> p2 == p + 1 && p % 2 == 0
          [] -> False
        }
      if paired {
        expect [(_, node2), ..rest2] = rest
        let parent =
          fts_node(level, p / 2, append_bytearray(node, node2), pre_f3)
        let (tail, c) = merge_level(rest2, level, consumed, sig, pre_f3)
        ([(p / 2, parent), ..tail], c)
      } else {
        let sib = slice_bytearray(off_auth + consumed * 16, 16, sig)
        let children =
          if p % 2 == 0 {
            append_bytearray(node, sib)
          } else {
            append_bytearray(sib, node)
          }
        let parent = fts_node(level, p / 2, children, pre_f3)
        let (tail, c) = merge_level(rest, level, consumed + 1, sig, pre_f3)
        ([(p / 2, parent), ..tail], c)
      }
    }
  }
}

fn fts_node(
  level: Int,
  pos: Int,
  children: ByteArray,
  pre_f3: ByteArray,
) -> ByteArray {
  slice_bytearray(
    0,
    16,
    sha2_256(
      append_bytearray(
        pre_f3,
        cons_bytearray(
          level,
          append_bytearray(integer_to_bytearray(True, 4, pos), children),
        ),
      ),
    ),
  )
}

// ---- WOTS+C hypertree layer ----

/// One layer: compress `m` through the type-7 counter thash, recompute
/// the 32 chain ends (digits are LSB-first nibbles: low nibble = even
/// chain), hash them into the leaf, walk the 12-level auth path. Returns
/// (digit sum, layer root); the caller checks the sum against 240.
pub fn wots_layer(
  m: ByteArray,
  pre_lt: ByteArray,
  kp4: ByteArray,
  leaf_idx: Int,
  sig: ByteArray,
  base: Int,
) -> (Int, ByteArray) {
  // Compressed digest: type 7, counter word = the WOTS+C grind counter.
  let digest =
    slice_bytearray(
      0,
      16,
      sha2_256(
        append_bytearray(
          pre_lt,
          cons_bytearray(
            7,
            append_bytearray(
              kp4,
              append_bytearray(
                slice_bytearray(base + 704, 4, sig),
                append_bytearray(#"00000000", m),
              ),
            ),
          ),
        ),
      ),
    )
  // WOTS_HASH prefix through the top 3 (zero) bytes of the chain word.
  let prew3 =
    append_bytearray(
      pre_lt,
      cons_bytearray(0, append_bytearray(kp4, #"000000")),
    )
  let (nsum, wpk) = wots_pk(digest, sig, base, 0, prew3, 0, #"")
  // leaf = T_len under WOTS_PK.
  let leaf =
    slice_bytearray(
      0,
      16,
      sha2_256(
        append_bytearray(
          pre_lt,
          cons_bytearray(
            1,
            append_bytearray(kp4, append_bytearray(zeros8, wpk)),
          ),
        ),
      ),
    )
  // TREE prefix: type 2, keypair word zero.
  let pret3 = append_bytearray(pre_lt, cons_bytearray(2, #"00000000000000"))
  (nsum, tree_walk(leaf, leaf_idx, base + 512, pret3, 0, sig))
}

/// Recomputes the 32 chain ends: one digest byte per iteration (chains 2j
/// = low nibble, 2j + 1 = high nibble — the fork's LSB-first base_w),
/// accumulating the digit sum. No checksum chains.
fn wots_pk(
  digest: ByteArray,
  sig: ByteArray,
  pos: Int,
  j: Int,
  prew3: ByteArray,
  nsum: Int,
  acc: ByteArray,
) -> (Int, ByteArray) {
  if j == 16 {
    (nsum, acc)
  } else {
    let b = index_bytearray(digest, j)
    let lo = b % 16
    let hi = b / 16
    let i = 2 * j
    let e0 = chain(slice_bytearray(pos, 16, sig), prew3, i, lo)
    let e1 = chain(slice_bytearray(pos + 16, 16, sig), prew3, i + 1, hi)
    wots_pk(
      digest,
      sig,
      pos + 32,
      j + 1,
      prew3,
      nsum + lo + hi,
      append_bytearray(acc, append_bytearray(e0, e1)),
    )
  }
}

fn tree_walk(
  node: ByteArray,
  idx: Int,
  pos: Int,
  pret3: ByteArray,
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
    let half = idx / 2
    let parent =
      slice_bytearray(
        0,
        16,
        sha2_256(
          append_bytearray(
            pret3,
            cons_bytearray(
              lvl + 1,
              append_bytearray(integer_to_bytearray(True, 4, half), children),
            ),
          ),
        ),
      )
    tree_walk(parent, half, pos + 16, pret3, lvl + 1, sig)
  }
}

/// WOTS chain from digit `d` to the chain end (step 15), unrolled into
/// shared-tail step functions (same treatment as slhdsa/fips.ak). A digit
/// of 15 returns the input untouched.
fn chain(x: ByteArray, prew3: ByteArray, i: Int, d: Int) -> ByteArray {
  if d == 15 {
    x
  } else {
    let pre = append_bytearray(prew3, cons_bytearray(i, #"000000"))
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
    } else {
      c14(x, pre)
    }
  }
}

fn c0(x: ByteArray, pre: ByteArray) -> ByteArray {
  c1(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(0, x))),
    ),
    pre,
  )
}

fn c1(x: ByteArray, pre: ByteArray) -> ByteArray {
  c2(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(1, x))),
    ),
    pre,
  )
}

fn c2(x: ByteArray, pre: ByteArray) -> ByteArray {
  c3(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(2, x))),
    ),
    pre,
  )
}

fn c3(x: ByteArray, pre: ByteArray) -> ByteArray {
  c4(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(3, x))),
    ),
    pre,
  )
}

fn c4(x: ByteArray, pre: ByteArray) -> ByteArray {
  c5(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(4, x))),
    ),
    pre,
  )
}

fn c5(x: ByteArray, pre: ByteArray) -> ByteArray {
  c6(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(5, x))),
    ),
    pre,
  )
}

fn c6(x: ByteArray, pre: ByteArray) -> ByteArray {
  c7(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(6, x))),
    ),
    pre,
  )
}

fn c7(x: ByteArray, pre: ByteArray) -> ByteArray {
  c8(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(7, x))),
    ),
    pre,
  )
}

fn c8(x: ByteArray, pre: ByteArray) -> ByteArray {
  c9(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(8, x))),
    ),
    pre,
  )
}

fn c9(x: ByteArray, pre: ByteArray) -> ByteArray {
  c10(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(9, x))),
    ),
    pre,
  )
}

fn c10(x: ByteArray, pre: ByteArray) -> ByteArray {
  c11(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(10, x))),
    ),
    pre,
  )
}

fn c11(x: ByteArray, pre: ByteArray) -> ByteArray {
  c12(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(11, x))),
    ),
    pre,
  )
}

fn c12(x: ByteArray, pre: ByteArray) -> ByteArray {
  c13(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(12, x))),
    ),
    pre,
  )
}

fn c13(x: ByteArray, pre: ByteArray) -> ByteArray {
  c14(
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(13, x))),
    ),
    pre,
  )
}

fn c14(x: ByteArray, pre: ByteArray) -> ByteArray {
  slice_bytearray(0, 16, sha2_256(append_bytearray(pre, cons_bytearray(14, x))))
}
