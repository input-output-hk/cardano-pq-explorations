//// RFC 8391-STRUCTURED XMSS verification over blake2b_256 — the "middle
//// point": full RFC structure (keyed+bitmasked thash, L-tree, H_msg, ADRS;
//// n = 32, w = 16, len = 67, h = 10) but blake2b_256 instead of SHA-256.
////
//// Faithful pieces (vs xmss/simplified.ak's simplifications):
////   - keyed + bitmasked hashing: every F/H call derives a per-position
////     KEY and bitmask(s) via PRF(SEED, ADRS) over the 32-byte RFC
////     address structure, and XORs inputs with the masks;
////   - domain-separated primitives F/H/H_msg/PRF via toByte(i, 32)
////     prefixes (RFC 8391 §5.1);
////   - L-tree compression of the 67 WOTS+ chain ends into the leaf;
////   - randomized message hash H_msg(r || root || toByte(idx,32), M),
////     with r carried in the signature.
////
//// ADRS/PRF bytes are built exactly as RFC prescribes, but shared where
//// they repeat (computationally equivalent, measurably cheaper):
////   - pad_prf || seed (64 B) built once per verification;
////   - the 24-B ADRS prefix (head || type || w1 || w2) built once per
////     chain / L-tree level / tree level — only w3 and keyAndMask vary
////     per call.
////
//// Caveat: construction-faithful, mirrored 1:1 by gen_vectors.py, but not
//// cross-checked against the xmss-reference test vectors — sufficient for
//// cost measurement, not a conformance claim.
////
//// Signature: (idx, r [32 B], wots_sig [2,144 B], auth [320 B]) ~ 2.5 kB.
//// Public key: (root [32 B], seed [32 B]).

use aiken/builtin.{
  append_bytearray, blake2b_256, index_bytearray, integer_to_bytearray,
  slice_bytearray, xor_bytearray,
}

const len1 = 64

const len = 67

const height = 10

// toByte(i, 32) domain-separation prefixes (RFC 8391 §5.1)
const pad_f =
  #"0000000000000000000000000000000000000000000000000000000000000000"

const pad_h =
  #"0000000000000000000000000000000000000000000000000000000000000001"

const pad_hmsg =
  #"0000000000000000000000000000000000000000000000000000000000000002"

const pad_prf =
  #"0000000000000000000000000000000000000000000000000000000000000003"

// layer address (4 B) || tree address (8 B) || type (4 B): head is all
// zeros for single-tree XMSS, and type is one of exactly three values —
// precomputed as 16-B constants (saves an integer_to_bytearray + append
// per adrs_base call).
const head_ots = #"00000000000000000000000000000000"

const head_ltree = #"00000000000000000000000000000001"

const head_tree = #"00000000000000000000000000000002"

const kam0 = #"00000000"

const kam1 = #"00000001"

const kam2 = #"00000002"

/// Verify an XMSS-SHA2_10_256 signature against (root, seed).
pub fn verify(
  msg: ByteArray,
  idx: Int,
  r: ByteArray,
  wsig: ByteArray,
  auth: ByteArray,
  root: ByteArray,
  seed: ByteArray,
) -> Bool {
  and {
    idx >= 0,
    idx < 1024,
    // pad_prf || seed is identical in every PRF call: build it once
    {
      let prf_pre = append_bytearray(pad_prf, seed)
      // digest = H_msg(r || root || toByte(idx, 32), msg)
      let digest =
        blake2b_256(
          append_bytearray(
            pad_hmsg,
            append_bytearray(
              r,
              append_bytearray(
                root,
                append_bytearray(integer_to_bytearray(True, 32, idx), msg),
              ),
            ),
          ),
        )
      let csum = 960 - digit_sum(digest, 0)
      let leaf =
        ltree(
          wots_pk(digest, wsig, csum, 0, idx, prf_pre),
          len,
          idx,
          0,
          prf_pre,
        )
      tree_walk(leaf, idx, auth, 0, prf_pre) == root
    },
  }
}

/// The 24-byte ADRS prefix (head || type) || w1 || w2 — shared across
/// every call that only varies w3 (chain step / node index) and keyAndMask.
fn adrs_base(head16: ByteArray, w1: Int, w2: Int) -> ByteArray {
  append_bytearray(
    head16,
    append_bytearray(
      integer_to_bytearray(True, 4, w1),
      integer_to_bytearray(True, 4, w2),
    ),
  )
}

fn f(key: ByteArray, m: ByteArray) -> ByteArray {
  blake2b_256(append_bytearray(pad_f, append_bytearray(key, m)))
}

/// RAND_HASH: keyed H over two bitmasked children (RFC 8391 §4.1.4).
/// `node_pre` = pad_prf || seed || adrs_base(type, w1, w2): concatenation
/// is associative, so the shared 88-B PRF-input prefix is built once per
/// tree level — each call appends only w3 and the keyAndMask word.
/// `children` = left || right (64 B): XOR distributes over concatenation,
/// (l XOR bm0) || (r XOR bm1) = (l || r) XOR (bm0 || bm1), so both
/// children are masked with a single 64-B xor.
fn rand_hash(children: ByteArray, node_pre: ByteArray, w3: Int) -> ByteArray {
  let pre = append_bytearray(node_pre, integer_to_bytearray(True, 4, w3))
  let key = blake2b_256(append_bytearray(pre, kam0))
  let bm0 = blake2b_256(append_bytearray(pre, kam1))
  let bm1 = blake2b_256(append_bytearray(pre, kam2))
  blake2b_256(
    append_bytearray(
      pad_h,
      append_bytearray(
        key,
        xor_bytearray(False, children, append_bytearray(bm0, bm1)),
      ),
    ),
  )
}

