//// SIMPLIFIED XMSS-style signature verification over blake2b-256, using
//// only Plutus builtins. Same base_w digit/checksum encoding and
//// chain/Merkle-walk logic as RFC 8391, but not RFC XMSS. Differences:
//// unkeyed thash (plain prefix domain separation), flat leaf hash instead
//// of the L-tree, no message randomizer — so its hash values, keys, and
//// signatures are incompatible with the RFC. For the byte-conformant
//// version and the measured cost of full fidelity, see xmss/rfc.ak.
//// Structure:
////
////   WOTS+ layer: see wots/simplified.ak (n = 32 B, w = 16, 67 chains) — reused here.
////   Leaf i    = blake2b_256(0x01 || wots_pk_0 || ... || wots_pk_66)
////   Node      = blake2b_256(0x02 || left || right)
////   pk (root) = 32 B Merkle root over 2^h leaves,  h = 10
////
////   signature = (idx, wots_sig [2,144 B], auth_path [h x 32 = 320 B])
////   verify    = finish the WOTS+ chains from the message digits, hash the
////               67 chain-ends into leaf idx, walk the auth path to the
////               root, compare with pk.
////
//// Self-contained vault use: our validator is the only verifier, so RFC
//// byte-level conformance is not a goal — computational equivalence of the
//// security-relevant structure is.

use aiken/builtin.{append_bytearray, blake2b_256, slice_bytearray}
use wots/simplified as wots

/// Tree height: 2^10 = 1,024 one-time keys per XMSS public key.
pub const height = 10

/// Verify an XMSS signature against the 32-byte Merkle root `pk_root`.
/// `msg` is a 32-byte digest; `sig` is 2,144 B; `auth` is 320 B.
pub fn verify(
  msg: ByteArray,
  idx: Int,
  sig: ByteArray,
  auth: ByteArray,
  pk_root: ByteArray,
) -> Bool {
  and {
    idx >= 0,
    idx < 1024,
    {
      let csum = 960 - wots.digit_sum(msg, 0)
      let leaf =
        blake2b_256(append_bytearray(#"01", wots.pk_leaves(msg, sig, csum, 0)))
      merkle_walk(leaf, idx, auth, 0) == pk_root
    },
  }
}

/// Walk the authentication path from a leaf to the root.
fn merkle_walk(node: ByteArray, idx: Int, auth: ByteArray, j: Int) -> ByteArray {
  if j == height {
    node
  } else {
    let sib = slice_bytearray(j * 32, 32, auth)
    let parent =
      if idx % 2 == 0 {
        blake2b_256(append_bytearray(#"02", append_bytearray(node, sib)))
      } else {
        blake2b_256(append_bytearray(#"02", append_bytearray(sib, node)))
      }
    merkle_walk(parent, idx / 2, auth, j + 1)
  }
}
