//// ML-DSA-44 (FIPS 204) signature verification, structure-faithful with
//// the SHAKE-forced deviations of this workstream (see gen_vectors.py):
//// every SHAKE-128/256 use becomes a blake2b-256 counter XOF (Plutus V3
//// has no SHAKE builtin), tr/mu are 32 B instead of 64, ExpandA chunks
//// are 3-B big-endian masked to 23 bits (10 per block), and ExpandA's
//// output is used directly as the ring-domain matrix A — no NTT exists
//// anywhere in this verifier. Everything else is FIPS 204's, bit-exact:
//// pk = rho || SimpleBitPack(t1, 10) (1,312 B); sig = c_tilde(32 B) ||
//// BitPack(z, 18 b)(2,304 B) || HintBitPack(h)(84 B); the z range check
//// (reject ||z||inf >= gamma1 - beta), hint canonicality (counts
//// monotone <= omega, positions strictly increasing, zero padding),
//// SampleInBall's swap chain, Decompose/UseHint with the q-1 wrap, and
//// the accept condition c_tilde == H(mu || w1Encode(UseHint(h, w'))),
//// w' = A*z - c*t1*2^d.
////
//// Ring arithmetic is Kronecker substitution as in falcon-plutus, one
//// size up: polynomials pack into 2,048-B integers at 64-bit slot
//// spacing (values < q < 2^23; a 4-term A*z dot product plus the c*t1
//// term keeps every convolution slot < 5*256*q^2 < 2^57, so slots never
//// carry), and each of the four w' polynomials costs FIVE
//// multiply_integer calls plus integer additions — the dot product is
//// summed as plain integers before a single 4,096-B extraction.
////
//// verify() expands A from rho on-chain (16 RejNTTPoly-shaped samplings
//// (~410 blake2b blocks) — the dominant cost); verify_precomp() takes A
//// in slot form (32,768 B) as trusted input, the shape a deployment
//// would use by committing blake2b(A) next to the pk at vault creation.

use aiken/builtin.{
  append_bytearray, blake2b_256, bytearray_to_integer, index_bytearray,
  integer_to_bytearray, length_of_bytearray, slice_bytearray,
}

const q = 8380417

/// 2^64: one Kronecker slot
const slot = 18446744073709551616

/// q * 2^35 > 2^57: added before a mod q to keep operands nonnegative
const kqbig = 287948935534739456

/// gamma1 = 2^17
const gamma1 = 131072

/// z coefficients are stored as gamma1 - z; valid iff
/// beta < stored < 2*gamma1 - beta
const z_lo = 78

const z_hi = 262066

/// 2^18: one packed z field
const f18 = 262144

const q_plus_gamma1 = 8511489

/// 2 * gamma2 and gamma2 = (q - 1) / 88
const two_gamma2 = 190464

const gamma2 = 95232

/// hint positions live at sig[2336..2416), counts at sig[2416..2420)
const hint_base = 2336

/// Verify an ML-DSA-44 signature, expanding A from rho on-chain.
/// `pk` is the 1,312-B encoded key, `sig` the 2,420-B signature,
/// `msg` arbitrary bytes. Returns False (never crashes) on bad input.
pub fn verify(msg: ByteArray, sig: ByteArray, pk: ByteArray) -> Bool {
  let rho = slice_bytearray(0, 32, pk)
  core(msg, sig, pk, fn(j, i) { expand_poly(rho, j, i) })
}

/// Same, with the 16 A polynomials precomputed in 64-bit slot form
/// (32,768 B, order A[i][j]) — pure preprocessing of the public key;
/// a vault commits blake2b(ab) next to the pk and the spender supplies
/// the preimage (via reference inputs; it exceeds one tx's redeemer).
pub fn verify_precomp(
  msg: ByteArray,
  sig: ByteArray,
  pk: ByteArray,
  ab: ByteArray,
) -> Bool {
  if length_of_bytearray(ab) != 32768 {
    False
  } else {
    core(
      msg,
      sig,
      pk,
      fn(j, i) {
        bytearray_to_integer(
          True,
          slice_bytearray(( i * 4 + j ) * 2048, 2048, ab),
        )
      },
    )
  }
}

