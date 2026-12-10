//// Plutus verifiers for the FD24 budget-only plain-SLH-DSA sets B-10,
//// E-2, E-6, H-5 and I-12 (pq-sphincs PARAMETERS.md): FIPS 205 mechanisms at
//// reduced-budget parameters, SHA-256-simple hashing, byte-conformant
//// against pq-sphincs (whose plain core is KAT-verified against the
//// SPHINCS+ reference implementation). One parametric core serves all
//// five sets:
////
////   B-10: h24 d3 w16, FORS 11 trees of 2^12, m = 20, 4,368 B (2^20)
////   E-2:  h32 d4 w32, FORS 15 trees of 2^10, m = 23, 4,960 B (2^30)
////   E-6:  h32 d4 w16, FORS 11 trees of 2^13, m = 22, 5,232 B (2^30)
////   H-5:  h40 d5 w16, FORS 13 trees of 2^12, m = 25, 6,160 B (2^40)
////   I-12: h44 d4 w16, FORS 8 trees of 2^16, m = 23, 5,136 B (2^40)
////
//// All five use n = 16 and the 22-byte
//// compressed ADRS of slhdsa/fips.ak; prefix sharing follows that module.
//// FD24 pins no wire format, so byte layout follows pq-sphincs: the
//// SPHINCS+ round-3.1 reference convention, which differs from FIPS 205
//// final only in the FORS index bit order (little-endian bit stream
//// rather than base_2b) — extracted here from one little-endian integer.
//// If the digest starts with AB CD, the first 12-bit FORS leaf index is
//// 0xDAB here and 0xABC under FIPS 205.
//// E-2's lg_w = 5 digits come from the big-integer bit stream
//// BE(msg) * 4 (128 bits zero-padded to 130 on the right), matching
//// pq-sphincs's generalized base_2b.

use aiken/builtin.{
  append_bytearray, bytearray_to_integer, cons_bytearray, index_bytearray,
  integer_to_bytearray, length_of_bytearray, sha2_256, slice_bytearray,
}
use aiken/math.{pow2}
use slhdsa/fips.{chain}

/// toByte(0, 64 - n): pads PK.seed to one SHA-256 block.
const zeros48 =
  #"000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"

const zeros8 = #"0000000000000000"

/// 2^125: position of the top 5-bit digit in the 130-bit E-2 stream.
const two_pow_125 = 42535295865117307932921825928971026432

/// FD24 B-10: 2^20 budget, 4,368 B signatures.
pub fn verify_b10(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  verify_core(msg, sig, pk_seed, pk_root, 4368, 11, 12, 4096, 17, 8, 3, wots16, 560)
}

/// FD24 E-2: 2^30 budget, w = 32, 4,960 B signatures.
pub fn verify_e2(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  verify_core(msg, sig, pk_seed, pk_root, 4960, 15, 10, 1024, 19, 8, 4, wots32_pk, 448)
}

/// FD24 E-6: 2^30 budget, 5,232 B signatures.
pub fn verify_e6(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  verify_core(msg, sig, pk_seed, pk_root, 5232, 11, 13, 8192, 18, 8, 4, wots16, 560)
}

/// FD24 H-5, 2^40 signatures per key.
pub fn verify_h5(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  verify_core(msg, sig, pk_seed, pk_root, 6160, 13, 12, 4096, 20, 8, 5, wots16, 560)
}

/// FD24 I-12, 2^40 signatures per key.
pub fn verify_i12(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  verify_core(msg, sig, pk_seed, pk_root, 5136, 8, 16, 65536, 16, 11, 4, wots16, 560)
}

