//// Falcon-512 signature verification, structure-faithful with ONE
//// deviation: HashToPoint's XOF is a blake2b-256 counter construction
//// instead of SHAKE-256 (Plutus V3 has no SHAKE builtin — the same
//// deviation precedent as xmss_rfc_blake in hash-sigs-plutus). Everything
//// else follows the reference implementation: the 897-B public key
//// (0x09 || modq_encode(h), 14-bit packed, coefficients < q), the 666-B
//// padded signature (0x39 || 40-B salt || comp_encode(s2) Golomb-Rice-
//// style coding; zero padding enforced, minus-zero and unary runs > 15
//// rejected), the spec's 16-bit rejection sampling (accept t < 5q,
//// c_i = t mod q), and the accept condition
//// ||(c - s2*h mod q, s2)||^2 <= floor(beta^2).
////
//// The ring product s2*h mod (x^512 + 1, q) is computed by Kronecker
//// substitution: both polynomials are packed into single big integers at
//// 40-bit slot spacing (slot values < 2^14, so convolution coefficients
//// < 512 * q^2 < 2^37 never carry across slots), multiplied with ONE
//// multiply_integer call, and the 1023 convolution coefficients sliced
//// back out of the 5120-B product bytestring; the negacyclic fold is then
//// (s2*h)_i = c_i - c_{i+512} mod q. This rides the evaluator's native
//// bignum multiplication instead of spending ~262k on-chain multiplies
//// (schoolbook) or ~14k (NTT) plus per-call interpreter overhead.
////
//// Cost shape: on-chain cost here is CEK machine steps (100 mem / 16k
//// cpu each) plus builtin invocations, so the loops are written to
//// minimize both per coefficient: byte-aligned 24-bit windows; one 2-B
//// table lookup (falcon_tab.comp_tab) resolving a coefficient's mod-q
//// value and consumed bits for unary runs <= 2 (~98% of honest
//// coefficients), with a slow-path helper for the rest; power-of-two
//// divisors from 2-B table slices instead of branch chains; two
//// coefficients per decode frame, slot output batched 8 per append; the
//// hash-to-point / norm loop unrolled 8 chunks per frame (hn8), three
//// frames per 32-B XOF block. Script size is the counter-pressure: a
//// fully-unrolled variant with a 4-B-entry table ran ~6% cheaper but
//// compiled to 21 kB — over the 16,384-B maxTxSize, i.e. undeployable.

use aiken/builtin.{
  append_bytearray, blake2b_256, bytearray_to_integer, index_bytearray,
  integer_to_bytearray, length_of_bytearray, slice_bytearray,
}
use falcon_tab

const q = 12289

/// floor(beta^2) for Falcon-512
const beta2 = 34034726

/// hash-to-point rejection bound: floor(2^16 / q) * q = 5q
const kq = 61445

/// (q - 1) / 2: balanced-representative threshold
const half_q = 6144

/// 2^40: one Kronecker slot
const slot = 1099511627776

/// q * 2^30 > 2^37: added before a mod q to keep operands nonnegative
const qbig = 13195213275136

/// leadtab[u] = position of the leading 1 in the 8-bit value u (8 if none)
const leadtab =
  #"08070606050505050404040404040404030303030303030303030303030303030202020202020202020202020202020202020202020202020202020202020202010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"

/// d11[sh] = 2^(13-sh) as 2 B big-endian: divisor aligning a 24-bit
/// window's bits sh..sh+11 to the 11-bit comp_tab key
const d11 = #"20001000080004000200010000800040"

/// dtab[sh] = 2^(8-sh): divisor aligning bits sh..sh+16 to a 16-bit field
const dtab = #"01000080004000200010000800040002"

/// dtab9[sh] = 2^(15-sh): divisor aligning bits sh..sh+9 to a 9-bit field
const dtab9 = #"80004000200010000800040002000100"

