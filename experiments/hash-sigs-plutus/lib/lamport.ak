//// Lamport one-time signature verification over blake2b-256, using only
//// Plutus builtins (no cryptographic primitives beyond the hash function).
////
//// Scheme (n = 256 message bits, 32-byte blocks):
////   sk        = 512 random 32-byte blocks sk[i][b], i in 0..255, b in {0,1}
////   leaf      = L[2i+b] = blake2b_256(sk[i][b])
////   pk_commit = blake2b_256(L[0] || L[1] || ... || L[511])      (one 16 kB hash)
////   sig(msg)  = for each bit i of blake2b_256-digest msg (LSB-first within
////               each byte): reveal r[i] = sk[i][bit_i]
////   witness   = sig (256 x 32 B revealed preimages)
////            || comp (256 x 32 B complementary leaves L[2i + 1-bit_i])
////   verify    = rebuild all 512 leaves (hash each r[i], place it and comp[i]
////               in bit order) and check the commitment matches.

use aiken/builtin.{
  append_bytearray, blake2b_256, index_bytearray, slice_bytearray,
}

/// Verify a Lamport signature against a 32-byte pk commitment.
/// `msg` must be a 32-byte digest; `sig` and `comp` are 8192 bytes each.
pub fn verify(
  msg: ByteArray,
  sig: ByteArray,
  comp: ByteArray,
  pk_commit: ByteArray,
) -> Bool {
  blake2b_256(leaves(msg, sig, comp, 0)) == pk_commit
}

/// Reassemble the 512 pk leaves (16 kB) in index order.
fn leaves(msg: ByteArray, sig: ByteArray, comp: ByteArray, i: Int) -> ByteArray {
  if i == 256 {
    #""
  } else {
    let revealed = blake2b_256(slice_bytearray(i * 32, 32, sig))
    let other = slice_bytearray(i * 32, 32, comp)
    let pair =
      if bit_at(msg, i) == 0 {
        // bit 0 was signed: revealed preimage hashes to L[2i], comp is L[2i+1]
        append_bytearray(revealed, other)
      } else {
        append_bytearray(other, revealed)
      }
    append_bytearray(pair, leaves(msg, sig, comp, i + 1))
  }
}

/// Bit i of a digest, LSB-first within each byte.
fn bit_at(msg: ByteArray, i: Int) -> Int {
  index_bytearray(msg, i / 8) / pow2(i % 8) % 2
}

fn pow2(r: Int) -> Int {
  if r == 0 {
    1
  } else {
    2 * pow2(r - 1)
  }
}
