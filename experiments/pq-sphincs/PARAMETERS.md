# Pinned parameters and oracle provenance

Parameter sets, KAT provenance and validation record for the SPHINCS+C /
PORS+FP proof of concept. Everything below was reproduced locally.
The Rust crate in this directory implements against these numbers.

## KAT files

The four files in [tests/fixtures/](tests/fixtures/) each contain 100
deterministic known-answer cases. To regenerate them, run `PQCgenKAT_sign`
in the corresponding reference implementation with the build settings below.
From the crate directory, use `sha256sum tests/fixtures/*.rsp` to check
the files against the recorded digests.

| file                                 | build                                                     | sha256                                                             |
| ------------------------------------ | --------------------------------------------------------- | ------------------------------------------------------------------ |
| `sphincsplus-shake-128s-robust.rsp`  | sphincsplus ref, PARAMS=sphincs-shake-128s THASH=robust   | `fbe6c99d6ccc42fc9af5babbac532f28288d4164b182515dffeb1cd47f351d12` |
| `sphincsplus-sha2-128s-simple.rsp`   | sphincsplus ref, PARAMS=sphincs-sha2-128s THASH=simple    | `65942fac8e225fde77dd277d297e68c94c2e25a2a4089f88be4b56fa92b18a84` |
| `sphincsplusc-shake-128s-robust.rsp` | sphincsplusc fork, PARAMS=sphincs-shake-128s THASH=robust | `1da7071067538840438c64f5788cf33a203bb443cd925f203cedc59a34b6dc85` |
| `sphincsplusc-shake-128f-robust.rsp` | sphincsplusc fork, PARAMS=sphincs-shake-128f THASH=robust | `4f28af2329f9f364b93ed4e0ddb6c868a1c627deb35b10aeba5688d3a014c975` |

The `pq-sphincs` crate reproduces the two sphincsplus files
byte-for-byte over all 100 counts (`PQ_SPHINCS_KAT_ALL=1 cargo
test --test kat`).

