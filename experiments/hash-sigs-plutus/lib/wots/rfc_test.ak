//// Cost-measurement tests for RFC 8391-faithful standalone WOTS+.
//// The verifier signs a digest directly, so the true all-zero-digit
//// worst case (990 chain steps) is measured, not fitted.

use aiken/builtin.{append_bytearray, slice_bytearray}
use wots/rfc as wots_rfc
use wots/vectors_rfc as v

/// Average-case verification (arbitrary digest).
test wots_rfc_verify_valid() {
  wots_rfc.verify(v.msg, v.sig, v.pk_commit, v.seed)
}

/// True worst-case verification cost (crafted all-zero digest, 990 steps).
test wots_rfc_verify_worst_case() {
  wots_rfc.verify(v.msg_worst, v.sig_worst, v.pk_commit_worst, v.seed)
}

/// A signature with one flipped byte must fail.
test wots_rfc_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.sig))
  !wots_rfc.verify(v.msg, tampered, v.pk_commit, v.seed)
}

/// A wrong pk commitment must fail.
test wots_rfc_rejects_wrong_pk() {
  let other_pk = append_bytearray(#"00", slice_bytearray(1, 31, v.pk_commit))
  !wots_rfc.verify(v.msg, v.sig, other_pk, v.seed)
}
