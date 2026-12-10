//// Conformance + cost tests for the FD24 B-10 / E-2 / E-6 / H-5 / I-12 verifiers.
//// Vectors are generated (and self-verified) by pq-sphincs's
//// gen_aiken_fd24; pq-sphincs's plain SLH-DSA core is KAT-verified
//// against the SPHINCS+ reference implementation. The *_verify_valid
//// tests are the headline cost measurements.

use aiken/builtin.{append_bytearray, slice_bytearray}
use fd24/vectors as v
use fd24/verify as fd24

// ---- B-10 (4,368 B) ----

test b10_verify_valid() {
  fd24.verify_b10(v.b10_msg, v.b10_sig, v.b10_pk_seed, v.b10_pk_root)
}

test b10_verify_valid_2() {
  fd24.verify_b10(v.b10_msg2, v.b10_sig2, v.b10_pk_seed2, v.b10_pk_root2)
}

/// A flipped byte in R must fail (R feeds H_msg).
test b10_rejects_tampered_r() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 4367, v.b10_sig))
  !fd24.verify_b10(v.b10_msg, tampered, v.b10_pk_seed, v.b10_pk_root)
}

/// A flipped byte in the FORS region must fail.
test b10_rejects_tampered_fors() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 20, v.b10_sig),
      append_bytearray(#"00", slice_bytearray(21, 4347, v.b10_sig)),
    )
  !fd24.verify_b10(v.b10_msg, tampered, v.b10_pk_seed, v.b10_pk_root)
}

/// A flipped byte in the last WOTS/auth layer must fail.
test b10_rejects_tampered_wots() {
  let tampered =
    append_bytearray(slice_bytearray(0, 4367, v.b10_sig), #"00")
  !fd24.verify_b10(v.b10_msg, tampered, v.b10_pk_seed, v.b10_pk_root)
}

test b10_rejects_wrong_msg() {
  let other = append_bytearray(#"ff", slice_bytearray(1, 31, v.b10_msg))
  !fd24.verify_b10(other, v.b10_sig, v.b10_pk_seed, v.b10_pk_root)
}

test b10_rejects_wrong_root() {
  let other = append_bytearray(#"00", slice_bytearray(1, 15, v.b10_pk_root))
  !fd24.verify_b10(v.b10_msg, v.b10_sig, v.b10_pk_seed, other)
}

test b10_rejects_short_sig() {
  !fd24.verify_b10(
    v.b10_msg,
    slice_bytearray(0, 4367, v.b10_sig),
    v.b10_pk_seed,
    v.b10_pk_root,
  )
}

test b10_rejects_cross_key() {
  !fd24.verify_b10(v.b10_msg, v.b10_sig, v.b10_pk_seed2, v.b10_pk_root2)
}

// ---- E-2 (4,960 B, w = 32) ----

test e2_verify_valid() {
  fd24.verify_e2(v.e2_msg, v.e2_sig, v.e2_pk_seed, v.e2_pk_root)
}

test e2_verify_valid_2() {
  fd24.verify_e2(v.e2_msg2, v.e2_sig2, v.e2_pk_seed2, v.e2_pk_root2)
}

test e2_rejects_tampered_r() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 4959, v.e2_sig))
  !fd24.verify_e2(v.e2_msg, tampered, v.e2_pk_seed, v.e2_pk_root)
}

test e2_rejects_tampered_fors() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 20, v.e2_sig),
      append_bytearray(#"00", slice_bytearray(21, 4939, v.e2_sig)),
    )
  !fd24.verify_e2(v.e2_msg, tampered, v.e2_pk_seed, v.e2_pk_root)
}

