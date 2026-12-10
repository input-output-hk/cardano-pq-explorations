//// Cost-measurement tests for ML-DSA-44 verification. The headline
//// numbers are the two verify variants: full (ExpandA on-chain) and
//// precomputed-A (A supplied in slot form — pure pk preprocessing).
//// Cost is nearly input-independent: all loops are fixed-shape; the only
//// variance is XOF rejections and the hint count (<= omega).

use aiken/builtin.{append_bytearray, slice_bytearray}
use mldsa
use vectors_mldsa as v

/// Full verification, 32-B (tx-id-shaped) message: ExpandA on-chain.
test mldsa_verify_valid() {
  mldsa.verify(v.msg, v.sig, v.pk)
}

/// Full verification over a 102-B message.
test mldsa_verify_valid_long_msg() {
  mldsa.verify(v.msg_long, v.sig_long, v.pk_long)
}

/// Verification with A precomputed (32,768-B slot form, committed
/// alongside the pk in a real deployment).
test mldsa_verify_precomp_valid() {
  mldsa.verify_precomp(v.msg, v.sig, v.pk, v.a_packed)
}

/// A tampered z byte must fail (equation breaks).
test mldsa_rejects_tampered_sig() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 100, v.sig),
      append_bytearray(#"01", slice_bytearray(101, 2319, v.sig)),
    )
  !mldsa.verify_precomp(v.msg, tampered, v.pk, v.a_packed)
}

/// A different message under the same signature must fail.
test mldsa_rejects_wrong_msg() {
  !mldsa.verify_precomp(v.msg_long, v.sig, v.pk, v.a_packed)
}

/// The right signature against the wrong public key must fail.
test mldsa_rejects_wrong_pk() {
  !mldsa.verify_precomp(v.msg, v.sig, v.pk_long, v.a_packed)
}

/// A z coefficient at gamma1 (||z||inf >= gamma1 - beta) must fail.
test mldsa_rejects_z_out_of_range() {
  !mldsa.verify_precomp(v.msg, v.sig_bad_z, v.pk, v.a_packed)
}

/// A hint count byte over omega must fail.
test mldsa_rejects_hint_count() {
  !mldsa.verify_precomp(v.msg, v.sig_bad_hint_count, v.pk, v.a_packed)
}

/// A non-zero byte in the unused hint-position region must fail.
test mldsa_rejects_hint_padding() {
  !mldsa.verify_precomp(v.msg, v.sig_bad_hint_pad, v.pk, v.a_packed)
}

/// Hint positions out of ascending order must fail.
test mldsa_rejects_hint_order() {
  !mldsa.verify_precomp(v.msg, v.sig_bad_hint_order, v.pk, v.a_packed)
}

/// Truncated inputs must fail cleanly.
test mldsa_rejects_bad_lengths() {
  !mldsa.verify(v.msg, slice_bytearray(0, 2419, v.sig), v.pk) && !mldsa.verify(
    v.msg,
    v.sig,
    slice_bytearray(0, 1311, v.pk),
  )
}
