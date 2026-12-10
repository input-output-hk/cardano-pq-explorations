//// Cost-measurement tests for the SLH-DSA-128s-shaped verifier.
//// Verify cost varies with the WOTS digits of internal roots (not
//// craftable by the verifier's counterparty beyond grinding R), so the
//// vector measures a typical case; the analytic ceiling is ~1.9x the
//// chain-walk portion (all digits 0 at every layer).

use aiken/builtin.{append_bytearray, slice_bytearray}
use slhdsa/simplified as slhdsa
use slhdsa/vectors_simplified as v

/// The headline number: one full SLH-DSA-128s-shaped verification.
test slhdsa_verify_valid() {
  slhdsa.verify(v.msg, v.sig, v.pk_root)
}

/// A signature with one flipped byte must fail.
test slhdsa_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 7855, v.sig))
  !slhdsa.verify(v.msg, tampered, v.pk_root)
}

/// A different message must fail against the same signature.
test slhdsa_rejects_wrong_msg() {
  let other_msg = append_bytearray(#"ff", slice_bytearray(1, 31, v.msg))
  !slhdsa.verify(other_msg, v.sig, v.pk_root)
}

/// A wrong public root must fail.
test slhdsa_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 15, v.pk_root))
  !slhdsa.verify(v.msg, v.sig, other_root)
}