fn core(
  msg: ByteArray,
  sig: ByteArray,
  pk: ByteArray,
  geta: fn(Int, Int) -> Int,
) -> Bool {
  if length_of_bytearray(pk) != 1312 || length_of_bytearray(sig) != 2420 {
    False
  } else {
    when decode_zpoly(sig, 32, 64, #"") is {
      None -> False
      Some(z0) ->
        when decode_zpoly(sig, 608, 64, #"") is {
          None -> False
          Some(z1) ->
            when decode_zpoly(sig, 1184, 64, #"") is {
              None -> False
              Some(z2) ->
                when decode_zpoly(sig, 1760, 64, #"") is {
                  None -> False
                  Some(z3) ->
                    when hint_check(sig) is {
                      None -> False
                      Some((e0, e1, e2, e3)) -> {
                        let zi0 = bytearray_to_integer(True, z0)
                        let zi1 = bytearray_to_integer(True, z1)
                        let zi2 = bytearray_to_integer(True, z2)
                        let zi3 = bytearray_to_integer(True, z3)
                        let mu =
                          blake2b_256(append_bytearray(blake2b_256(pk), msg))
                        let ct = slice_bytearray(0, 32, sig)
                        let negc = sample_negc(ct)
                        let w1b =
                          append_bytearray(
                            append_bytearray(
                              wpoly(
                                wprod(
                                  negc,
                                  t1_int(pk, 0),
                                  geta,
                                  0,
                                  zi0,
                                  zi1,
                                  zi2,
                                  zi3,
                                ),
                                sig,
                                0,
                                0,
                                e0,
                                #"",
                              ),
                              wpoly(
                                wprod(
                                  negc,
                                  t1_int(pk, 1),
                                  geta,
                                  1,
                                  zi0,
                                  zi1,
                                  zi2,
                                  zi3,
                                ),
                                sig,
                                0,
                                e0,
                                e1,
                                #"",
                              ),
                            ),
                            append_bytearray(
                              wpoly(
                                wprod(
                                  negc,
                                  t1_int(pk, 2),
                                  geta,
                                  2,
                                  zi0,
                                  zi1,
                                  zi2,
                                  zi3,
                                ),
                                sig,
                                0,
                                e1,
                                e2,
                                #"",
                              ),
                              wpoly(
                                wprod(
                                  negc,
                                  t1_int(pk, 3),
                                  geta,
                                  3,
                                  zi0,
                                  zi1,
                                  zi2,
                                  zi3,
                                ),
                                sig,
                                0,
                                e2,
                                e3,
                                #"",
                              ),
                            ),
                          )
                        blake2b_256(append_bytearray(mu, w1b)) == ct
                      }
                    }
                }
            }
        }
    }
  }
}

/// w'_i = -c*t1_i*2^d + sum_j A[i][j]*z_j as one big integer of 511
/// 64-bit slots, extracted to a padded 4,096-B bytestring: convolution
/// slot k sits at bytes [8k+8, 8k+16) (slot order is reversed because
/// all polynomials pack MSB-first).
fn wprod(
  negc: Int,
  t1i: Int,
  geta: fn(Int, Int) -> Int,
  i: Int,
  z0: Int,
  z1: Int,
  z2: Int,
  z3: Int,
) -> ByteArray {
  integer_to_bytearray(
    True,
    4096,
    negc * t1i + geta(0, i) * z0 + geta(1, i) * z1 + geta(2, i) * z2 + geta(
      3,
      i,
    ) * z3,
  )
}

/// Decode one z polynomial (576 B at `off`, 64 groups of 9 B = 4
/// coefficients of 18 bits, LSB-first as FIPS packs them) into Kronecker
/// slot form (values z mod q). Rejects ||z||inf >= gamma1 - beta, i.e.
/// stored values outside (beta, 2*gamma1 - beta).
fn decode_zpoly(
  sig: ByteArray,
  off: Int,
  left: Int,
  out: ByteArray,
) -> Option<ByteArray> {
  if left == 0 {
    Some(out)
  } else {
    let g = bytearray_to_integer(False, slice_bytearray(off, 9, sig))
    let s0 = g % f18
    let r0 = g / f18
    let s1 = r0 % f18
    let r1 = r0 / f18
    let s2 = r1 % f18
    let s3 = r1 / f18
    if s0 > z_lo && s0 < z_hi && s1 > z_lo && s1 < z_hi && s2 > z_lo && s2 < z_hi && s3 > z_lo && s3 < z_hi {
      let v0 =
        if s0 <= gamma1 {
          gamma1 - s0
        } else {
          q_plus_gamma1 - s0
        }
      let v1 =
        if s1 <= gamma1 {
          gamma1 - s1
        } else {
          q_plus_gamma1 - s1
        }
      let v2 =
        if s2 <= gamma1 {
          gamma1 - s2
        } else {
          q_plus_gamma1 - s2
        }
      let v3 =
        if s3 <= gamma1 {
          gamma1 - s3
        } else {
          q_plus_gamma1 - s3
        }
      decode_zpoly(
        sig,
        off + 9,
        left - 1,
        append_bytearray(
          out,
          integer_to_bytearray(
            True,
            32,
            ( ( v0 * slot + v1 ) * slot + v2 ) * slot + v3,
          ),
        ),
      )
    } else {
      None
    }
  }
}

