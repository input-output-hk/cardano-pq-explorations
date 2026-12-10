//// Cost-measurement tests for the RFC 8391-structured / blake2b_256
//// verifier — isolates the structural cost (keys/masks/L-tree/H_msg)
//// from the sha2-vs-blake2b cost-model gap.

use aiken/builtin.{append_bytearray, slice_bytearray}
use xmss/rfc_blake as xmss_rfc_blake
use xmss/vectors_rfc_blake as v

/// The headline number: RFC structure over blake2b (typical digest).
test xmss_rfc_blake_verify_valid() {
  xmss_rfc_blake.verify(v.msg, v.idx, v.r, v.sig, v.auth, v.pk_root, v.seed)
}

/// A signature with one flipped byte must fail.
test xmss_rfc_blake_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.sig))
  !xmss_rfc_blake.verify(v.msg, v.idx, v.r, tampered, v.auth, v.pk_root, v.seed)
}

/// A wrong root must fail.
test xmss_rfc_blake_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 31, v.pk_root))
  !xmss_rfc_blake.verify(v.msg, v.idx, v.r, v.sig, v.auth, other_root, v.seed)
}
