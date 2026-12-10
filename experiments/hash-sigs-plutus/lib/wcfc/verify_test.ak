//// Conformance + cost tests for the KN25 W+C+F+C h24d2 w16 verifier.
//// Vectors are generated (and self-verified) by pq-sphincs's
//// gen_aiken_wcfc; pq-sphincs's SPHINCS+C layer is byte-conformant
//// against the scheme authors' implementation. The first test is the
//// headline cost measurement.

use aiken/builtin.{append_bytearray, slice_bytearray}
use wcfc/vectors as v
use wcfc/verify as wcfc

/// The headline number: one full W+C+F+C verification (32-B message,
/// the shape of a tx id).
test wcfc_verify_valid() {
  wcfc.verify(v.msg, v.sig, v.pk_seed, v.pk_root)
}

/// Second independent keypair/message vector.
test wcfc_verify_valid_2() {
  wcfc.verify(v.msg2, v.sig2, v.pk_seed2, v.pk_root2)
}

/// A flipped byte in R must fail (R feeds H_msg, so the FORS indices and
/// the zero-bits check both move).
test wcfc_rejects_tampered_r() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 3339, v.sig))
  !wcfc.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A zeroed FORS+C counter is the reject marker and must fail.
test wcfc_rejects_zero_fors_counter() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 16, v.sig),
      append_bytearray(#"00000000", slice_bytearray(20, 3320, v.sig)),
    )
  !wcfc.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A flipped byte in a FORS secret must fail.
test wcfc_rejects_tampered_fors_secret() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 20, v.sig),
      append_bytearray(#"00", slice_bytearray(21, 3319, v.sig)),
    )
  !wcfc.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A flipped byte in the layer-1 WOTS+C region must fail.
test wcfc_rejects_tampered_wots() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 2632, v.sig),
      append_bytearray(#"00", slice_bytearray(2633, 707, v.sig)),
    )
  !wcfc.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A zeroed WOTS+C counter is the reject marker and must fail.
test wcfc_rejects_zero_wots_counter() {
  let tampered = append_bytearray(slice_bytearray(0, 3336, v.sig), #"00000000")
  !wcfc.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A truncated signature must fail (length check).
test wcfc_rejects_short_sig() {
  !wcfc.verify(v.msg, slice_bytearray(0, 3339, v.sig), v.pk_seed, v.pk_root)
}

/// A different message must fail against the same signature.
test wcfc_rejects_wrong_msg() {
  let other_msg = append_bytearray(#"ff", slice_bytearray(1, 31, v.msg))
  !wcfc.verify(other_msg, v.sig, v.pk_seed, v.pk_root)
}

/// A wrong public root must fail.
test wcfc_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 15, v.pk_root))
  !wcfc.verify(v.msg, v.sig, v.pk_seed, other_root)
}

/// Signatures must not be cross-valid between keypairs.
test wcfc_rejects_cross_key() {
  !wcfc.verify(v.msg, v.sig, v.pk_seed2, v.pk_root2)
}
