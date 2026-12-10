//// Conformance suite: (pk, msg, sig) triples produced by the OFFICIAL
//// xmss-reference C implementation, across leaf indices (even/odd branch
//// coverage at low and high bits) and message lengths (0-333 B). Passing
//// means the verify path is byte-conformant to RFC 8391.

use aiken/builtin.{append_bytearray, slice_bytearray}
use xmss/rfc as xmss_rfc
use xmss/vectors_reference as v

test xmss_rfc_reference_idx_1() {
  xmss_rfc.verify(v.msg_1, v.idx_1, v.r_1, v.sig_1, v.auth_1, v.root, v.seed)
}

test xmss_rfc_reference_idx_2() {
  xmss_rfc.verify(v.msg_2, v.idx_2, v.r_2, v.sig_2, v.auth_2, v.root, v.seed)
}

test xmss_rfc_reference_idx_250() {
  xmss_rfc.verify(
    v.msg_250,
    v.idx_250,
    v.r_250,
    v.sig_250,
    v.auth_250,
    v.root,
    v.seed,
  )
}

test xmss_rfc_reference_idx_511() {
  xmss_rfc.verify(
    v.msg_511,
    v.idx_511,
    v.r_511,
    v.sig_511,
    v.auth_511,
    v.root,
    v.seed,
  )
}

test xmss_rfc_reference_idx_520() {
  xmss_rfc.verify(
    v.msg_520,
    v.idx_520,
    v.r_520,
    v.sig_520,
    v.auth_520,
    v.root,
    v.seed,
  )
}

/// A reference signature with one flipped byte must be rejected.
test xmss_rfc_rejects_tampered_reference_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.sig_511))
  !xmss_rfc.verify(
    v.msg_511,
    v.idx_511,
    v.r_511,
    tampered,
    v.auth_511,
    v.root,
    v.seed,
  )
}
