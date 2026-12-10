//// Cost-measurement tests. `aiken check` prints the mem/cpu execution
//// units consumed by each test — that IS the benchmark (the verify tests
//// contain a single call to lamport.verify and nothing else).

use aiken/builtin.{append_bytearray, slice_bytearray}
use lamport
use vectors_lamport as v

/// The headline number: one full Lamport verification.
test lamport_verify_valid() {
  lamport.verify(v.msg, v.sig, v.comp, v.pk_commit)
}

/// A signature with one flipped byte must fail.
test lamport_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 8191, v.sig))
  !lamport.verify(v.msg, tampered, v.comp, v.pk_commit)
}

/// A different message must fail against the same signature.
test lamport_rejects_wrong_msg() {
  let other_msg = append_bytearray(#"ff", slice_bytearray(1, 31, v.msg))
  !lamport.verify(other_msg, v.sig, v.comp, v.pk_commit)
}

/// A wrong pk commitment must fail.
test lamport_rejects_wrong_pk() {
  let other_pk = append_bytearray(#"00", slice_bytearray(1, 31, v.pk_commit))
  !lamport.verify(v.msg, v.sig, v.comp, other_pk)
}
