# Falcon signatures and LaBRADOR aggregation

Measurements of Falcon-512 and its aggregation through
[LaZer](https://github.com/lazer-crypto/lazer) and
[LaBRADOR](https://github.com/lazer-crypto/labrador), for the
[PQ-LEIOS report](../../reports/PQ-LEIOS.md). The aim is to measure
proof size and verification cost at 500 and 1,000 signers.

The [build instructions](BUILD.md) cover a fresh checkout and list the
required patches and benchmark scripts.

## What the two aggregation scripts prove

Both scripts prove Falcon's algebraic equation and bounds on the sizes
of its hidden vectors. These size bounds are called *norm bounds*.
An auxiliary *lifting quotient* expresses the modular Falcon equation
over integers so LaBRADOR can prove it.

- [`agg_sig.py`](https://github.com/lazer-crypto/lazer/blob/e382e584daabfe6e241503be194ee1f9049b15c4/python/agg_sig/agg_sig.py)
  proves exact bounds on the two signature components, $s_1$ and $s_2$,
  together enforcing the original combined Falcon norm limit:

  $$\lVert s_1 \rVert^2 + \lVert s_2 \rVert^2 \leq B^2,$$

  where $B$ is Falcon's norm bound. Only the lifting quotient has
  a looser bound, which still prevents arithmetic wraparound.
- [`agg_sig_dec_all.py`](https://github.com/lazer-crypto/lazer/blob/e382e584daabfe6e241503be194ee1f9049b15c4/python/agg_sig/agg_sig_dec_all.py)
  splits the signatures and quotient into high and low pieces, then
  proves exact bounds on those pieces. The original combined Falcon
  norm is checked by the Python sampler but **is not enforced by this
  proof statement**. Its faster proof check concerns a different statement.

  Its security as a replacement for standard Falcon verification is
  unestablished: a malicious prover can bypass the sampler's check.
  We have not demonstrated a forgery. Relying on this encoding requires
  enforcing the original norm inside the proof or a separate security
  analysis justifying the relaxed bounds.

## Implementation security caveat

The
[Akita paper](https://eprint.iacr.org/2026/1983)
(LayerZero and a16z, September 2026) audited the
released LaBRADOR and Greyhound implementations and found that they
commit with a truncated-output Ring-SIS map rather than the uniform
Module-SIS matrix the published proofs analyse. No attack is known, but
the 128-bit claim for code built on that implementation rests on an
unanalysed variant until the map or the proof is fixed. LaZer builds on
that released LaBRADOR, so a PoC should check whether the aggregation
code shares the commitment map, pin the implementation revision, and
record which assumption its parameters are certified under. The same
paper names Falcon and ML-DSA aggregation as the next application for
lattice commitments with a fast verifier, so this route is being
actively built by others.

## Current results

Measured on 2026-10-02 on AWS r7i.8xlarge, Intel Xeon Platinum 8488C,
pinned to CPU 2. The build is LaZer `e382e584`, LaBRADOR `18b6814b`
and the local `FIX_LING_SPLIT` patch. The modified driver uses
distinct keys (`SAME_KEY=0`), one shared 32-byte message and a
fresh 40-byte salt per signature, with Falcon's actual hash-to-point.

All times are medians of ten trials. **Total verify** includes hashing,
public-statement construction and the proof check.

| Demo | Signers | Estimated proof | Prove | Hash | Build statement | Check proof | Total verify |
|---|---:|---:|---:|---:|---:|---:|---:|
| `agg_sig.py` | 500 | 112.93 KiB | 2.44 s | 6.69 ms | 232 ms | 1.06 s | **1.30 s** |
| `agg_sig.py` | 1,000 | 113.00 KiB | 6.89 s | 13.05 ms | 466 ms | 2.53 s | **3.01 s** |
| `agg_sig_dec_all.py` | 500 | 107.08 KiB | 1.59 s | 6.67 ms | 676 ms | 0.78 s | **1.46 s** |
| `agg_sig_dec_all.py` | 1,000 | 108.15 KiB | 2.96 s | 14.29 ms | 1,357 ms | 1.28 s | **2.65 s** |

All 40 proofs verified against independently rebuilt statements.
The first trial of each case also rejected a changed message, salt
and key assignment, giving 12 successful negative controls.
Local logs, source snapshots and per-trial results record the runs.
The hashing helper also passed
100 checks against actual Falcon signatures.

Hashing adds little compared with statement construction. At 500
signers the decomposed demo is slower overall, despite its faster
proof check. Its different norm statement still carries the security
qualification above.

### Common salt

A separate paired run of `agg_sig.py` compares individual salts with one
shared 40-byte salt, using the same native libraries and CPU affinity.
Each pair uses the same distinct keys and shared message; ten independent
batches are tested at each signer count. Times are medians of ten trials.

| Signers | Salt mode | Estimated proof + salt payload | Prove | Hash | Total verify |
|---|---|---:|---:|---:|---:|
| 500 | Individual | 132.46 KiB | 2.30 s | 6.46 ms | 1.23 s |
| 500 | Common | 112.97 KiB | 2.30 s | 0.08 ms | 1.21 s |
| 1,000 | Individual | 152.06 KiB | 6.51 s | 12.76 ms | 2.90 s |
| 1,000 | Common | 113.04 KiB | 6.51 s | 0.09 ms | 2.90 s |

The proof estimates remain 112.93 KiB at 500 signers and 113.00 KiB at
1,000. Sharing the salt saves 19.49 KiB and 39.02 KiB respectively.
The verifier hashes the salt and message once, but statement construction
and proof checking still dominate. Proving and total verification times
remain close, with overlapping trial ranges in both modes.

All 40 proofs verified. Twelve altered-message, salt and key-assignment
checks passed, as did two mixed-salt rejection checks. The sampler remains
randomized and keeps the common target fixed during retries. This
benchmark does not implement production deterministic signing, and
security of the modified signer remains unestablished.
The [build guide](BUILD.md#common-salt-comparison) gives the commands.

### Measurement scope

The *public statement* specifies the equations and size bounds that
the proof must establish. Building it means decoding each signer's
public key, lifting and assembling the equation that links its hidden
signature to its message-and-salt hash target, without using witness values.
The verifier needs this statement before it can check the proof.

- **Size:** these are proof estimates, not serialized certificate
  lengths. Standard salts add 19.5 KiB at 500 signers or 39.1 KiB at
  1,000, before signer identification and framing.
- **Timing:** statement construction uses no cached key preparation.
  Hash timing includes the Python-to-C calls
  and output buffers. The library's commitment-key cache is warm from
  proving. Total verification excludes decoding serialized proofs and
  parameters, signer lookup and transport. Proving includes parameter
  generation; signature preparation includes aggregation work and is
  not standalone signing.

### Individual Falcon-512 signatures

| Operation | Time per operation |
|---|---:|
| Sign | 170.90 µs |
| Verify | 25.82 µs |
| Generate a key pair | 5.14 ms |

The C harness uses complete Falcon APIs with
32-byte messages and compressed signatures, including the salt,
hashing and encoding. Signing uses the encoded private key without
pre-expansion. The results
cover 10,000 signatures and 100,000 successful verification calls
using 100 distinct keys. All 10,000 modified-message checks were
rejected. Signing and verification are medians of ten batch means
after warmup; key generation is a separate mean over 100 operations.
Verification repeats each batch, so this is a warm-cache baseline.

## Reproduce the aggregation runs

Follow the [build and benchmark commands](BUILD.md#salted-public-input-benchmark)
to compile the hashing helper and run ten trials of both demos at 500
and 1,000 signers. They use the prepared `~/lazer-main` checkout.

The runner creates one log per trial and a summary, checks verification
return values and stops on failure. The driver adapts the pinned
scripts in memory, preserving their norm constraints.

The prover and verifier are single-threaded. Removing `taskset` lets
the OS choose the CPU but does not divide a proof across cores. Our
unrestricted trial still used 99% CPU, about one CPU, with similar
timings. Independent proofs can run concurrently for throughput.
LaBRADOR requires AVX-512; the standalone Falcon benchmark uses the
bundled AVX2/FMA implementation. The [build guide](BUILD.md#individual-falcon-benchmark)
includes the individual-signature command.

## Local correctness fix

The unpatched `agg_sig.py` rejected 4/10 honest proofs at 1,000
signers with both shared and distinct keys. The cause was an
arithmetic overflow inside LaBRADOR. `FIX_LING_SPLIT` repaired the
operation in our tests; it is a local patch, not an upstream release.
The [arithmetic patch](patches/0001-labradoodle-fix-ling-crt-overflow.patch)
contains the fix; the [build guide](BUILD.md#pin-and-patch) explains how
to apply it and enable it in LaZer.
