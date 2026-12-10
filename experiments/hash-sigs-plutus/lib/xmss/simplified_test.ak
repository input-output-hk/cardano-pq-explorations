//// Cost-measurement tests: `aiken check` prints mem/cpu execution units.

use aiken/builtin.{append_bytearray, slice_bytearray}
use xmss/simplified as xmss
use xmss/vectors_simplified as v

/// Average-case verification (arbitrary digest, leaf 421 of 1,024).
test xmss_verify_valid() {
  xmss.verify(v.msg, v.idx, v.sig, v.auth, v.pk_root)
}

/// Worst-case verification cost (all-zero digits, leaf 1,023).
test xmss_verify_worst_case() {
  xmss.verify(v.msg_worst, v.idx_worst, v.sig_worst, v.auth_worst, v.pk_root)
}

/// A signature with one flipped byte must fail.
test xmss_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.sig))
  !xmss.verify(v.msg, v.idx, tampered, v.auth, v.pk_root)
}

/// The right signature at the wrong leaf index must fail.
test xmss_rejects_wrong_idx() {
  !xmss.verify(v.msg, v.idx + 1, v.sig, v.auth, v.pk_root)
}

/// A tampered auth path must fail.
test xmss_rejects_tampered_auth() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 319, v.auth))
  !xmss.verify(v.msg, v.idx, v.sig, tampered, v.pk_root)
}

/// A wrong root must fail.
test xmss_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 31, v.pk_root))
  !xmss.verify(v.msg, v.idx, v.sig, v.auth, other_root)
}

/// An out-of-range index must fail.
test xmss_rejects_idx_out_of_range() {
  !xmss.verify(v.msg, 1024, v.sig, v.auth, v.pk_root)
}
