//// RFC 8391-faithful WOTS+ verification (n = 32, w = 16, len = 67,
//// SHA-256) — standalone: the keyed + bitmasked chains exactly as the RFC
//// prescribes (KEY/BM via PRF(SEED, ADRS), F over the masked input), with
//// ONE deliberate deviation: the 67 chain ends are hash-committed to a
//// single 32-B value (RFC leaves a standalone WOTS+ pk uncompressed; the
//// commitment is what fits a validator parameter).
////
//// WARNING — not a general-purpose signature scheme. RFC 8391 specifies
//// WOTS+ only as a component of XMSS, so it has NO message-hashing step:
//// `msg` is read directly as the base-16 digits to sign (in XMSS, the
//// randomized hash H_msg(r || root || idx, M) happens one layer up,
//// before the WOTS+ call). This module keeps that contract — callers
//// MUST pass a 32-B digest that is already a hash output binding the
//// intent (the vault signs the transaction id), never a raw or
//// attacker-supplied message, and there is no built-in randomizer to
//// compensate (contrast LM-OTS, RFC-specified as standalone with its
//// own message hash and randomizer C).
////
//// ADRS type 0 with OTS address 0 (single standalone key), chain = i,
//// hash = step. Carries the full optimization set from xmss/rfc.ak —
//// hoisted pad_prf || seed || base24 per chain, constant type head,
//// re-associated concatenation — all byte-identical to the naive RFC
//// byte layout.
////
//// Signature: 2,144 B (sig only). Public key: (pk_commit 32 B, seed 32 B).

use aiken/builtin.{
  append_bytearray, index_bytearray, integer_to_bytearray, sha2_256,
  slice_bytearray, xor_bytearray,
}

const len1 = 64

const len = 67

const pad_f =
  #"0000000000000000000000000000000000000000000000000000000000000000"

const pad_prf =
  #"0000000000000000000000000000000000000000000000000000000000000003"

// layer (4) || tree (8) || type = 0 (4): all zeros for a standalone key
const head_ots = #"00000000000000000000000000000000"

const kam0 = #"00000000"

const kam1 = #"00000001"

/// Verify a WOTS+ signature against (pk_commit, seed).
/// `msg` must be a 32-byte digest; `sig` is 2,144 bytes.
pub fn verify(
  msg: ByteArray,
  sig: ByteArray,
  pk_commit: ByteArray,
  seed: ByteArray,
) -> Bool {
  let prf_pre = append_bytearray(pad_prf, seed)
  let csum = 960 - digit_sum(msg, 0)
  sha2_256(pk_leaves(msg, sig, csum, 0, prf_pre)) == pk_commit
}

/// Recompute pk_0 || ... || pk_66 by finishing every chain.
fn pk_leaves(
  msg: ByteArray,
  sig: ByteArray,
  csum: Int,
  i: Int,
  prf_pre: ByteArray,
) -> ByteArray {
  if i == len {
    #""
  } else {
    let d = digit(msg, csum, i)
    let start = slice_bytearray(i * 32, 32, sig)
    // pad_prf || seed || head || ots=0 || chain=i is fixed for all steps
    let chain_pre =
      append_bytearray(
        prf_pre,
        append_bytearray(
          head_ots,
          append_bytearray(
            integer_to_bytearray(True, 4, 0),
            integer_to_bytearray(True, 4, i),
          ),
        ),
      )
    append_bytearray(
      chain(start, chain_pre, d),
      pk_leaves(msg, sig, csum, i + 1, prf_pre),
    )
  }
}

/// One chain step: KEY = PRF(ADRS kam=0), BM = PRF(ADRS kam=1),
/// x' = F(KEY, x XOR BM).
fn chain(x: ByteArray, chain_pre: ByteArray, from: Int) -> ByteArray {
  if from == 15 {
    x
  } else {
    let pre = append_bytearray(chain_pre, integer_to_bytearray(True, 4, from))
    let key = sha2_256(append_bytearray(pre, kam0))
    let bm = sha2_256(append_bytearray(pre, kam1))
    chain(
      sha2_256(
        append_bytearray(
          pad_f,
          append_bytearray(key, xor_bytearray(False, x, bm)),
        ),
      ),
      chain_pre,
      from + 1,
    )
  }
}

// ---- base-16 digits (identical to wots/simplified.ak / RFC base_w) ----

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
  // iterate bytes, not nibbles: one index_bytearray per byte, both
  // nibbles extracted arithmetically (b / 16 + b % 16)
  if j == 32 {
    0
  } else {
    let b = index_bytearray(msg, j)
    b / 16 + b % 16 + digit_sum(msg, j + 1)
  }
}