/// Shared verify: geometry as arguments (k FORS trees of 2^a leaves,
/// d hypertree layers of height subtree_height); `wots` recomputes one layer's WOTS
/// chain ends, passed as a function value so each set's validator only
/// links the chain unroll it uses (w = 16 or w = 32).
fn verify_core(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
  sig_len: Int,
  k: Int,
  a: Int,
  pow2a: Int,
  md_bytes: Int,
  subtree_height: Int,
  d: Int,
  wots: fn(ByteArray, ByteArray, Int, ByteArray) -> ByteArray,
  wots_bytes: Int,
) -> Bool {
  and {
    length_of_bytearray(sig) == sig_len,
    {
      let pre64 = append_bytearray(pk_seed, zeros48)
      let r = slice_bytearray(0, 16, sig)
      // H_msg: MGF1-SHA-256(R || PK.seed || SHA-256(R || PK.seed ||
      // PK.root || M), m) — m <= 32, so a single MGF1 block (counter 0).
      let inner =
        sha2_256(
          append_bytearray(
            r,
            append_bytearray(pk_seed, append_bytearray(pk_root, msg)),
          ),
        )
      let tree_bits = subtree_height * ( d - 1 )
      let tree_bytes = ( tree_bits + 7 ) / 8
      let leaf_bytes = ( subtree_height + 7 ) / 8
      let leaves = pow2(subtree_height)
      let digest =
        slice_bytearray(
          0,
          md_bytes + tree_bytes + leaf_bytes,
          sha2_256(
            append_bytearray(
              r,
              append_bytearray(pk_seed, append_bytearray(inner, #"00000000")),
            ),
          ),
        )
      let md = slice_bytearray(0, md_bytes, digest)
      // H_msg stores the tree and leaf indices as separate big-endian fields.
      // I-12 uses the low 33 bits of five bytes and the low 11 bits of two.
      let idx_tree =
        bytearray_to_integer(True, slice_bytearray(md_bytes, tree_bytes, digest)) % pow2(tree_bits)
      let idx_leaf =
        bytearray_to_integer(True, slice_bytearray(md_bytes + tree_bytes, leaf_bytes, digest)) % leaves
      let kp4 = integer_to_bytearray(True, 4, idx_leaf)
      // Shared FORS prefix: pre64 || layer=00 || tree8.
      let pre_0t =
        append_bytearray(
          pre64,
          cons_bytearray(0, integer_to_bytearray(True, 8, idx_tree)),
        )
      // FORS_TREE prefix through the top 3 (zero) bytes of the height word.
      let pre_f3 =
        append_bytearray(
          pre_0t,
          cons_bytearray(3, append_bytearray(kp4, #"000000")),
        )
      // FORS_ROOTS prefix: pre_0t || 04 || kp4 || 0^8.
      let pre_roots =
        append_bytearray(
          pre_0t,
          cons_bytearray(4, append_bytearray(kp4, zeros8)),
        )
      let fors_pk =
        fors_all(
          bytearray_to_integer(False, md),
          sig,
          0,
          k,
          a,
          pow2a,
          16,
          ( a + 1 ) * 16,
          #"",
          pre_f3,
          pre_roots,
        )
      let base = 16 + k * ( a + 1 ) * 16
      ht_walk(fors_pk, sig, 0, idx_tree * leaves + idx_leaf, pre64, d, subtree_height, leaves, base, wots, wots_bytes) == pk_root
    },
  }
}

// ---- FORS: k trees of height a over the md bit stream ----

/// Reference-convention index extraction: tree i's leaf index is bits
/// [a*i, a*(i+1)) of md read little-endian, i.e. successive base-2^a
/// digits of the little-endian integer of md.
fn fors_all(
  m_int: Int,
  sig: ByteArray,
  i: Int,
  k: Int,
  a: Int,
  pow2a: Int,
  off: Int,
  entry: Int,
  acc: ByteArray,
  pre_f3: ByteArray,
  pre_roots: ByteArray,
) -> ByteArray {
  if i == k {
    slice_bytearray(0, 16, sha2_256(append_bytearray(pre_roots, acc)))
  } else {
    let gidx = i * pow2a + m_int % pow2a
    // Leaf = F over the revealed sk (tree index = global forest index).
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
                integer_to_bytearray(True, 4, gidx),
                slice_bytearray(off, 16, sig),
              ),
            ),
          ),
        ),
      )
    let root = fors_walk(leaf, gidx, off + 16, 0, a, sig, pre_f3)
    fors_all(
      m_int / pow2a,
      sig,
      i + 1,
      k,
      a,
      pow2a,
      off + entry,
      entry,
      append_bytearray(acc, root),
      pre_f3,
      pre_roots,
    )
  }
}

