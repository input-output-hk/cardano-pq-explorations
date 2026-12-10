//// Cost-measurement tests: `aiken check` prints mem/cpu execution units.
//// wots_verify_valid = average-case cost; wots_verify_worst_case = the
//// ceiling (all-zero digits -> verifier walks all 15 steps of every
//// message chain).

use aiken/builtin.{append_bytearray, slice_bytearray}
use wots/simplified as wots
use wots/vectors_simplified as v

/// Average-case verification (arbitrary digest).
test wots_verify_valid() {
  wots.verify(v.msg, v.sig, v.pk_commit)
}

/// Worst-case verification cost (crafted all-zero digest).
test wots_verify_worst_case() {
  wots.verify(v.msg_worst, v.sig_worst, v.pk_commit_worst)
}

/// A signature with one flipped byte must fail.
test wots_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 2143, v.sig))
  !wots.verify(v.msg, tampered, v.pk_commit)
}

/// A different message must fail against the same signature.
test wots_rejects_wrong_msg() {
  let other_msg = append_bytearray(#"ff", slice_bytearray(1, 31, v.msg))
  !wots.verify(other_msg, v.sig, v.pk_commit)
}

/// A wrong pk commitment must fail.
test wots_rejects_wrong_pk() {
  let other_pk = append_bytearray(#"00", slice_bytearray(1, 31, v.pk_commit))
  !wots.verify(v.msg, v.sig, other_pk)
}
