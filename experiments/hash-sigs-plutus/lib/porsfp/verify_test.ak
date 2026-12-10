//// Conformance + cost tests for the KN25 W+C+P+FP h24d2 w16 verifier.
//// Vectors are generated (and self-verified) by pq-sphincs's
//// gen_aiken_porsfp — the defining implementation of the PORS+FP wire
//// format. The first test is the headline cost measurement.

use aiken/builtin.{append_bytearray, slice_bytearray}
use porsfp/vectors as v
use porsfp/verify as porsfp

/// The headline number: one full W+C+P+FP verification (32-B message,
/// the shape of a tx id).
test porsfp_verify_valid() {
  porsfp.verify(v.msg, v.sig, v.pk_seed, v.pk_root)
}

/// Second independent keypair/message vector.
test porsfp_verify_valid_2() {
  porsfp.verify(v.msg2, v.sig2, v.pk_seed2, v.pk_root2)
}

/// A signature with one flipped byte in R must fail (R feeds the H2
/// stream, so everything downstream moves).
test porsfp_rejects_tampered_r() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 3115, v.sig))
  !porsfp.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A flipped byte in a revealed FTS secret must fail.
test porsfp_rejects_tampered_secret() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 20, v.sig),
      append_bytearray(#"00", slice_bytearray(21, 3095, v.sig)),
    )
  !porsfp.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A flipped byte in the layer-1 WOTS+C region must fail.
test porsfp_rejects_tampered_wots() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 2408, v.sig),
      append_bytearray(#"00", slice_bytearray(2409, 707, v.sig)),
    )
  !porsfp.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A zeroed WOTS+C counter is the reject marker and must fail.
test porsfp_rejects_zero_counter() {
  let tampered = append_bytearray(slice_bytearray(0, 3112, v.sig), #"00000000")
  !porsfp.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// Non-zero bytes in the unused auth padding must fail (format
/// malleability guard).
test porsfp_rejects_dirty_padding() {
  // Slot 96 (the last) is beyond any plausible Octopus set for these
  // vectors; dirty its final byte.
  let tampered =
    append_bytearray(
      slice_bytearray(0, 1699, v.sig),
      append_bytearray(#"01", slice_bytearray(1700, 1416, v.sig)),
    )
  !porsfp.verify(v.msg, tampered, v.pk_seed, v.pk_root)
}

/// A truncated signature must fail (length check).
test porsfp_rejects_short_sig() {
  !porsfp.verify(v.msg, slice_bytearray(0, 3115, v.sig), v.pk_seed, v.pk_root)
}

/// A different message must fail against the same signature.
test porsfp_rejects_wrong_msg() {
  let other_msg = append_bytearray(#"ff", slice_bytearray(1, 31, v.msg))
  !porsfp.verify(other_msg, v.sig, v.pk_seed, v.pk_root)
}

/// A wrong public root must fail.
test porsfp_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 15, v.pk_root))
  !porsfp.verify(v.msg, v.sig, v.pk_seed, other_root)
}

/// Signatures must not be cross-valid between keypairs.
test porsfp_rejects_cross_key() {
  !porsfp.verify(v.msg, v.sig, v.pk_seed2, v.pk_root2)
}
