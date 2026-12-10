//// RFC 8554 §4 standalone LM-OTS verification (LMOTS_SHA256_N32_W4:
//// n = 32, w = 4, p = 67) — Algorithm 4a: recompute the public-key
//// candidate Kc from the signature and compare with K.
////
//// The LMS-family analogue of wots_rfc.ak, with two structural
//// advantages for bare-OTS vault use:
////   - RFC 8554 defines LM-OTS as a COMPLETE scheme (keygen/sign/verify,
////     its own public key K) — unlike WOTS+, which RFC 8391 specifies
////     only as an XMSS component with no standalone verify. NIST-level
////     approval (SP 800-208) still covers it only inside LMS/HSS.
////   - the message randomizer C is part of the OTS itself
////     (Q = H(I || u32(q) || D_MESG || C || msg)), so collision
////     resistance stays out of the trust base even standalone.
//// Chains are tweaked but unkeyed/unmasked (1 hash per step): the
//// multi-target defenses of lms.ak at a third of wots_rfc.ak's hashes.
////
////   Q      = H(I || u32(q) || D_MESG || C || msg)   (C = randomizer)
////   digits = 64 nibbles of Q + 3 checksum nibbles (== RFC 8391 w=16)
////   z[i]   = finish chain i:  tmp -> H(I || u32(q) || u16(i) || u8(j) || tmp)
////   valid  iff  H(I || u32(q) || D_PBLC || z[0] || ... || z[66]) == K
////
//// Signature = C (32 B) || y (67 x 32 = 2,144 B) = 2,176 B (+ 4-B type
//// code on the RFC wire). Public key = I (16 B), q, K (32 B). For a
//// standalone key, q is a fixed label (0 by convention); it exists so
//// that LMS leaves stay domain-separated — kept as a parameter here.
//// Conformance: computes the K uniquely determined by the RFC 8554
//// Appendix F Test Case 2 vector (see vectors_lms_reference.ak).

use aiken/builtin.{
  append_bytearray, index_bytearray, integer_to_bytearray, sha2_256,
  slice_bytearray,
}

const len1 = 64

const len = 67

// u16str domain tags (RFC 8554 section 7.1)
const d_pblc = #"8080"

const d_mesg = #"8181"

/// Verify an LMOTS_SHA256_N32_W4 signature (randomizer `c`, chain starts
/// `y`) over `msg` against public key `k_pub` under identifier `ident`
/// (16 B) and key label `q`.
pub fn verify(
  msg: ByteArray,
  q: Int,
  c: ByteArray,
  y: ByteArray,
  ident: ByteArray,
  k_pub: ByteArray,
) -> Bool {
  // I || u32str(q) prefixes Q, every chain step, and Kc: build it once
  let iq = append_bytearray(ident, integer_to_bytearray(True, 4, q))
  let digest =
    sha2_256(
      append_bytearray(iq, append_bytearray(d_mesg, append_bytearray(c, msg))),
    )
  let csum = 960 - digit_sum(digest, 0)
  sha2_256(
    append_bytearray(iq, append_bytearray(d_pblc, ots_z(digest, y, csum, 0, iq))),
  ) == k_pub
}

// ---- finish the 67 chains from the message digits ----

fn ots_z(
  digest: ByteArray,
  y: ByteArray,
  csum: Int,
  i: Int,
  iq: ByteArray,
) -> ByteArray {
  if i == len {
    #""
  } else {
    let d = digit(digest, csum, i)
    let start = slice_bytearray(i * 32, 32, y)
    // I || u32(q) || u16(i) is fixed for all steps of chain i
    let chain_pre = append_bytearray(iq, integer_to_bytearray(True, 2, i))
    append_bytearray(
      chain(start, chain_pre, d),
      ots_z(digest, y, csum, i + 1, iq),
    )
  }
}

/// One chain step: x -> H(chain_pre || u8str(j) || x). Unkeyed, unmasked —
/// the position binding is the tweak itself.
fn chain(x: ByteArray, chain_pre: ByteArray, from: Int) -> ByteArray {
  if from == 15 {
    x
  } else {
    chain(
      sha2_256(
        append_bytearray(
          chain_pre,
          append_bytearray(integer_to_bytearray(True, 1, from), x),
        ),
      ),
      chain_pre,
      from + 1,
    )
  }
}

// ---- base-16 digits of Q || cksm (identical stream to wots.ak) ----

fn digit(msg: ByteArray, csum: Int, i: Int) -> Int {
  if i < len1 {
    nibble(msg, i)
  } else if i == len1 {
    csum / 256
  } else if i == len1 + 1 {
    csum / 16 % 16
  } else {
    csum % 16
  }
}

fn nibble(msg: ByteArray, i: Int) -> Int {
  if i % 2 == 0 {
    index_bytearray(msg, i / 2) / 16
  } else {
    index_bytearray(msg, i / 2) % 16
  }
}

fn digit_sum(msg: ByteArray, j: Int) -> Int {
  if j == 32 {
    0
  } else {
    let b = index_bytearray(msg, j)
    b / 16 + b % 16 + digit_sum(msg, j + 1)
  }
}