fn fors_walk(
  node: ByteArray,
  gidx: Int,
  pos: Int,
  lvl: Int,
  a: Int,
  sig: ByteArray,
  pre_f3: ByteArray,
) -> ByteArray {
  if lvl == a {
    node
  } else {
    let sib = slice_bytearray(pos, 16, sig)
    let children =
      if gidx % 2 == 0 {
        append_bytearray(node, sib)
      } else {
        append_bytearray(sib, node)
      }
    let half = gidx / 2
    let parent =
      slice_bytearray(
        0,
        16,
        sha2_256(
          append_bytearray(
            pre_f3,
            cons_bytearray(
              lvl + 1,
              append_bytearray(integer_to_bytearray(True, 4, half), children),
            ),
          ),
        ),
      )
    fors_walk(parent, half, pos + 16, lvl + 1, a, sig, pre_f3)
  }
}

// ---- Hypertree: d XMSS layers ----

fn ht_walk(
  m: ByteArray,
  sig: ByteArray,
  layer: Int,
  idx: Int,
  pre64: ByteArray,
  d: Int,
  subtree_height: Int,
  leaves: Int,
  base: Int,
  wots: fn(ByteArray, ByteArray, Int, ByteArray) -> ByteArray,
  wots_bytes: Int,
) -> ByteArray {
  if layer == d {
    m
  } else {
    let leaf_idx = idx % leaves
    let tree = idx / leaves
    let kp4 = integer_to_bytearray(True, 4, leaf_idx)
    let pos = base + layer * ( wots_bytes + 16 * subtree_height )
    // Shared layer prefix: pre64 || layer || tree8.
    let pre_lt =
      append_bytearray(
        pre64,
        cons_bytearray(layer, integer_to_bytearray(True, 8, tree)),
      )
    // WOTS_HASH prefix through the top 3 (zero) bytes of the chain word.
    let prew3 =
      append_bytearray(
        pre_lt,
        cons_bytearray(0, append_bytearray(kp4, #"000000")),
      )
    let wpk = wots(m, sig, pos, prew3)
    // Leaf = T_len under WOTS_PK: pre_lt || 01 || kp4 || 0^8.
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
    // TREE prefix: pre_lt || 02 || 0^4 (pad word) || 000000.
    let pret3 = append_bytearray(pre_lt, cons_bytearray(2, #"00000000000000"))
    let root = xmss_walk(leaf, leaf_idx, pos + wots_bytes, pret3, 0, subtree_height, sig)
    ht_walk(root, sig, layer + 1, tree, pre64, d, subtree_height, leaves, base, wots, wots_bytes)
  }
}

fn xmss_walk(
  node: ByteArray,
  idx: Int,
  pos: Int,
  pret3: ByteArray,
  lvl: Int,
  subtree_height: Int,
  sig: ByteArray,
) -> ByteArray {
  if lvl == subtree_height {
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
    xmss_walk(parent, half, pos + 16, pret3, lvl + 1, subtree_height, sig)
  }
}

// ---- WOTS+, w = 16 (35 chains; identical digit/checksum scheme to
// slhdsa/fips.ak, chains as a shared loop instead of unrolled steps) ----

fn wots16(m: ByteArray, sig: ByteArray, pos: Int, prew3: ByteArray) -> ByteArray {
  wots16_pk(m, sig, pos, 0, prew3, 0, #"")
}

fn wots16_pk(
  m: ByteArray,
  sig: ByteArray,
  pos: Int,
  j: Int,
  prew3: ByteArray,
  nsum: Int,
  acc: ByteArray,
) -> ByteArray {
  if j == 16 {
    let csum = 480 - nsum
    let e32 = wchain16(sig, pos, prew3, 32, csum / 256)
    let e33 = wchain16(sig, pos + 16, prew3, 33, csum / 16 % 16)
    let e34 = wchain16(sig, pos + 32, prew3, 34, csum % 16)
    append_bytearray(acc, append_bytearray(e32, append_bytearray(e33, e34)))
  } else {
    let b = index_bytearray(m, j)
    let hi = b / 16
    let lo = b % 16
    let i = 2 * j
    let e0 = wchain16(sig, pos, prew3, i, hi)
    let e1 = wchain16(sig, pos + 16, prew3, i + 1, lo)
    wots16_pk(
      m,
      sig,
      pos + 32,
      j + 1,
      prew3,
      nsum + hi + lo,
      append_bytearray(acc, append_bytearray(e0, e1)),
    )
  }
}

/// w = 16 chains reuse slhdsa/fips.ak's unrolled shared-tail steps
/// (byte-identical hashing; measurably cheaper than a step loop).
fn wchain16(sig: ByteArray, pos: Int, prew3: ByteArray, i: Int, dg: Int) -> ByteArray {
  chain(slice_bytearray(pos, 16, sig), prew3, i, dg)
}

// ---- WOTS+, w = 32 (E-2: 26 message digits + 2 checksum digits) ----

/// Digits are successive 5-bit chunks (MSB first) of BE(m) * 4: the
/// 128-bit message zero-padded to 130 bits on the right.
fn wots32_pk(m: ByteArray, sig: ByteArray, pos: Int, prew3: ByteArray) -> ByteArray {
  w32_msg(bytearray_to_integer(True, m) * 4, two_pow_125, 0, sig, pos, prew3, 0, #"")
}

fn w32_msg(
  st: Int,
  p: Int,
  i: Int,
  sig: ByteArray,
  pos: Int,
  prew3: ByteArray,
  dsum: Int,
  acc: ByteArray,
) -> ByteArray {
  if i == 26 {
    // csum = sum(31 - digit) over the 26 message digits, max 806:
    // exactly two 5-bit checksum digits.
    let csum = 806 - dsum
    let e26 = wchain32(sig, pos, prew3, 26, csum / 32)
    let e27 = wchain32(sig, pos + 16, prew3, 27, csum % 32)
    append_bytearray(acc, append_bytearray(e26, e27))
  } else {
    let dg = st / p % 32
    let e = wchain32(sig, pos, prew3, i, dg)
    w32_msg(
      st,
      p / 32,
      i + 1,
      sig,
      pos + 16,
      prew3,
      dsum + dg,
      append_bytearray(acc, e),
    )
  }
}

/// w = 32 chain from digit `d` to the chain end (step 31), unrolled into
/// shared-tail step functions like slhdsa/fips.ak's w = 16 chain: chain
/// from d runs steps d, d+1, .., 30. A digit of 31 returns the input
/// untouched, before the per-chain prefix is built. The dispatch is a
/// 5-comparison binary search on d.
fn wchain32(sig: ByteArray, pos: Int, prew3: ByteArray, i: Int, d: Int) -> ByteArray {
  let x = slice_bytearray(pos, 16, sig)
  if d == 31 {
    x
  } else {
    let pre = append_bytearray(prew3, cons_bytearray(i, #"000000"))
    if d <= 15 {
      if d <= 7 {
        if d <= 3 {
          if d <= 1 {
            if d <= 0 {
              d0(x, pre)
            } else {
              d1(x, pre)
            }
          } else {
            if d <= 2 {
              d2(x, pre)
            } else {
              d3(x, pre)
            }
          }
        } else {
          if d <= 5 {
            if d <= 4 {
              d4(x, pre)
            } else {
              d5(x, pre)
            }
          } else {
            if d <= 6 {
              d6(x, pre)
            } else {
              d7(x, pre)
            }
          }
        }
      } else {
        if d <= 11 {
          if d <= 9 {
            if d <= 8 {
              d8(x, pre)
            } else {
              d9(x, pre)
            }
          } else {
            if d <= 10 {
              d10(x, pre)
            } else {
              d11(x, pre)
            }
          }
        } else {
          if d <= 13 {
            if d <= 12 {
              d12(x, pre)
            } else {
              d13(x, pre)
            }
          } else {
            if d <= 14 {
              d14(x, pre)
            } else {
              d15(x, pre)
            }
          }
        }
      }
    } else {
      if d <= 23 {
        if d <= 19 {
          if d <= 17 {
            if d <= 16 {
              d16(x, pre)
            } else {
              d17(x, pre)
            }
          } else {
            if d <= 18 {
              d18(x, pre)
            } else {
              d19(x, pre)
            }
          }
        } else {
          if d <= 21 {
            if d <= 20 {
              d20(x, pre)
            } else {
              d21(x, pre)
            }
          } else {
            if d <= 22 {
              d22(x, pre)
            } else {
              d23(x, pre)
            }
          }
        }
      } else {
        if d <= 27 {
          if d <= 25 {
            if d <= 24 {
              d24(x, pre)
            } else {
              d25(x, pre)
            }
          } else {
            if d <= 26 {
              d26(x, pre)
            } else {
              d27(x, pre)
            }
          }
        } else {
          if d <= 29 {
            if d <= 28 {
              d28(x, pre)
            } else {
              d29(x, pre)
            }
          } else {
            d30(x, pre)
          }
        }
      }
    }
  }
}

fn d0(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(0, x))),
    )
  d1(y, pre)
}

fn d1(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(1, x))),
    )
  d2(y, pre)
}

fn d2(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(2, x))),
    )
  d3(y, pre)
}