test e2_rejects_tampered_wots() {
  let tampered = append_bytearray(slice_bytearray(0, 4959, v.e2_sig), #"00")
  !fd24.verify_e2(v.e2_msg, tampered, v.e2_pk_seed, v.e2_pk_root)
}

test e2_rejects_wrong_msg() {
  let other = append_bytearray(#"ff", slice_bytearray(1, 31, v.e2_msg))
  !fd24.verify_e2(other, v.e2_sig, v.e2_pk_seed, v.e2_pk_root)
}

test e2_rejects_wrong_root() {
  let other = append_bytearray(#"00", slice_bytearray(1, 15, v.e2_pk_root))
  !fd24.verify_e2(v.e2_msg, v.e2_sig, v.e2_pk_seed, other)
}

test e2_rejects_short_sig() {
  !fd24.verify_e2(
    v.e2_msg,
    slice_bytearray(0, 4959, v.e2_sig),
    v.e2_pk_seed,
    v.e2_pk_root,
  )
}

// ---- E-6 (5,232 B) ----

test e6_verify_valid() {
  fd24.verify_e6(v.e6_msg, v.e6_sig, v.e6_pk_seed, v.e6_pk_root)
}

test e6_verify_valid_2() {
  fd24.verify_e6(v.e6_msg2, v.e6_sig2, v.e6_pk_seed2, v.e6_pk_root2)
}

test e6_rejects_tampered_r() {
  let tampered = append_bytearray(#"00", slice_bytearray(1, 5231, v.e6_sig))
  !fd24.verify_e6(v.e6_msg, tampered, v.e6_pk_seed, v.e6_pk_root)
}

test e6_rejects_tampered_fors() {
  let tampered =
    append_bytearray(
      slice_bytearray(0, 20, v.e6_sig),
      append_bytearray(#"00", slice_bytearray(21, 5211, v.e6_sig)),
    )
  !fd24.verify_e6(v.e6_msg, tampered, v.e6_pk_seed, v.e6_pk_root)
}

test e6_rejects_tampered_wots() {
  let tampered = append_bytearray(slice_bytearray(0, 5231, v.e6_sig), #"00")
  !fd24.verify_e6(v.e6_msg, tampered, v.e6_pk_seed, v.e6_pk_root)
}

test e6_rejects_wrong_msg() {
  let other = append_bytearray(#"ff", slice_bytearray(1, 31, v.e6_msg))
  !fd24.verify_e6(other, v.e6_sig, v.e6_pk_seed, v.e6_pk_root)
}

test e6_rejects_wrong_root() {
  let other = append_bytearray(#"00", slice_bytearray(1, 15, v.e6_pk_root))
  !fd24.verify_e6(v.e6_msg, v.e6_sig, v.e6_pk_seed, other)
}

test e6_rejects_short_sig() {
  !fd24.verify_e6(
    v.e6_msg,
    slice_bytearray(0, 5231, v.e6_sig),
    v.e6_pk_seed,
    v.e6_pk_root,
  )
}

test h5_verify_valid() {
  fd24.verify_h5(v.h5_msg, v.h5_sig, v.h5_pk_seed, v.h5_pk_root)
}

test h5_verify_valid_2() {
  fd24.verify_h5(v.h5_msg2, v.h5_sig2, v.h5_pk_seed2, v.h5_pk_root2)
}

test h5_rejects_wrong_msg() {
  let other = append_bytearray(#"ff", slice_bytearray(1, 31, v.h5_msg))
  !fd24.verify_h5(other, v.h5_sig, v.h5_pk_seed, v.h5_pk_root)
}

test i12_verify_valid() {
  fd24.verify_i12(v.i12_msg, v.i12_sig, v.i12_pk_seed, v.i12_pk_root)
}

test i12_verify_valid_2() {
  fd24.verify_i12(v.i12_msg2, v.i12_sig2, v.i12_pk_seed2, v.i12_pk_root2)
}

test i12_rejects_wrong_msg() {
  let other = append_bytearray(#"ff", slice_bytearray(1, 31, v.i12_msg))
  !fd24.verify_i12(other, v.i12_sig, v.i12_pk_seed, v.i12_pk_root)
}