/// One t1 polynomial (320 B at 32 + 320i, 64 groups of 5 B = 4
/// coefficients of 10 bits LSB-first) as a slot integer, multiplied by
/// 2^d = 8192 in one shot at the end (slot values stay < 2^23).
fn t1_int(pk: ByteArray, i: Int) -> Int {
  t1_loop(pk, 32 + 320 * i, 64, #"") * 8192
}

fn t1_loop(pk: ByteArray, off: Int, left: Int, out: ByteArray) -> Int {
  if left == 0 {
    bytearray_to_integer(True, out)
  } else {
    let g = bytearray_to_integer(False, slice_bytearray(off, 5, pk))
    let v0 = g % 1024
    let r0 = g / 1024
    let v1 = r0 % 1024
    let r1 = r0 / 1024
    let v2 = r1 % 1024
    let v3 = r1 / 1024
    t1_loop(
      pk,
      off + 5,
      left - 1,
      append_bytearray(
        out,
        integer_to_bytearray(
          True,
          32,
          ( ( v0 * slot + v1 ) * slot + v2 ) * slot + v3,
        ),
      ),
    )
  }
}

/// Hint block validation (FIPS HintBitUnpack reject rules): counts
/// monotone and <= omega, positions strictly increasing within each
/// polynomial's segment, unused position bytes zero. Returns the four
/// segment ends.
fn hint_check(sig: ByteArray) -> Option<(Int, Int, Int, Int)> {
  let e0 = index_bytearray(sig, 2416)
  let e1 = index_bytearray(sig, 2417)
  let e2 = index_bytearray(sig, 2418)
  let e3 = index_bytearray(sig, 2419)
  if e0 <= e1 && e1 <= e2 && e2 <= e3 && e3 <= 80 {
    if seg_ascending(sig, 0, e0, -1) && seg_ascending(sig, e0, e1, -1) && seg_ascending(
      sig,
      e1,
      e2,
      -1,
    ) && seg_ascending(sig, e2, e3, -1) && tail_zero(sig, e3) {
      Some((e0, e1, e2, e3))
    } else {
      None
    }
  } else {
    None
  }
}

fn seg_ascending(sig: ByteArray, t: Int, end: Int, prev: Int) -> Bool {
  if t == end {
    True
  } else {
    let b = index_bytearray(sig, hint_base + t)
    if b > prev {
      seg_ascending(sig, t + 1, end, b)
    } else {
      False
    }
  }
}

fn tail_zero(sig: ByteArray, t: Int) -> Bool {
  if t == 80 {
    True
  } else if index_bytearray(sig, hint_base + t) == 0 {
    tail_zero(sig, t + 1)
  } else {
    False
  }
}

/// SampleInBall (FIPS 204 Alg 29) over the blake2b counter XOF: 8 sign
/// bytes (bits LSB-first), then rejection-sampled swap positions j <= i
/// for i = 217..255. The 256-B working array holds 0x00 / 0x01 / 0xff;
/// the result is packed as -c mod q (0, q-1, 1) in slot form.
fn sample_negc(ct: ByteArray) -> Int {
  let b0 = blake2b_256(append_bytearray(ct, #"00000000"))
  let signs = bytearray_to_integer(False, slice_bytearray(0, 8, b0))
  let c =
    ball_loop(ct, integer_to_bytearray(True, 256, 0), 217, signs, 0, b0, 8)
  pack_negc(c, 0, 0, #"")
}

/// One Fisher-Yates-style step per accepted position byte; the stream
/// continues across blocks (whole bytes only). ctr/block/off track the
/// XOF read position.
fn ball_loop(
  ct: ByteArray,
  c: ByteArray,
  i: Int,
  signs: Int,
  ctr: Int,
  block: ByteArray,
  off: Int,
) -> ByteArray {
  if i == 256 {
    c
  } else if off == 32 {
    let ctr2 = ctr + 1
    ball_loop(
      ct,
      c,
      i,
      signs,
      ctr2,
      blake2b_256(append_bytearray(ct, integer_to_bytearray(True, 4, ctr2))),
      0,
    )
  } else {
    let j = index_bytearray(block, off)
    if j > i {
      ball_loop(ct, c, i, signs, ctr, block, off + 1)
    } else {
      let sgn =
        if signs % 2 == 1 {
          #"ff"
        } else {
          #"01"
        }
      let cj = slice_bytearray(j, 1, c)
      // c[i] = c[j]; c[j] = +-1  (i > j always: i >= 217 > 255 >= j... j <= i;
      // j == i writes the sign at i via the second write)
      let c2 =
        append_bytearray(
          append_bytearray(slice_bytearray(0, i, c), cj),
          slice_bytearray(i + 1, 255 - i, c),
        )
      let c3 =
        append_bytearray(
          append_bytearray(slice_bytearray(0, j, c2), sgn),
          slice_bytearray(j + 1, 255 - j, c2),
        )
      ball_loop(ct, c3, i + 1, signs / 2, ctr, block, off + 1)
    }
  }
}

fn pack_negc(c: ByteArray, k: Int, sa: Int, out: ByteArray) -> Int {
  if k == 256 {
    bytearray_to_integer(True, out)
  } else {
    let b = index_bytearray(c, k)
    let v =
      if b == 0 {
        0
      } else if b == 1 {
        q - 1
      } else {
        1
      }
    let sa2 = sa * slot + v
    if k % 4 == 3 {
      pack_negc(
        c,
        k + 1,
        0,
        append_bytearray(out, integer_to_bytearray(True, 32, sa2)),
      )
    } else {
      pack_negc(c, k + 1, sa2, out)
    }
  }
}

/// RejNTTPoly with the blake2b XOF, returned as a slot integer. Fast
/// path: a block whose 10 chunks are all accepted (P ~ 0.99) is packed
/// straight-line; a rejection (or the final partial block) falls back to
/// the per-chunk loop.
fn expand_poly(rho: ByteArray, s: Int, r: Int) -> Int {
  let seed =
    append_bytearray(
      rho,
      append_bytearray(
        integer_to_bytearray(True, 1, s),
        integer_to_bytearray(True, 1, r),
      ),
    )
  bytearray_to_integer(True, ep_blocks(seed, 0, 0, #""))
}

fn ep_blocks(seed: ByteArray, ctr: Int, cnt: Int, out: ByteArray) -> ByteArray {
  if cnt == 256 {
    out
  } else {
    let b =
      blake2b_256(append_bytearray(seed, integer_to_bytearray(True, 4, ctr)))
    if cnt <= 246 {
      let c0 = bytearray_to_integer(True, slice_bytearray(0, 3, b)) % 8388608
      let c1 = bytearray_to_integer(True, slice_bytearray(3, 3, b)) % 8388608
      let c2 = bytearray_to_integer(True, slice_bytearray(6, 3, b)) % 8388608
      let c3 = bytearray_to_integer(True, slice_bytearray(9, 3, b)) % 8388608
      let c4 = bytearray_to_integer(True, slice_bytearray(12, 3, b)) % 8388608
      let c5 = bytearray_to_integer(True, slice_bytearray(15, 3, b)) % 8388608
      let c6 = bytearray_to_integer(True, slice_bytearray(18, 3, b)) % 8388608
      let c7 = bytearray_to_integer(True, slice_bytearray(21, 3, b)) % 8388608
      let c8 = bytearray_to_integer(True, slice_bytearray(24, 3, b)) % 8388608
      let c9 = bytearray_to_integer(True, slice_bytearray(27, 3, b)) % 8388608
      if c0 < q && c1 < q && c2 < q && c3 < q && c4 < q && c5 < q && c6 < q && c7 < q && c8 < q && c9 < q {
        ep_blocks(
          seed,
          ctr + 1,
          cnt + 10,
          append_bytearray(
            out,
            integer_to_bytearray(
              True,
              80,
              (
                (
                  (
                    (
                      (
                        ( ( ( c0 * slot + c1 ) * slot + c2 ) * slot + c3 ) * slot + c4
                      ) * slot + c5
                    ) * slot + c6
                  ) * slot + c7
                ) * slot + c8
              ) * slot + c9,
            ),
          ),
        )
      } else {
        let (cnt2, out2) = ep_slow(b, 0, cnt, out)
        ep_blocks(seed, ctr + 1, cnt2, out2)
      }
    } else {
      let (cnt2, out2) = ep_slow(b, 0, cnt, out)
      ep_blocks(seed, ctr + 1, cnt2, out2)
    }
  }
}

fn ep_slow(b: ByteArray, off: Int, cnt: Int, out: ByteArray) -> (Int, ByteArray) {
  if off == 30 || cnt == 256 {
    (cnt, out)
  } else {
    let t = bytearray_to_integer(True, slice_bytearray(off, 3, b)) % 8388608
    if t < q {
      ep_slow(
        b,
        off + 3,
        cnt + 1,
        append_bytearray(out, integer_to_bytearray(True, 8, t)),
      )
    } else {
      ep_slow(b, off + 3, cnt, out)
    }
  }
}

/// Extract one w' polynomial from its 4,096-B Kronecker product image,
/// apply UseHint per coefficient (walking this polynomial's sorted hint
/// segment [ptr, he) of the signature), and emit w1Encode bytes (6 bits
/// LSB-first, 4 coefficients per 3-B group; 192 B per polynomial).
/// k is the coefficient index, stepping by 4 per frame.
fn wpoly(
  pb: ByteArray,
  sig: ByteArray,
  k: Int,
  ptr: Int,
  he: Int,
  out: ByteArray,
) -> ByteArray {
  if k == 256 {
    out
  } else {
    let w0 = coeff(pb, k)
    let h0 = ptr < he && index_bytearray(sig, hint_base + ptr) == k
    let p1 =
      if h0 {
        ptr + 1
      } else {
        ptr
      }
    let w1 = coeff(pb, k + 1)
    let h1 = p1 < he && index_bytearray(sig, hint_base + p1) == k + 1
    let p2 =
      if h1 {
        p1 + 1
      } else {
        p1
      }
    let w2 = coeff(pb, k + 2)
    let h2 = p2 < he && index_bytearray(sig, hint_base + p2) == k + 2
    let p3 =
      if h2 {
        p2 + 1
      } else {
        p2
      }
    let w3 = coeff(pb, k + 3)
    let h3 = p3 < he && index_bytearray(sig, hint_base + p3) == k + 3
    let p4 =
      if h3 {
        p3 + 1
      } else {
        p3
      }
    let g =
      use_hint(h0, w0) + 64 * use_hint(h1, w1) + 4096 * use_hint(h2, w2) + 262144 * use_hint(
        h3,
        w3,
      )
    wpoly(
      pb,
      sig,
      k + 4,
      p4,
      he,
      append_bytearray(out, integer_to_bytearray(False, 3, g)),
    )
  }
}

/// Coefficient k of the folded product: slots k and k+256 of the 4,096-B
/// image (slot 511 reads past the end as an empty slice = 0), reduced
/// mod q.
fn coeff(pb: ByteArray, k: Int) -> Int {
  let ck = bytearray_to_integer(True, slice_bytearray(8 * k + 8, 8, pb))
  let cw = bytearray_to_integer(True, slice_bytearray(8 * k + 2056, 8, pb))
  ( ck + kqbig - cw ) % q
}

/// Decompose + UseHint (FIPS 204 §7.4) for gamma2 = (q-1)/88: r1 in
/// [0, 44), with the r - r0 = q - 1 wrap folded into the mod 44 (that
/// case always has r0 <= 0, so it lands in the -1 branch when hinted).
fn use_hint(h: Bool, r: Int) -> Int {
  let r0 = r % two_gamma2
  let r0c =
    if r0 > gamma2 {
      r0 - two_gamma2
    } else {
      r0
    }
  let r1 = ( r - r0c ) / two_gamma2 % 44
  if h {
    if r0c > 0 {
      ( r1 + 1 ) % 44
    } else {
      ( r1 + 43 ) % 44
    }
  } else {
    r1
  }
}
