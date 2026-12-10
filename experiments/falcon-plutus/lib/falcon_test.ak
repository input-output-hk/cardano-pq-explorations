//// Cost-measurement tests for Falcon-512 verification. Unlike the
//// hash-based schemes, cost is nearly input-independent: the bit-stream
//// decode, hash-to-point, one big multiply, and the norm loop are all
//// fixed-shape; the only variance is hash-to-point rejections (~±2 blake2b
//// calls) and unary run lengths, which the fixed 625-B body bounds.

use aiken/builtin.{append_bytearray, slice_bytearray}
use falcon
use vectors_falcon as v

/// Valid signature, 32-B (tx-id-shaped) message.
test falcon_verify_valid() {
  falcon.verify(v.msg, v.sig, v.pk)
}

/// Valid signature over a 102-B message (msg length only affects the
/// one seed hash).
test falcon_verify_valid_long_msg() {
  falcon.verify(v.msg_long, v.sig_long, v.pk_long)
}

/// Valid signature containing |s2| coefficients >= 1024, whose unary runs
/// spill past the decoder's first 8-bit lookahead (the continuation path
/// honest signatures never take).
test falcon_verify_valid_big_coeff() {
  falcon.verify(v.msg, v.sig_bigcoeff, v.pk_bigcoeff)
}

/// A 16-zero unary run (|coeff| > 2047) must fail, as in the reference.
test falcon_rejects_unary_overflow() {
  !falcon.verify(v.msg, v.sig_unary_overflow, v.pk)
}

/// Equation holds but ||(s1, s2)||^2 > beta^2: the norm check must reject.
test falcon_rejects_big_norm() {
  !falcon.verify(v.msg, v.sig_bignorm, v.pk_bignorm)
}

/// One flipped bit in the compressed s2 body must fail.
test falcon_rejects_tampered_sig() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 41, v.sig),
      append_bytearray(#"40", slice_bytearray(42, 624, v.sig)),
    )
  !falcon.verify(v.msg, tampered, v.pk)
}

/// A different message under the same signature must fail.
test falcon_rejects_wrong_msg() {
  !falcon.verify(v.msg_long, v.sig, v.pk)
}

/// The right signature against the wrong public key must fail.
test falcon_rejects_wrong_pk() {
  !falcon.verify(v.msg, v.sig, v.pk_long)
}

/// Same s2 values with a "minus zero" encoding (sign bit set on a zero
/// coefficient) must fail: non-canonical, as in the reference decoder.
test falcon_rejects_minus_zero() {
  !falcon.verify(v.msg, v.sig_minus_zero, v.pk)
}

/// A non-zero byte in the signature padding must fail.
test falcon_rejects_nonzero_padding() {
  let poked = append_bytearray(slice_bytearray(0, 665, v.sig), #"01")
  !falcon.verify(v.msg, poked, v.pk)
}

/// A wrong signature header byte (0x3a: Falcon-1024) must fail.
test falcon_rejects_bad_header() {
  let bad = append_bytearray(#"3a", slice_bytearray(1, 665, v.sig))
  !falcon.verify(v.msg, bad, v.pk)
}
