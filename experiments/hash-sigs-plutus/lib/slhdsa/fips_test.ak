//// Local cost and rejection tests for SLH-DSA-SHA2-128s.
//// The NIST ACVP verification cases run in slhdsa/vectors_reference.ak.

use aiken/builtin.{append_bytearray, integer_to_bytearray, slice_bytearray}
use slhdsa/fips as slhdsa_fips
use slhdsa/vectors_fips as v

/// The headline number: one full SLH-DSA-SHA2-128s verification
/// (pure interface, empty context; 1,815 chain steps).
test slhdsa_fips_verify_valid() {
  slhdsa_fips.verify(v.msg, #"", v.sig, v.pk_seed, v.pk_root)
}

test slhdsa_fips_accepts_255_byte_context() {
  let ctx = integer_to_bytearray(True, 255, 0)
  slhdsa_fips.verify(v.msg, ctx, v.sig_ctx255, v.pk_seed, v.pk_root)
}

test slhdsa_fips_rejects_256_byte_context() {
  let ctx = integer_to_bytearray(True, 256, 0)
  !slhdsa_fips.verify(v.msg, ctx, v.sig_ctx255, v.pk_seed, v.pk_root)
}

/// A signature with one flipped byte must fail.
test slhdsa_fips_rejects_tampered_sig() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 7855, v.sig))
  !slhdsa_fips.verify(v.msg, #"", tampered, v.pk_seed, v.pk_root)
}

/// A truncated signature must fail (length check, FIPS 205 Algorithm 20).
test slhdsa_fips_rejects_short_sig() {
  !slhdsa_fips.verify(
    v.msg,
    #"",
    slice_bytearray(0, 7855, v.sig),
    v.pk_seed,
    v.pk_root,
  )
}

/// A different message must fail against the same signature.
test slhdsa_fips_rejects_wrong_msg() {
  let other_msg = append_bytearray(#"ff", slice_bytearray(1, 31, v.msg))
  !slhdsa_fips.verify(other_msg, #"", v.sig, v.pk_seed, v.pk_root)
}

/// A different context must fail against the same signature.
test slhdsa_fips_rejects_wrong_ctx() {
  !slhdsa_fips.verify(v.msg, #"01", v.sig, v.pk_seed, v.pk_root)
}

/// A wrong public root must fail.
test slhdsa_fips_rejects_wrong_root() {
  let other_root = append_bytearray(#"00", slice_bytearray(1, 15, v.pk_root))
  !slhdsa_fips.verify(v.msg, #"", v.sig, v.pk_seed, other_root)
}
