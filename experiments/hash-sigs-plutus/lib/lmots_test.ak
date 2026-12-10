//// Cost-measurement tests for the standalone LM-OTS verifier — the
//// LMS-family analogue of wots_rfc.ak: RFC-specified as a complete
//// scheme, tweaked but unkeyed/unmasked chains (1 hash per step vs 3).

use aiken/builtin.{append_bytearray, slice_bytearray}
use lmots
use vectors_lmots as v
use vectors_lms_reference as r

/// The headline number: one full LM-OTS verification (typical digest).
test lmots_verify_valid() {
  lmots.verify(v.msg, v.q, v.c, v.y, v.ident, v.k_pub)
}

/// A signature with one flipped byte must fail.
test lmots_rejects_tampered_y() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.y))
  !lmots.verify(v.msg, v.q, v.c, tampered, v.ident, v.k_pub)
}

/// A wrong public key must fail.
test lmots_rejects_wrong_k() {
  let other_k = append_bytearray(#"00", slice_bytearray(1, 31, v.k_pub))
  !lmots.verify(v.msg, v.q, v.c, v.y, v.ident, other_k)
}

/// The randomizer is part of the signed hash: a swapped C must fail.
test lmots_rejects_wrong_c() {
  !lmots.verify(v.msg, v.q, v.c_hi, v.y, v.ident, v.k_pub)
}

/// High-chain-step vector (ground randomizer) — anchors the cost fit.
test lmots_verify_high_steps() {
  lmots.verify(v.msg, v.q, v.c_hi, v.y_hi, v.ident, v.k_pub)
}

/// Conformance anchor: the LM-OTS component of the RFC 8554 Appendix F
/// Test Case 2 vector (leaf q=3), against the K uniquely determined by
/// that vector's tree walk. If this passes, the Kc computation is
/// byte-conformant to RFC 8554 Algorithm 4a.
test lmots_accepts_reference_vector() {
  lmots.verify(r.msg, r.q, r.c, r.y, r.ident, r.k_pub)
}
