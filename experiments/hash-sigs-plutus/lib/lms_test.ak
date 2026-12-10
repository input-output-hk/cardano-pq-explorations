//// Cost-measurement tests for the RFC 8554-faithful LMS verifier —
//// measures what LMS's tweaked-but-unmasked hashing costs relative to
//// xmss_rfc.ak (1 hash per chain step vs 3, no L-tree) while keeping
//// the multi-target defenses the simplified xmss.ak lacks.

use aiken/builtin.{append_bytearray, slice_bytearray}
use lms
use vectors_lms as v
use vectors_lms_reference

/// The headline number: one full RFC-faithful verification (typical digest).
test lms_verify_valid() {
  lms.verify(v.msg, v.q, v.c, v.y, v.path, v.ident, v.root)
}

/// A signature with one flipped byte must fail.
test lms_rejects_tampered_y() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.y))
  !lms.verify(v.msg, v.q, v.c, tampered, v.path, v.ident, v.root)
}

/// The right signature at the wrong leaf number must fail.
test lms_rejects_wrong_q() {
  !lms.verify(v.msg, v.q + 1, v.c, v.y, v.path, v.ident, v.root)
}

/// A wrong root must fail.
test lms_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 31, v.root))
  !lms.verify(v.msg, v.q, v.c, v.y, v.path, v.ident, other_root)
}

/// High-chain-step vector (ground digest) — anchors the cost-vs-steps fit.
test lms_verify_high_steps() {
  lms.verify(v.msg_hi, v.q_hi, v.c_hi, v.y_hi, v.path_hi, v.ident, v.root)
}

/// Conformance anchor: the RFC 8554 Appendix F Test Case 2 level-0 LMS
/// signature (LMS_SHA256_M32_H10 / LMOTS_SHA256_N32_W4) over the
/// serialized level-1 public key. If this passes, the verify path is
/// byte-conformant to RFC 8554, not merely construction-faithful.
test lms_accepts_reference_vector() {
  lms.verify(
    vectors_lms_reference.msg,
    vectors_lms_reference.q,
    vectors_lms_reference.c,
    vectors_lms_reference.y,
    vectors_lms_reference.path,
    vectors_lms_reference.ident,
    vectors_lms_reference.root,
  )
}

/// The reference vector with a tampered auth path must fail.
test lms_rejects_tampered_reference_path() {
  let tampered =
    append_bytearray(
      #"00",
      slice_bytearray(1, 319, vectors_lms_reference.path),
    )
  !lms.verify(
    vectors_lms_reference.msg,
    vectors_lms_reference.q,
    vectors_lms_reference.c,
    vectors_lms_reference.y,
    tampered,
    vectors_lms_reference.ident,
    vectors_lms_reference.root,
  )
}
