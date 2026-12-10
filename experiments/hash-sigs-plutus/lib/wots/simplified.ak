//// WOTS+ (Winternitz) one-time signature verification over blake2b-256,
//// using only Plutus builtins. Parameters: n = 32 B, w = 16.
////
////   len1 = 64 message chains (one per nibble of the 32-B digest)
////   len2 = 3 checksum chains (C = sum(15 - d_i) <= 960 < 16^3)
////   len  = 67 chains total
////
//// WARNING — not a general-purpose signature scheme. WOTS+ has no
//// message-hashing step (RFC 8391 defines it only as an XMSS component;
//// XMSS's H_msg does the hashing one layer up): `msg` is read directly
//// as the base-16 digits to sign. Callers MUST pass a 32-B digest that
//// is already a hash output binding the intent (the vault signs the
//// transaction id), never a raw or attacker-supplied message.
////
//// This is a SIMPLIFIED version of WOTS+ — same digit/checksum encoding
//// and chain-walk logic as RFC 8391, but not RFC WOTS+ (different chain
//// hash => different keys and signatures; see wots/rfc.ak for the
//// RFC-faithful version). Differences from the RFC:
////   - chain hash is plain domain separation, not RFC's keyed/masked thash
////     (the faithful version measurably exceeds the tx cpu budget — see
////     xmss/rfc.ak; the 32-B hash gives ~level-5 margin to compensate):
////       F(chain, step, x) = blake2b_256(chain_byte || step_byte || x)
////   - the public key is hash-committed to 32 B (RFC standalone WOTS+
////     leaves the 67 chain ends uncompressed; inside XMSS they are
////     L-tree'd) so it fits a validator parameter.
////
////   sk_i        = 32 random bytes                         (i = 0..66)
////   pk_i        = F^15(sk_i)   i.e. chain sk_i from step 0 to 15
////   pk_commit   = blake2b_256(pk_0 || ... || pk_66)       (one 2,144-B hash)
////   sig_i       = F^{d_i}(sk_i)      (chain sk_i up to digit d_i)
////   verify      = chain each sig_i the remaining 15 - d_i steps,
////                 starting at step d_i, and check the pk commitment.
////
//// Digits are read hi-nibble first. Witness = sig only (67 x 32 = 2,144 B):
//// unlike Lamport, the verifier recomputes the full pk from the signature —
//// no complementary data needed (the checksum is what makes forging by
//// "advancing chains" impossible: increasing any message digit decreases
//// a checksum digit, which would require reversing a chain).

use aiken/builtin.{
  append_bytearray, blake2b_256, cons_bytearray, index_bytearray,
  slice_bytearray,
}

const len1 = 64

const len = 67

/// Verify a WOTS+ signature against a 32-byte pk commitment.
/// `msg` must be a 32-byte digest; `sig` is 2,144 bytes.
pub fn verify(msg: ByteArray, sig: ByteArray, pk_commit: ByteArray) -> Bool {
  let csum = 960 - digit_sum(msg, 0)
  blake2b_256(pk_leaves(msg, sig, csum, 0)) == pk_commit
}

/// Recompute pk_0 || ... || pk_66 by finishing every chain.
pub fn pk_leaves(msg: ByteArray, sig: ByteArray, csum: Int, i: Int) -> ByteArray {
  if i == len {
    #""
  } else {
    let d = digit(msg, csum, i)
    let start = slice_bytearray(i * 32, 32, sig)
    append_bytearray(chain(start, i, d, 15), pk_leaves(msg, sig, csum, i + 1))
  }
}

/// Walk chain `i` from step `from` to step `to`.
fn chain(x: ByteArray, i: Int, from: Int, to: Int) -> ByteArray {
  if from == to {
    x
  } else {
    chain(
      blake2b_256(cons_bytearray(i, cons_bytearray(from, x))),
      i,
      from + 1,
      to,
    )
  }
}

/// Digit i of the extended message: nibbles of the digest (hi first),
/// then the 3 checksum digits (hi first).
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

pub fn digit_sum(msg: ByteArray, i: Int) -> Int {
  if i == len1 {
    0
  } else {
    nibble(msg, i) + digit_sum(msg, i + 1)
  }
}