/// Verify a Falcon-512 signature.
/// `pk` is the 897-B encoded public key, `sig` the 666-B padded signature,
/// `msg` arbitrary bytes. Returns False (never crashes) on malformed input.
pub fn verify(msg: ByteArray, sig: ByteArray, pk: ByteArray) -> Bool {
  if length_of_bytearray(pk) != 897 || index_bytearray(pk, 0) != 0x9 {
    False
  } else if length_of_bytearray(sig) != 666 || index_bytearray(sig, 0) != 0x39 {
    False
  } else {
    when decode_pk(pk, 1, #"") is {
      None -> False
      Some(hb) -> {
        // 5 zero bytes pad: every 24-bit window read is then in bounds
        // (virtual zero bits can never fake a terminating unary 1)
        let sigp = append_bytearray(sig, #"0000000000")
        when decode_comp(sigp, 328, 256, 0, 0, 0, #"") is {
          None -> False
          Some((s2b, norm_s2, bp)) ->
            if pad_zero(sig, bp) {
              let salt = slice_bytearray(1, 40, sig)
              let seed = blake2b_256(append_bytearray(salt, msg))
              let prod =
                bytearray_to_integer(True, hb) * bytearray_to_integer(True, s2b)
              let pb = integer_to_bytearray(True, 5120, prod)
              hash_norm(seed, 0, pb, norm_s2 * 4096) <= beta2
            } else {
              False
            }
        }
      }
    }
  }
}

/// Decode the 14-bit-packed public key body into Kronecker slot form,
/// rejecting coefficients >= q. 896 B = 64 aligned 14-byte groups of
/// exactly 8 coefficients each — no bit-carry state at all.
fn decode_pk(pk: ByteArray, i: Int, out: ByteArray) -> Option<ByteArray> {
  if i == 897 {
    Some(out)
  } else {
    let g = bytearray_to_integer(True, slice_bytearray(i, 14, pk))
    // 112 bits: v0..v7, 14 bits each
    let v0 = g / 316912650057057350374175801344
    let r0 = g % 316912650057057350374175801344
    let v1 = r0 / 19342813113834066795298816
    let r1 = r0 % 19342813113834066795298816
    let v2 = r1 / 1180591620717411303424
    let r2 = r1 % 1180591620717411303424
    let v3 = r2 / 72057594037927936
    let r3 = r2 % 72057594037927936
    let v4 = r3 / 4398046511104
    let r4 = r3 % 4398046511104
    let v5 = r4 / 268435456
    let r5 = r4 % 268435456
    let v6 = r5 / 16384
    let v7 = r5 % 16384
    if v0 < q && v1 < q && v2 < q && v3 < q && v4 < q && v5 < q && v6 < q && v7 < q {
      decode_pk(
        pk,
        i + 14,
        append_bytearray(
          out,
          integer_to_bytearray(
            True,
            40,
            (
              (
                (
                  ( ( ( v0 * slot + v1 ) * slot + v2 ) * slot + v3 ) * slot + v4
                ) * slot + v5
              ) * slot + v6
            ) * slot + v7,
          ),
        ),
      )
    } else {
      None
    }
  }
}

/// Slow path for one comp_encode coefficient (unary run > 2, or an
/// escaped non-canonical encoding): full field extraction from the 24-bit
/// window `w` at shift `sh`, with a 9-bit continuation window for runs of
/// 8..15 zeros. Returns the same packed entry layout as comp_tab —
/// k * 2^14 | vq — or 0xFFFF to reject (run > 15, i.e. |coeff| > 2047,
/// and "minus zero", as in the reference decoder). No collision: a real
/// 0xFFFF would need k = 3, vq = 16383 >= q.
fn slow_entry(sigp: ByteArray, bp: Int, w: Int, sh: Int) -> Int {
  // field bits sh..sh+16: sign(1) low(7) first-8-unary(8)
  let f =
    w / bytearray_to_integer(True, slice_bytearray(sh + sh, 2, dtab)) % 65536
  let sign = f / 32768
  let r = f % 32768
  let u8 = r % 256
  let k0 = index_bytearray(leadtab, u8)
  let k =
    if k0 < 8 {
      k0
    } else {
      // run continues past the window: bits bp+16.. hold unary 8..16
      let bp2 = bp + 16
      let w2 = bytearray_to_integer(True, slice_bytearray(bp2 / 8, 3, sigp))
      let u9 =
        w2 / bytearray_to_integer(
          True,
          slice_bytearray(2 * ( bp2 % 8 ), 2, dtab9),
        ) % 512
      if u9 >= 2 {
        8 + index_bytearray(leadtab, u9 / 2)
      } else {
        -1
      }
    }
  if k < 0 {
    65535
  } else {
    let m = r / 256 + 128 * k
    let vq =
      if sign == 1 {
        q - m
      } else {
        m
      }
    // vq == q iff sign is set on a zero coefficient ("minus zero")
    if vq == q {
      65535
    } else {
      k * 16384 + vq
    }
  }
}

/// Decode comp_encode(s2) from absolute bit position bp of the padded
/// signature: per coefficient a sign bit, 7 low bits, and a unary high
/// part. One byte-aligned 24-bit window plus one comp_tab lookup resolves
/// a coefficient entirely when the unary run is <= 2; slow_entry covers
/// the rest. Two coefficients per recursion frame; slots batched 8 per
/// append via i4. Returns s2 in Kronecker slot form (values mod q),
/// ||s2||^2, and the final bit position. `left` counts coefficient PAIRS
/// down from 256.
fn decode_comp(
  sigp: ByteArray,
  bp: Int,
  left: Int,
  i4: Int,
  norm: Int,
  sa: Int,
  out: ByteArray,
) -> Option<(ByteArray, Int, Int)> {
  if left == 0 {
    Some((out, norm, bp))
  } else {
    let wa = bytearray_to_integer(True, slice_bytearray(bp / 8, 3, sigp))
    let sha = bp % 8
    let keya =
      wa / bytearray_to_integer(True, slice_bytearray(sha + sha, 2, d11)) % 2048
    let ea0 =
      bytearray_to_integer(
        True,
        slice_bytearray(keya + keya, 2, falcon_tab.comp_tab),
      )
    let ea =
      if ea0 == 65535 {
        slow_entry(sigp, bp, wa, sha)
      } else {
        ea0
      }
    if ea == 65535 {
      None
    } else {
      let vqa = ea % 16384
      let ma =
        if vqa > half_q {
          q - vqa
        } else {
          vqa
        }
      let bpb = bp + 9 + ea / 16384
      let wb = bytearray_to_integer(True, slice_bytearray(bpb / 8, 3, sigp))
      let shb = bpb % 8
      let keyb =
        wb / bytearray_to_integer(True, slice_bytearray(shb + shb, 2, d11)) % 2048
      let eb0 =
        bytearray_to_integer(
          True,
          slice_bytearray(keyb + keyb, 2, falcon_tab.comp_tab),
        )
      let eb =
        if eb0 == 65535 {
          slow_entry(sigp, bpb, wb, shb)
        } else {
          eb0
        }
      if eb == 65535 {
        None
      } else {
        let vqb = eb % 16384
        let mb =
          if vqb > half_q {
            q - vqb
          } else {
            vqb
          }
        let sa2 = ( sa * slot + vqa ) * slot + vqb
        let bp3 = bpb + 9 + eb / 16384
        let n2 = norm + ma * ma + mb * mb
        if i4 == 3 {
          decode_comp(
            sigp,
            bp3,
            left - 1,
            0,
            n2,
            0,
            append_bytearray(out, integer_to_bytearray(True, 40, sa2)),
          )
        } else {
          decode_comp(sigp, bp3, left - 1, i4 + 1, n2, sa2, out)
        }
      }
    }
  }
}

/// All signature bits from absolute bit position bp to the end must be
/// zero — the reference's padded-format rule.
fn pad_zero(sig: ByteArray, bp: Int) -> Bool {
  let sh = bp % 8
  let first = bp / 8
  if sh == 0 {
    bytearray_to_integer(True, slice_bytearray(first, 666 - first, sig)) == 0
  } else {
    index_bytearray(sig, first) % bytearray_to_integer(
      True,
      slice_bytearray(sh + sh, 2, dtab),
    ) == 0 && bytearray_to_integer(
      True,
      slice_bytearray(first + 1, 665 - first, sig),
    ) == 0
  }
}

/// HashToPoint fused with the norm accumulation. 16-bit big-endian
/// chunks are streamed from blake2b(seed || ctr); t < 5q is accepted as
/// c_i = t mod q — the spec's rejection rule. Each 32-B XOF block is
/// processed as two 8-chunk half-blocks (hn8), so a block costs three
/// recursion frames total; the (norm, si) state rides packed as
/// norm * 4096 + si (si = 5 * i <= 2560, norm < 2^35). Returns the final
/// norm accumulator once all 512 coefficients are consumed.
fn hash_norm(seed: ByteArray, ctr: Int, pb: ByteArray, st: Int) -> Int {
  if st % 4096 == 2560 {
    st / 4096
  } else {
    let b =
      blake2b_256(append_bytearray(seed, integer_to_bytearray(True, 4, ctr)))
    hash_norm(seed, ctr + 1, pb, hn8(b, 16, pb, hn8(b, 0, pb, st)))
  }
}

/// Eight hash-to-point chunks at byte offset o of block b: for each
/// accepted chunk the convolution slots i and i+512 are read from the
/// 5120-B Kronecker product (slot k at bytes [5k+5, 5k+10); the reversed
/// order is because both polynomials were packed MSB-first; slot 1023
/// reads past the end as an empty slice = 0), folded negacyclically, and
/// the balanced representative of s1_i = c_i - (s2*h)_i squared into the
/// norm. Chunks arriving after all 512 coefficients are done are skipped.
fn hn8(b: ByteArray, o: Int, pb: ByteArray, st: Int) -> Int {
  let si = st % 4096
  let nrm = st / 4096
  let t0 = bytearray_to_integer(True, slice_bytearray(o, 2, b))
  let c0 = t0 < kq && si < 2560
  let n0 =
    if c0 {
      let ci0 = bytearray_to_integer(True, slice_bytearray(si + 5, 5, pb))
      let cw0 = bytearray_to_integer(True, slice_bytearray(si + 2565, 5, pb))
      let v0 = ( t0 + qbig + cw0 - ci0 ) % q
      nrm + if v0 > half_q {
        ( q - v0 ) * ( q - v0 )
      } else {
        v0 * v0
      }
    } else {
      nrm
    }
  let s0 =
    if c0 {
      si + 5
    } else {
      si
    }

  let t1 = bytearray_to_integer(True, slice_bytearray(o + 2, 2, b))
  let c1 = t1 < kq && s0 < 2560
  let n1 =
    if c1 {
      let ci1 = bytearray_to_integer(True, slice_bytearray(s0 + 5, 5, pb))
      let cw1 = bytearray_to_integer(True, slice_bytearray(s0 + 2565, 5, pb))
      let v1 = ( t1 + qbig + cw1 - ci1 ) % q
      n0 + if v1 > half_q {
        ( q - v1 ) * ( q - v1 )
      } else {
        v1 * v1
      }
    } else {
      n0
    }
  let s1 =
    if c1 {
      s0 + 5
    } else {
      s0
    }

  let t2 = bytearray_to_integer(True, slice_bytearray(o + 4, 2, b))
  let c2 = t2 < kq && s1 < 2560
  let n2 =
    if c2 {
      let ci2 = bytearray_to_integer(True, slice_bytearray(s1 + 5, 5, pb))
      let cw2 = bytearray_to_integer(True, slice_bytearray(s1 + 2565, 5, pb))
      let v2 = ( t2 + qbig + cw2 - ci2 ) % q
      n1 + if v2 > half_q {
        ( q - v2 ) * ( q - v2 )
      } else {
        v2 * v2
      }
    } else {
      n1
    }
  let s2 =
    if c2 {
      s1 + 5
    } else {
      s1
    }

  let t3 = bytearray_to_integer(True, slice_bytearray(o + 6, 2, b))
  let c3 = t3 < kq && s2 < 2560
  let n3 =
    if c3 {
      let ci3 = bytearray_to_integer(True, slice_bytearray(s2 + 5, 5, pb))
      let cw3 = bytearray_to_integer(True, slice_bytearray(s2 + 2565, 5, pb))
      let v3 = ( t3 + qbig + cw3 - ci3 ) % q
      n2 + if v3 > half_q {
        ( q - v3 ) * ( q - v3 )
      } else {
        v3 * v3
      }
    } else {
      n2
    }
  let s3 =
    if c3 {
      s2 + 5
    } else {
      s2
    }

  let t4 = bytearray_to_integer(True, slice_bytearray(o + 8, 2, b))
  let c4 = t4 < kq && s3 < 2560
  let n4 =
    if c4 {
      let ci4 = bytearray_to_integer(True, slice_bytearray(s3 + 5, 5, pb))
      let cw4 = bytearray_to_integer(True, slice_bytearray(s3 + 2565, 5, pb))
      let v4 = ( t4 + qbig + cw4 - ci4 ) % q
      n3 + if v4 > half_q {
        ( q - v4 ) * ( q - v4 )
      } else {
        v4 * v4
      }
    } else {
      n3
    }
  let s4 =
    if c4 {
      s3 + 5
    } else {
      s3
    }

  let t5 = bytearray_to_integer(True, slice_bytearray(o + 10, 2, b))
  let c5 = t5 < kq && s4 < 2560
  let n5 =
    if c5 {
      let ci5 = bytearray_to_integer(True, slice_bytearray(s4 + 5, 5, pb))
      let cw5 = bytearray_to_integer(True, slice_bytearray(s4 + 2565, 5, pb))
      let v5 = ( t5 + qbig + cw5 - ci5 ) % q
      n4 + if v5 > half_q {
        ( q - v5 ) * ( q - v5 )
      } else {
        v5 * v5
      }
    } else {
      n4
    }
  let s5 =
    if c5 {
      s4 + 5
    } else {
      s4
    }

  let t6 = bytearray_to_integer(True, slice_bytearray(o + 12, 2, b))
  let c6 = t6 < kq && s5 < 2560
  let n6 =
    if c6 {
      let ci6 = bytearray_to_integer(True, slice_bytearray(s5 + 5, 5, pb))
      let cw6 = bytearray_to_integer(True, slice_bytearray(s5 + 2565, 5, pb))
      let v6 = ( t6 + qbig + cw6 - ci6 ) % q
      n5 + if v6 > half_q {
        ( q - v6 ) * ( q - v6 )
      } else {
        v6 * v6
      }
    } else {
      n5
    }
  let s6 =
    if c6 {
      s5 + 5
    } else {
      s5
    }

  let t7 = bytearray_to_integer(True, slice_bytearray(o + 14, 2, b))
  let c7 = t7 < kq && s6 < 2560
  let n7 =
    if c7 {
      let ci7 = bytearray_to_integer(True, slice_bytearray(s6 + 5, 5, pb))
      let cw7 = bytearray_to_integer(True, slice_bytearray(s6 + 2565, 5, pb))
      let v7 = ( t7 + qbig + cw7 - ci7 ) % q
      n6 + if v7 > half_q {
        ( q - v7 ) * ( q - v7 )
      } else {
        v7 * v7
      }
    } else {
      n6
    }
  let s7 =
    if c7 {
      s6 + 5
    } else {
      s6
    }
  n7 * 4096 + s7
}
