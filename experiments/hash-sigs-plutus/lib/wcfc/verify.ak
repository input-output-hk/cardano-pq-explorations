//// KN25 W+C+F+C (h24d2 w16) verification using only Plutus builtins:
//// the SPHINCS+C variant (Hülsing-Kudinov-Ronen-Yogev, IEEE S&P 2023)
//// at the Kudinov-Nick 2025 reduced-budget parameters — a WOTS+C
//// hypertree certifying a FORS+C few-time instance, SHA-256-simple
//// hashing. Byte-conformant against pq-sphincs, whose SPHINCS+C layer
//// is byte-conformant against the scheme authors' own implementation
//// (eyalr0/sphincsplusc) at their published parameter sets.
////
//// Parameters: n = 16, hypertree h = 24 / d = 2 (12-level trees),
//// WOTS+C w = 16 — 32 chains, required digit sum 240 — FORS+C with
//// k = 7 transmitted trees of 2^16 leaves plus a removed tree signed by
//// 16 ground zero bits in H_msg. Signature budget 2^20. Signature
//// 3,340 B; public key 32 B.
////
//// Signature layout (offsets in bytes):
////   [0,16)        R
////   [16,20)       FORS+C counter (big-endian, counts from 1; 0 rejects)
////   [20,1924)     7 FORS trees: sk (16) || auth path (16 x 16) each
////   [1924,2632)   layer 0: WOTS+C sig (512) || auth path (192) ||
////                 WOTS+C counter (4, big-endian, != 0)
////   [2632,3340)   layer 1, same shape
////
//// H_msg = MGF1-SHA-256(R || PK.seed || SHA-256(R || pk || msg || ctr)),
//// read as: 2 zeroed bytes (must be 0x0000 — the removed FORS tree) ||
//// 14 digest bytes (7 x 16-bit little-endian tree indices, the fork's
//// LSB-first bit order) || 12-bit hypertree index || 12-bit leaf index.
//// The WOTS+C layers (type-7 counter thash, fixed digit sum, tree walk)
//// are shared with the PORS+FP verifier (porsfp/verify).

use aiken/builtin.{
  append_bytearray, bytearray_to_integer, cons_bytearray, index_bytearray,
  integer_to_bytearray, length_of_bytearray, sha2_256, slice_bytearray,
}
use porsfp/verify as spx

const fors_trees = 7

const fors_height = 16

/// Byte offsets of the signature regions.
const off_counter = 16

const off_fors = 20

const off_layer0 = 1924

const off_layer1 = 2632

const sig_len = 3340

const digit_sum = 240

const zeros48 =
  #"000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"

const zeros8 = #"0000000000000000"

/// Verifies a detached W+C+F+C signature over `msg` (pq-sphincs
/// verify_detached_c, KN25 h24d2 w16, SHA-256-simple).
pub fn verify(
  msg: ByteArray,
  sig: ByteArray,
  pk_seed: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  and {
    length_of_bytearray(sig) == sig_len,
    bytearray_to_integer(True, slice_bytearray(off_counter, 4, sig)) != 0,
    {
      let pre64 = append_bytearray(pk_seed, zeros48)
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
      // zeroed(2) || fors digest(14) || tree(2) || leaf(2) = 20 bytes.
      let buf = spx.grow(mseed, #"", 20)
      let tree = bytearray_to_integer(True, slice_bytearray(16, 2, buf)) % 4096
      let leaf_idx =
        bytearray_to_integer(True, slice_bytearray(18, 2, buf)) % 4096
      let kp4 = integer_to_bytearray(True, 4, leaf_idx)
      let tree8 = integer_to_bytearray(True, 8, tree)
      let pre_0t = append_bytearray(pre64, cons_bytearray(0, tree8))
      let pre_f3 =
        append_bytearray(
          pre_0t,
          cons_bytearray(3, append_bytearray(kp4, #"000000")),
        )
      // 7 FORS roots from the revealed secrets and auth paths.
      let roots = fors_roots(buf, 0, sig, pre_f3, #"")
      // FORS pk = thash over the concatenated roots (type 4, FORSPK).
      let pre_p4 =
        append_bytearray(pre_0t, cons_bytearray(4, append_bytearray(kp4, zeros8)))
      let fors_pk =
        slice_bytearray(0, 16, sha2_256(append_bytearray(pre_p4, roots)))
      let (nsum0, root0) =
        spx.wots_layer(fors_pk, pre_0t, kp4, leaf_idx, sig, off_layer0)
      let pre_1t = append_bytearray(pre64, cons_bytearray(1, zeros8))
      let (nsum1, root1) =
        spx.wots_layer(
          root0,
          pre_1t,
          integer_to_bytearray(True, 4, tree),
          tree,
          sig,
          off_layer1,
        )
      and {
        // The removed tree: H_msg's first 16 bits must be zero.
        slice_bytearray(0, 2, buf) == #"0000",
        bytearray_to_integer(True, slice_bytearray(off_layer0 + 704, 4, sig)) != 0,
        bytearray_to_integer(True, slice_bytearray(off_layer1 + 704, 4, sig)) != 0,
        nsum0 == digit_sum,
        nsum1 == digit_sum,
        root1 == pk_root,
      }
    },
  }
}

/// Recomputes the 7 FORS tree roots. Tree i's 16-bit leaf index is the
/// little-endian byte pair buf[2+2i .. 4+2i) (LSB-first bit extraction on
/// byte-aligned 16-bit chunks); its global leaf index offset is i * 2^16.
fn fors_roots(
  buf: ByteArray,
  i: Int,
  sig: ByteArray,
  pre_f3: ByteArray,
  acc: ByteArray,
) -> ByteArray {
  if i == fors_trees {
    acc
  } else {
    let idx = bytearray_to_integer(False, slice_bytearray(2 + 2 * i, 2, buf))
    let base = off_fors + i * 272
    // Leaf = thash(sk) at height 0, global index idx + i*2^16.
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
                integer_to_bytearray(True, 4, idx + i * 65536),
                slice_bytearray(base, 16, sig),
              ),
            ),
          ),
        ),
      )
    let root = fors_walk(leaf, idx, i * 65536, base + 16, pre_f3, 0, sig)
    fors_roots(buf, i + 1, sig, pre_f3, append_bytearray(acc, root))
  }
}

/// Walks one FORS auth path (16 levels), carrying the global index
/// offset so every node hashes at its global position, as in the
/// reference's compute_root.
fn fors_walk(
  node: ByteArray,
  idx: Int,
  offset: Int,
  pos: Int,
  pre_f3: ByteArray,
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
    let half = idx / 2
    let off2 = offset / 2
    let parent =
      slice_bytearray(
        0,
        16,
        sha2_256(
          append_bytearray(
            pre_f3,
            cons_bytearray(
              lvl + 1,
              append_bytearray(
                integer_to_bytearray(True, 4, half + off2),
                children,
              ),
            ),
          ),
        ),
      )
    fors_walk(parent, half, off2, pos + 16, pre_f3, lvl + 1, sig)
  }
}