// ---- WOTS+ with keyed, masked chains (ADRS type 0) ----

fn wots_pk(
  digest: ByteArray,
  wsig: ByteArray,
  csum: Int,
  i: Int,
  leaf_idx: Int,
  prf_pre: ByteArray,
) -> ByteArray {
  if i == len {
    #""
  } else {
    let d = digit(digest, csum, i)
    let start = slice_bytearray(i * 32, 32, wsig)
    // pad_prf || seed || (type = 0, OTS = leaf, chain = i) is fixed for
    // all steps of chain i — hoist the whole 88-B PRF-input prefix
    let chain_pre = append_bytearray(prf_pre, adrs_base(head_ots, leaf_idx, i))
    append_bytearray(
      chain(start, chain_pre, d),
      wots_pk(digest, wsig, csum, i + 1, leaf_idx, prf_pre),
    )
  }
}

/// One chain step: KEY = PRF(ADRS kam=0), BM = PRF(ADRS kam=1),
/// x' = F(KEY, x XOR BM). Only the hash address (step) varies per step;
/// `chain_pre` already carries pad_prf || seed || base24.
fn chain(x: ByteArray, chain_pre: ByteArray, from: Int) -> ByteArray {
  if from == 15 {
    x
  } else {
    let pre = append_bytearray(chain_pre, integer_to_bytearray(True, 4, from))
    let key = blake2b_256(append_bytearray(pre, kam0))
    let bm = blake2b_256(append_bytearray(pre, kam1))
    chain(f(key, xor_bytearray(False, x, bm)), chain_pre, from + 1)
  }
}

// ---- L-tree: compress 67 chain ends to the leaf (ADRS type 1) ----

fn ltree(
  buf: ByteArray,
  count: Int,
  leaf_idx: Int,
  h: Int,
  prf_pre: ByteArray,
) -> ByteArray {
  if count == 1 {
    slice_bytearray(0, 32, buf)
  } else {
    // (type = 1, L-tree = leaf_idx, height = h) fixed across this level
    let node_pre = append_bytearray(prf_pre, adrs_base(head_ltree, leaf_idx, h))
    ltree(
      ltree_level(buf, count, node_pre, 0),
      ( count + 1 ) / 2,
      leaf_idx,
      h + 1,
      prf_pre,
    )
  }
}

fn ltree_level(
  buf: ByteArray,
  count: Int,
  node_pre: ByteArray,
  i: Int,
) -> ByteArray {
  if 2 * i + 1 < count {
    // children are adjacent in the buffer: one 64-B slice fetches both
    append_bytearray(
      rand_hash(slice_bytearray(2 * i * 32, 64, buf), node_pre, i),
      ltree_level(buf, count, node_pre, i + 1),
    )
  } else if 2 * i < count {
    // odd node is lifted to the next level unchanged
    slice_bytearray(2 * i * 32, 32, buf)
  } else {
    #""
  }
}

// ---- main tree authentication walk (ADRS type 2) ----

fn tree_walk(
  node: ByteArray,
  idx: Int,
  auth: ByteArray,
  k: Int,
  prf_pre: ByteArray,
) -> ByteArray {
  if k == height {
    node
  } else {
    let sib = slice_bytearray(k * 32, 32, auth)
    let node_pre = append_bytearray(prf_pre, adrs_base(head_tree, 0, k))
    let children =
      if idx % 2 == 0 {
        append_bytearray(node, sib)
      } else {
        append_bytearray(sib, node)
      }
    let parent = rand_hash(children, node_pre, idx / 2)
    tree_walk(parent, idx / 2, auth, k + 1, prf_pre)
  }
}

// ---- base-16 digits of the digest (identical to wots/simplified.ak) ----

fn digit(msg: ByteArray, csum: Int, i: Int) -> Int {
  if i < len1 {
    nibble(msg, i)
  } else if i == len1 {
    csum / 256
  } else if i == len1 + 1 {
    csum / 16 % 16
  } else {
    csum % 16
  }
}

fn nibble(msg: ByteArray, i: Int) -> Int {
  if i % 2 == 0 {
    index_bytearray(msg, i / 2) / 16
  } else {
    index_bytearray(msg, i / 2) % 16
  }
}

fn digit_sum(msg: ByteArray, j: Int) -> Int {
  // iterate bytes, not nibbles: one index_bytearray per byte, both
  // nibbles extracted arithmetically (b / 16 + b % 16)
  if j == 32 {
    0
  } else {
    let b = index_bytearray(msg, j)
    b / 16 + b % 16 + digit_sum(msg, j + 1)
  }
}
