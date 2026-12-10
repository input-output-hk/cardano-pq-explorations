//// RFC 8554-faithful LMS verification (LMS_SHA256_M32_H10 +
//// LMOTS_SHA256_N32_W4: n = m = 32, w = 4, p = 67, h = 10) — the NIST
//// SP 800-208-approved sibling of xmss_rfc.ak, chosen with w = 4 so the
//// chain structure (67 chains x <=15 steps) is directly comparable.
////
//// LMS keeps XMSS's per-position tweaks — every hash input is bound to
//// the 16-byte key identifier I, the leaf/node number, the chain index,
//// and a domain tag (D_MESG/D_PBLC/D_LEAF/D_INTR) — but drops the
//// keyed+bitmasked thash: no PRF-derived KEY, no XOR masks, no L-tree.
//// So it retains the multi-target defenses at ~1 hash per chain step
//// instead of xmss_rfc's 3 (its proof leans on the ROM instead of plain
//// second-preimage resistance; cf. the XMSS-T analysis, Hülsing et al.,
//// PKC 2016).
////
////   Q       = H(I || u32(q) || D_MESG || C || msg)   (C = randomizer)
////   digits  = 64 nibbles of Q + 3 checksum nibbles (RFC 8554 cksm/ls=4
////             encoding == the same digit stream as RFC 8391 w=16)
////   z[i]    = finish chain i:  tmp -> H(I || u32(q) || u16(i) || u8(j) || tmp)
////   Kc      = H(I || u32(q) || D_PBLC || z[0] || ... || z[66])
////   leaf    = H(I || u32(2^h + q) || D_LEAF || Kc)
////   walk    = node -> H(I || u32(node_num/2) || D_INTR || left || right)
////   valid   iff  root reached == T1
////
//// Verifier takes the parsed signature fields (q, C, y, path) — the RFC
//// wire form adds two 4-byte type codes (sig 2,508 B; pk I+T1 = 48 B
//// + 8 B types). Byte-conformant: accepts the RFC 8554 Appendix F Test
//// Case 2 level-0 signature (vectors_lms_reference.ak).

use aiken/builtin.{
  append_bytearray, index_bytearray, integer_to_bytearray, sha2_256,
  slice_bytearray,
}

const len1 = 64

const len = 67

const height = 10

// u16str domain tags (RFC 8554 section 7.1)
const d_pblc = #"8080"

const d_mesg = #"8181"

const d_leaf = #"8282"

const d_intr = #"8383"

/// Verify an LMS_SHA256_M32_H10 / LMOTS_SHA256_N32_W4 signature against
/// the key identifier `ident` (16 B) and Merkle root `root` (T[1], 32 B).
/// `msg` is the signed message (any length), `c` the 32-B randomizer,
/// `y` the 67 x 32 B chain starts, `path` the h x 32 B auth path.
pub fn verify(
  msg: ByteArray,
  q: Int,
  c: ByteArray,
  y: ByteArray,
  path: ByteArray,
  ident: ByteArray,
  root: ByteArray,
) -> Bool {
  and {
    q >= 0,
    q < 1024,
    // I || u32str(q) prefixes Q, every chain step, and Kc: build it once
    {
      let iq = append_bytearray(ident, integer_to_bytearray(True, 4, q))
      let digest =
        sha2_256(
          append_bytearray(iq, append_bytearray(d_mesg, append_bytearray(c, msg))),
        )
      let csum = 960 - digit_sum(digest, 0)
      let kc =
        sha2_256(
          append_bytearray(iq, append_bytearray(d_pblc, ots_z(digest, y, csum, 0, iq))),
        )
      let node_num = 1024 + q
      let leaf =
        sha2_256(
          append_bytearray(
            ident,
            append_bytearray(
              integer_to_bytearray(True, 4, node_num),
              append_bytearray(d_leaf, kc),
            ),
          ),
        )
      tree_walk(leaf, node_num, path, 0, ident) == root
    },
  }
}

// ---- LM-OTS: finish the 67 chains from the message digits ----

fn ots_z(
  digest: ByteArray,
  y: ByteArray,
  csum: Int,
  i: Int,
  iq: ByteArray,
) -> ByteArray {
  if i == len {
    #""
  } else {
    let d = digit(digest, csum, i)
    let start = slice_bytearray(i * 32, 32, y)
    // I || u32(q) || u16(i) is fixed for all steps of chain i
    let chain_pre = append_bytearray(iq, integer_to_bytearray(True, 2, i))
    append_bytearray(
      chain(start, chain_pre, d),
      ots_z(digest, y, csum, i + 1, iq),
    )
  }
}

/// One chain step: x -> H(chain_pre || u8str(j) || x). Unkeyed, unmasked —
/// the position binding is the tweak itself.
fn chain(x: ByteArray, chain_pre: ByteArray, from: Int) -> ByteArray {
  if from == 15 {
    x
  } else {
    chain(
      sha2_256(
        append_bytearray(
          chain_pre,
          append_bytearray(integer_to_bytearray(True, 1, from), x),
        ),
      ),
      chain_pre,
      from + 1,
    )
  }
}

// ---- main tree authentication walk (RFC 8554 Algorithm 6a) ----

fn tree_walk(
  node: ByteArray,
  node_num: Int,
  path: ByteArray,
  k: Int,
  ident: ByteArray,
) -> ByteArray {
  if k == height {
    node
  } else {
    let sib = slice_bytearray(k * 32, 32, path)
    let half = node_num / 2
    let children =
      if node_num % 2 == 0 {
        append_bytearray(node, sib)
      } else {
        append_bytearray(sib, node)
      }
    let parent =
      sha2_256(
        append_bytearray(
          ident,
          append_bytearray(
            integer_to_bytearray(True, 4, half),
            append_bytearray(d_intr, children),
          ),
        ),
      )
    tree_walk(parent, half, path, k + 1, ident)
  }
}

// ---- base-16 digits of Q || cksm (identical stream to wots.ak: RFC 8554's
// ---- u16str(sum(15-coef) << 4) encoding yields the same 3 checksum nibbles)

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
  if j == 32 {
    0
  } else {
    let b = index_bytearray(msg, j)
    b / 16 + b % 16 + digit_sum(msg, j + 1)
  }
}
