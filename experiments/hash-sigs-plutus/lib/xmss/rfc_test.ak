//// Cost-measurement tests for the RFC 8391-faithful XMSS verifier —
//// measures the fidelity premium over xmss/simplified.ak (keyed +
//// bitmasked thash: every chain step costs 3 hashes instead of 1, every
//// tree node 4, plus the L-tree).

use aiken/builtin.{append_bytearray, slice_bytearray}
use xmss/rfc as xmss_rfc
use xmss/vectors_reference as ref
use xmss/vectors_rfc as v

/// The headline number: one full RFC-faithful verification (typical digest).
test xmss_rfc_verify_valid() {
  xmss_rfc.verify(v.msg, v.idx, v.r, v.sig, v.auth, v.pk_root, v.seed)
}

/// A signature with one flipped byte must fail.
test xmss_rfc_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.sig))
  !xmss_rfc.verify(v.msg, v.idx, v.r, tampered, v.auth, v.pk_root, v.seed)
}

/// The right signature at the wrong leaf index must fail.
test xmss_rfc_rejects_wrong_idx() {
  !xmss_rfc.verify(v.msg, v.idx + 1, v.r, v.sig, v.auth, v.pk_root, v.seed)
}

/// A wrong root must fail.
test xmss_rfc_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 31, v.pk_root))
  !xmss_rfc.verify(v.msg, v.idx, v.r, v.sig, v.auth, other_root, v.seed)
}

/// High-chain-step vector (ground digest) — anchors the cost-vs-steps fit.
test xmss_rfc_verify_high_steps() {
  xmss_rfc.verify(
    v.msg_hi,
    v.idx_hi,
    v.r_hi,
    v.sig_hi,
    v.auth_hi,
    v.pk_root,
    v.seed,
  )
}

/// Conformance anchor: a (pk, msg, sig) triple produced by the OFFICIAL
/// xmss-reference C implementation (XMSS-SHA2_10_256). If this passes,
/// the verify path is byte-conformant to RFC 8391, not merely
/// construction-faithful.
test xmss_rfc_accepts_reference_vector() {
  xmss_rfc.verify(
    ref.msg,
    ref.idx,
    ref.r,
    ref.sig,
    ref.auth,
    ref.root,
    ref.seed,
  )
}