fn d3(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(3, x))),
    )
  d4(y, pre)
}

fn d4(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(4, x))),
    )
  d5(y, pre)
}

fn d5(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(5, x))),
    )
  d6(y, pre)
}

fn d6(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(6, x))),
    )
  d7(y, pre)
}

fn d7(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(7, x))),
    )
  d8(y, pre)
}

fn d8(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(8, x))),
    )
  d9(y, pre)
}

fn d9(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(9, x))),
    )
  d10(y, pre)
}

fn d10(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(10, x))),
    )
  d11(y, pre)
}

fn d11(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(11, x))),
    )
  d12(y, pre)
}

fn d12(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(12, x))),
    )
  d13(y, pre)
}

fn d13(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(13, x))),
    )
  d14(y, pre)
}

fn d14(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(14, x))),
    )
  d15(y, pre)
}

fn d15(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(15, x))),
    )
  d16(y, pre)
}

fn d16(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(16, x))),
    )
  d17(y, pre)
}

fn d17(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(17, x))),
    )
  d18(y, pre)
}

fn d18(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(18, x))),
    )
  d19(y, pre)
}

fn d19(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(19, x))),
    )
  d20(y, pre)
}

fn d20(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(20, x))),
    )
  d21(y, pre)
}

fn d21(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(21, x))),
    )
  d22(y, pre)
}

fn d22(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(22, x))),
    )
  d23(y, pre)
}

fn d23(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(23, x))),
    )
  d24(y, pre)
}

fn d24(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(24, x))),
    )
  d25(y, pre)
}

fn d25(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(25, x))),
    )
  d26(y, pre)
}

fn d26(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(26, x))),
    )
  d27(y, pre)
}

fn d27(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(27, x))),
    )
  d28(y, pre)
}

fn d28(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(28, x))),
    )
  d29(y, pre)
}

fn d29(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(29, x))),
    )
  d30(y, pre)
}

fn d30(x: ByteArray, pre: ByteArray) -> ByteArray {
  let y =
    slice_bytearray(
      0,
      16,
      sha2_256(append_bytearray(pre, cons_bytearray(30, x))),
    )
  y
}