The crate's SPHINCS+C implementation reproduces both
sphincsplusc files byte-for-byte over all 100 counts: 128s (the
compressed w=128 set with 2 WOTS zero bits and t'=2^18) and 128f
(w=16, no partial digit, t'=2^8). Notes for anyone re-deriving the
fork's wire format:

- The fork predates the current reference's 4-byte keypair field; its
  keypair address is 1-2 bytes at offsets 22-23. Byte-identical to the
  big-endian 4-byte encoding for all reachable values, so one layout
  serves both.
- The WOTS+C counter enters through the _address_, not the message: a
  type-7 address whose bytes 24..28 (SHAKE layout; compressed offset
  14 for SHA-2) hold the counter big-endian, with the robust bitmask
  generated at counter = 0.
- base_w is the LSB-first bit-slicing variant (identical to FORS index
  extraction), not FIPS 205's MSB-first version.
- Counters count from 1; 0 is the failure/absent marker and verifiers
  reject it. FORS+C budget 2^(t'+10) trials, WOTS+C 2^20 per layer.
- The fork's SHA-2 parameter headers lack the zero-bits constants and
  do not compile, so no cross-implementation vectors exist for
  SHA-2+C; our Sha2Simple +C path is round-trip-tested only.

PORS+FP is implemented over the WOTS+C hypertree with our
own wire format (PORS-FP-FORMAT.md; no reference implementation exists
to match). Validated statistically against the authors' exact Octopus
PMF: on the 128s1 FTS geometry (t = 14\*2^12, k = 14) the measured mean
auth-set size over 500k sampled subsets is 156.293 against the
analytical 156.294, and the measured grind acceptance rate at
m_max = 135 is 3.28e-4 against tau = 3.655381e-4 (1.4 sigma). Size
identities hold: the Table 6 128s2 combination is exactly 6096 B and
signs/verifies end to end. Analytical constants were computed with
`pmf_leftfilled()` from the PORS-FP repo's `octopus_pmf.py`.

## Reference checkouts (oracles)

All cloned under `../../pq-signatures/` (sibling of this repo):

| repo                 | role                                                                                    |
| -------------------- | --------------------------------------------------------------------------------------- |
| `sphincsplus`        | official SPHINCS+ reference; conformance oracle for the plain SPHINCS+ core             |
| `sphincsplusc`       | authors' SPHINCS+C fork (eyalr0/sphincsplusc); byte-level oracle for SPHINCS+C          |
| `PORS-FP`            | Abri–Katz estimator (no signer exists anywhere); statistical oracle for PORS+FP         |
| `SPHINCS-Parameters` | Blockstream (KN25) cost scripts; `tests/model.py` is a stdlib-only port of `costs.sage` |

Verified locally:

- `sphincsplusc` builds at `PARAMS=sphincs-shake-128s THASH=robust`;
  `test/fors` and `test/spx` pass; signature is 6304 B, matching the
  paper's Table 2 exactly. KAT vectors dumped to
  `sphincsplusc/ref/PQCsignKAT_64.rsp`
  (sha256 `1da7071067538840438c64f5788cf33a203bb443cd925f203cedc59a34b6dc85`).
  Regenerate with `make PARAMS=sphincs-shake-128s THASH=robust
PQCgenKAT_sign && ./PQCgenKAT_sign` in `sphincsplusc/ref/`. The fork
  ships the Table 2 compressed sets (w=128, `WOTS_ZERO_BITS 2`,
  `SPX_FORS_ZERO_LAST_BITS 18`), not the paper's Table 4 drop-in mode;
  drop-in KATs would need a params header with SLH-DSA values, w in
  {16,256}, zero bits 0 and t' = t.
- baseline `sphincsplus` builds at the same config, `test/spx` passes;
  KAT vectors in `sphincsplus/ref/PQCsignKAT_64.rsp`
  (sha256 `fbe6c99d6ccc42fc9af5babbac532f28288d4164b182515dffeb1cd47f351d12`),
  the plain-SPHINCS+ conformance oracle.
- `PORS-FP` estimator installed (`spx-fp`). Caution: its `--t` is
  FORS's per-tree t; the PORS tree it analyses has `k*t` leaves.
  Sanity check against paper 128s1 (`--n 16 --w 16 --h 63 --d 7
--t 4096 --k 14 --q 2^64 --m-max 135`) reproduces expected trials
  2735.7 = 1/tau, signature 7332 B, 134.8 security bits.
- `SPHINCS-Parameters`: `python3 tests/test_regression.py` passes 19/19
  (sage and node parts skip; sage not installed). `tests/model.py`
  `scheme_metrics()` covers SPX, W+C, W+C_F+C, W+C_P+FP.

## Pinned parameter sets (all level 1, n = 16)

### Baselines, q_s = 2^64

| set            | scheme            | h   | d   | log t | k   | w   | extra                  | sig bytes | source                                |
| -------------- | ----------------- | --- | --- | ----- | --- | --- | ---------------------- | --------- | ------------------------------------- |
| SLH-DSA-128s   | SPX               | 63  | 7   | 12    | 14  | 16  | -                      | 7856      | FIPS 205                              |
| SPHINCS+C-128s | W+C_F+C           | 66  | 11  | 13    | 9   | 128 | z_b=2, log t'=18       | 6304      | 2022/778 Table 2, KAT-verified        |
| PORS+FP-128s1  | plain WOTS + P+FP | 63  | 7   | 12    | 14  | 16  | m_max=135, tau=3.66e-4 | 7332      | 2025/2069 Table 5, estimator-verified |
| 128s2 combo    | W+C_P+FP          | 66  | 11  | 13    | 10  | 128 | m_max=103, tau=1.13e-5 | 6096      | 2025/2069 Table 6                     |

### Reduced budget, plain WOTS+ (Abri–Katz Appendix B, Table 9)

Fluhrer–Dang parameter IDs with m_max added; "bound" is their signing
budget in hash evaluations. All four rows reproduced exactly by the
`spx-fp` estimator (signing calls, verification calls, size, security
bits all match the paper):

| ID  | q_s  | bound | h   | d   | log w | log t | k   | m_max | sign (hashes) | verify | sig bytes | sec bits |
| --- | ---- | ----- | --- | --- | ----- | ----- | --- | ----- | ------------- | ------ | --------- | -------- |
| C-1 | 2^20 | 10^7  | 24  | 3   | 8     | 16    | 8   | 97    | 5,235,294     | 7054   | 2948      | 130.8    |
| D-1 | 2^20 | 10^8  | 24  | 2   | 8     | 21    | 6   | 94    | 77,561,197    | 4742   | 2580      | 130.7    |
| F-1 | 2^30 | 10^7  | 36  | 4   | 8     | 14    | 9   | 94    | 9,972,960     | 9370   | 3396      | 132.9    |
| G-1 | 2^30 | 10^8  | 36  | 3   | 8     | 21    | 6   | 94    | 96,443,756    | 7059   | 3060      | 134.9    |

Estimator invocation for D-1 (per-tree t, so `--t 2^21`):
`spx-fp report --n 16 --w 256 --h 24 --d 2 --t 2097152 --k 6 --q 1048576 --m-max 94`.

### Reduced budget, plain SLH-DSA (FD24 selection sets)

Straight from Fluhrer-Dang's Selection Sets (sec, floor, q_s, bound) -
plain FIPS 205 mechanisms, no forced pruning. Level 1 (n = 16,
overuse floor quoted at 112 bits): B-10 is the 2^20 fast-signer pick
(smallest sign count of Table 3), B-7 the cheapest-verify pick (d = 2,
at the price of only 4x overuse safety); E-2 is the near-minimal-size
2^30 pick and E-6 its byte-aligned w = 16 sibling (Table 7). Level 3
(n = 24, floor at 128 bits, benched with shake-simple since the SHA-2
port is level-1 only): N-7 is the sub-second 2^20 signer (Table 16),
S-2 the small/cheap-verify 2^30 pick under a 10^8 signing bound
(Table 22), R-5/R-6 its faster-signing Table 21 siblings. The 2^10
sets (Tables 36-38, Appendix C, which the paper lists "for
practitioners" without proposing them for standardization) are the
KES-leaf candidates measured in `../pq-kes/`: a per-period signer
that needs ~13 signatures per period and a stateless leaf. The README
benchmark reproduces all rows (sig bytes exact; sign counts within
grind-free digit variance; measured verify counts scatter around the
paper's typical-case column):

| ID   | cat | q_s  | h   | d   | log w | log t | k   | m   | sign (hashes) | verify | sig bytes | overuse floor |
| ---- | --- | ---- | --- | --- | ----- | ----- | --- | --- | ------------- | ------ | --------- | ------------- |
| B-10 | 1   | 2^20 | 24  | 3   | 4     | 12    | 11  | 20  | 566,773       | 1,012  | 4368      | 2^24.12 sigs  |
| B-7  | 1   | 2^20 | 18  | 2   | 4     | 13    | 13  | 26  | 894,964       | 764    | 4336      | 2^22.00 sigs  |
| E-2  | 1   | 2^30 | 32  | 4   | 5     | 10    | 15  | 23  | 965,616       | 1,995  | 4960      | 2^33.08 sigs  |
| E-6  | 1   | 2^30 | 32  | 4   | 4     | 13    | 11  | 22  | 845,812       | 1,312  | 5232      | 2^33.92 sigs  |
| H-1  | 1   | 2^40 | 42  | 7   | 6     | 13    | 11  | 24  | 959,345       | 5,581  | 5840      | 2^43.92 sigs  |
| H-5  | 1   | 2^40 | 40  | 5   | 4     | 12    | 13  | 25  | 879,089       | 1,616  | 6160      | 2^42.65 sigs  |
| I-2  | 1   | 2^40 | 45  | 5   | 7     | 16    | 8   | 23  | 8,459,254     | 6,908  | 4592      | 2^45.90 sigs  |
| I-6  | 1   | 2^40 | 50  | 5   | 6     | 15    | 8   | 22  | 8,660,982     | 4,025  | 4784      | 2^48.94 sigs  |
| I-12 | 1   | 2^40 | 44  | 4   | 4     | 16    | 8   | 23  | 6,176,759     | 1,306  | 5136      | 2^44.90 sigs  |
| N-7  | 3   | 2^20 | 24  | 3   | 4     | 12    | 18  | 30  | 849,390       | 1,487  | 9888      | 2^28.51 sigs  |
| S-2  | 3   | 2^30 | 30  | 2   | 4     | 18    | 12  | 31  | 63,045,624    | 1,078  | 8664      | 2^37.29 sigs  |
| R-5  | 3   | 2^30 | 33  | 3   | 4     | 17    | 12  | 31  | 9,744,372     | 1,478  | 9672      | 2^39.24 sigs  |
| R-6  | 3   | 2^30 | 33  | 3   | 4     | 16    | 14  | 33  | 7,778,290     | 1,500  | 10200     | 2^39.78 sigs  |
| cc-9 | 1   | 2^10 | 12  | 1   | 4     | 15    | 9   | 19  | 3,186,681     | 439    | 3072      | 2^13.69 sigs  |
| bb-6 | 1   | 2^10 | 9   | 1   | 4     | 14    | 11  | 22  | 828,407       | 457    | 3360      | 2^12.35 sigs  |
| bb-18| 1   | 2^10 | 16  | 2   | 4     | 13    | 10  | 19  | 533,495       | 720    | 3632      | 2^16.24 sigs  |
| aa-1 | 1   | 2^10 | 12  | 2   | 4     | 9     | 17  | 22  | 98,032        | 746    | 4048      | 2^12.65 sigs  |

E-2, H-1, I-2 and I-6 use 5-, 6-, 7- and 6-bit digits respectively.
The implementation reads these digits across byte boundaries with `base_2b`.
[FD24] specifies no wire format; where the final digit chunk runs past
the input, this crate defines the input as zero-padded on the right
(`tests/sp230.rs` exercises the path; the KAT suites confirm the
generalized reader is byte-identical for w = 16/256).

### Reduced budget, standards-track (NIST SP 800-230 ipd, April 2026)

[SP 800-230](https://csrc.nist.gov/pubs/sp/800/230/ipd) (initial public
draft) is NIST's budget-only answer: FIPS 205 mechanisms unchanged, six
new parameter sets capped at 2^24 signatures per key. We pin the
category-1 set. The single-layer hypertree (d = 1) makes signing rebuild
the whole 2^22-leaf tree per signature, which is the draft's declared
"sign-once, verify-many" trade; w = 4 keeps verification cheap. Derived
constants (sig bytes, m = 21, len = 68) match the draft's Table 1
exactly (`tests/sp230.rs`); no KAT vectors exist yet for the draft, so
this row is spec-derived rather than byte-anchored.

| set            | scheme | h   | d   | log t | k   | w   | extra  | sig bytes | source              |
| -------------- | ------ | --- | --- | ----- | --- | --- | ------ | --------- | ------------------- |
| SLH-DSA-128-24 | SPX    | 22  | 1   | 24    | 6   | 4   | m = 21 | 3856      | SP 800-230 Table 1  |

### Reduced budget, WOTS+C + PORS+FP (KN25 headline rows)

From Tables 1–2 of Kudinov and Nick, _Hash-based Signature Schemes for
Bitcoin_ (2025). For PORS+FP the tree has k·2^a leaves.
Reproduced by `SPHINCS-Parameters/tests/model.py` `scheme_metrics()`
up to a constant −16 B (see conventions below):

| role              | q_s  | h   | d   | a   | k   | w   | l   | S_w,n | sig bytes (KN25) | model.py | verify (hashes) |
| ----------------- | ---- | --- | --- | --- | --- | --- | --- | ----- | ---------------- | -------- | --------------- |
| 2^30 headline     | 2^30 | 32  | 4   | 14  | 10  | 256 | 16  | 2040  | 3440             | 3424     | 8334            |
| 2^20 headline     | 2^20 | 20  | 2   | 15  | 10  | 256 | 16  | 2040  | 2856             | 2840     | 4238            |
| 2^20 cheap-verify | 2^20 | 24  | 2   | 16  | 8   | 16  | 32  | 240   | 3128             | 3112     | 631             |

The cheap-verify row is the interesting one for on-chain verification:
w=16 cuts verification to ~631 hashes (0.24 compressions/byte in KN25)
for 272 B extra. The w=256 rows trade ~7x verification cost for the
smallest sizes.

Benchmark results (sizes, times, hash counts, grind trials at these
sets) live in the [README](README.md).

## Convention differences

- **−16 B model offset.** `model.py`/`costs.sage` sizes are exactly n
  = 16 B below the KN25 paper tables on every scheme
  (R + d·(h/d·n + l·n + 4-byte counter) + FTS vs the paper's column).
  One n-sized field is counted differently (likely R or the FTS
  counter padding). The crate's wire format is explicit
  (PORS-FP-FORMAT.md); the measured wire bytes in the README benchmark
  are the numbers the crate reports, exactly model+4 (our explicit FTS
  counter) and paper−12.
- **Hash counting.** KN25 reports both "hashes" and "compressions"
  (SHA-256, cached PK.seed midstate, Th2 = 1 compression, 22-byte
  compressed ADRS). The sphincsplusc benchmarks are SHAKE-robust
  cycles. The bench harness counts primitive invocations natively (one
  per SHAKE256 finalize / SHA-256 digest) and never mixes the two
  conventions.
- **Security model.** Abri–Katz report bits as `min(n, -log2 p_succ)`
  with their Eq. 2 hypertree sum; KN25 filter at ">=128-bit within
  budget". Both level-1 claims hold for all pinned rows, but the two
  tables' bit counts are not directly comparable and are not
  re-derived here.

## Provenance of the quoted sizes

The headline sizes (~3.5 kB combined at 2^30, ~2.9 kB at 2^20, 6304 B
SPHINCS+C-128s at 2^64) are all reproduced by author artifacts run
locally: the 6304 B
set by actually signing (KAT), the rest by the two independent cost
models agreeing with the papers' tables row for row.
