# pq-sphincs

Runtime-parameterised SPHINCS+ framework in Rust, built to measure the
compressed stateless hash-based variants (SPHINCS+C, PORS+FP) against the
plain SPHINCS+/SLH-DSA baseline. Pinned parameter sets and oracle
provenance live in [PARAMETERS.md](PARAMETERS.md).

## What's implemented

**Plain SPHINCS+**: keygen/sign/verify ported from the official
[reference implementation](https://github.com/sphincs/sphincsplus),
with parameters as a runtime struct (`Params`)
rather than compile-time constants, so experimental sets (reduced signing
budgets, non-FIPS w) are plain struct literals. Hash instantiations
(`ThashMode`): `ShakeRobust`, `ShakeSimple`, `Sha2Simple` (SHA-256,
level-1 sizes only; the reference switches to SHA-512 for n >= 24, which
is not ported). Validated byte-for-byte against the reference
implementation's KAT vectors for sphincs-shake-128s-robust and
sphincs-sha2-128s-simple (`tests/kat.rs`, which replays the NIST
AES-CTR-DRBG flow).

**SPHINCS+C (WOTS+C + FORS+C)**: `ParamsC` / `seed_keypair_c` /
`sign_detached_c` / `verify_detached_c` implement the
Hülsing-Kudinov-Ronen-Yogev compression: checksum chains removed in
favour of a ground counter in a type-7 tweakable hash (fixed digit sum +
trailing zero bits), and the last FORS tree replaced by
`fors_zero_last_bits` ground zero bits in H_msg. Signature layout,
counter placement and grinding order follow the authors' fork exactly
(see PARAMETERS.md for the wire-format notes). Validated byte-for-byte
against the fork's KAT vectors for both shake-128s (w=128 compressed set,
6304 B) and shake-128f (w=16, 14904 B), all 100 counts.

**PORS+FP**: `ParamsFp` / `seed_keypair_fp` / `sign_detached_fp` /
`verify_detached_fp` implement the Abri-Katz forced-pruning scheme over a
WOTS+C hypertree (the paper's Table 6 / KN25 headline combination): one
left-filled Merkle tree of t leaves (t need not be a power of two), a
hash-derived k-subset per counter trial jointly with the hypertree
position, Octopus-merged authentication, and a counter ground until the
merged set fits in m_max nodes. No reference implementation exists
anywhere, so the byte-level encodings are this crate's to define; they
are specified in [PORS-FP-FORMAT.md](PORS-FP-FORMAT.md). Validation is
therefore statistical rather than KAT-based: the measured |Octopus|
distribution matches the authors' exact analytical PMF (octopus_pmf.py),
with mean 156.293 measured vs 156.294 exact on the 128s1 geometry over
500k trials and grind acceptance within sampling noise of tau =
3.655e-4, plus round-trip, bit-flip, and padding-tamper tests on a
non-power-of-2 tree,
and a full-size 6096-byte end-to-end signature at the 128s2 combination
(`tests/fp_stats.rs`).

**Benchmark**: `cargo run --release --bin bench` measures sizes,
keygen/sign/verify times, instrumented hash counts (`hash::stats`), and
grinding trials (read back from the signatures' counters) across all
schemes at the pinned parameter sets. Results below.

**Plutus verifier vectors**: `cargo run --release --bin
gen_aiken_porsfp`, `--bin gen_aiken_wcfc` and `--bin gen_aiken_fd24`
emit (self-verified) Aiken test vectors for the KN25 h24d2 w16
reduced-budget sets (W+C+P+FP and W+C+F+C respectively) and for the
FD24 B-10/E-2/E-6/H-5/I-12 budget-only sets, consumed by the on-chain verifiers
in `../hash-sigs-plutus/lib/{porsfp,wcfc,fd24}/` (byte-conformant
against this crate; measured per verification, in % of the mainnet
mem/cpu limits: 25/17 (porsfp), 17/13 (wcfc), 25/19 (B-10),
40/32 (E-2), 31/24 (E-6), 36/27 (H-5) and 30/23 (I-12) on the tested
vectors). [Plutus measurements](../hash-sigs-plutus/README.md#results).

## Benchmark results

`cargo run --release --bin bench` on an i7-1260P (SHA-NI, AC power),
single thread. Sizes are measured wire bytes; hash counts are primitive
invocations (one per SHAKE256 finalize / SHA-256 digest; a robust thash
counts 2, MGF1 one per block), not compression calls. Grinding trials
are read back from the signatures' own counters (mean over 5 signs,
max in brackets). KN25 rows use m_max from the Blockstream model
(106/114/97; see [PARAMETERS.md](PARAMETERS.md)) and SHA-256-simple,
the production-relevant instantiation.

In a full run, signing time is the median for five distinct messages signed
with one key per variant. Verification time is the mean of 20 checks of
the first signature. For the FD24 2^40 rows, the SHA2-simple release build
used Rust 1.95.0 and ran on logical CPU 2.

Set-name notation:

- **W+C**: WOTS+C, checksum chains replaced by a ground counter.
- **P+FP**: PORS+FP, Abri–Katz PORS with forced pruning as the
  few-time layer.
- **F+C**: FORS+C, SPHINCS+C's few-time layer.
- **W+C+P+FP**: a WOTS+C hypertree certifying a PORS+FP instance;
  **W+C+F+C** is the same hypertree over FORS+C.
- **KN25**: Kudinov–Nick 2025 (the Bitcoin hash-based signatures
  paper).
- **hXdY wZ**: hypertree geometry and Winternitz parameter. h is the
  total hypertree height (2^h leaves), d the number of WOTS+C layers
  it is split into, so each XMSS subtree has height h/d; fewer layers
  means fewer WOTS+C signatures per signature (smaller, cheaper to
  verify) but taller subtrees to build when signing. w is the chain
  length: w=16 gives many short chains, w=256 fewer but 16× longer
  ones, trading signature size against hashing (mostly the
  verifier's, since WOTS+C's fixed digit sum pins total chain work).
- **budget**: the scheme's signature budget q_s, which the reduced
  KN25 sets (2^20/2^30) and the SP 800-230 draft's 128-24 set (2^24)
  shrink from SLH-DSA's 2^64.
- **128-24**: the [SP800-230] category-1 set: FIPS 205 mechanisms
  unchanged, budget-only reduction. Its single-layer hypertree (d = 1)
  means signing rebuilds the whole 2^22-leaf tree, hence the ~2-minute
  sign time; the draft frames the sets as "sign-once, verify-many" and
  permits caching the hypertree, which our signer does not implement.
  In exchange it has the cheapest verification in the table (w = 4,
  284 hashes) with no grinding and a standards-track home. Constants
  are spec-derived (`tests/sp230.rs`); the draft has no KAT vectors
  yet, so unlike the 128s baseline this row is not byte-anchored.
- **B-10**: [FD24] Table 3's fast-signer set at the 2^20 budget,
  again FIPS 205 mechanisms unchanged (h24 d3 w16, eleven FORS trees
  of 2^12, m = 20). Sized under a 10^6-hash signing bound, so it
  signs 4x faster than FIPS 128s while verifying in ~1,000 hashes,
  and it carries 17x overuse safety (the 112-bit floor is only
  reached at 2^24.1 signatures). Measured size and hash counts match
  the paper's row (4,368 B; 566,785 vs 566,773 sign, 998 vs 1,012
  verify, both within digit variance). Spec-derived, no KAT vectors.
- **B-7**: the cheapest-verify plain set of the same [FD24] selection
  (h18 d2 w16, thirteen FORS trees of 2^13, m = 26): two WOTS layers
  bring verification down to 670 hashes measured (paper bound 764),
  level with the ground W+C+F+C row, still with FIPS 205 mechanisms
  and 71 ms signing. The trade is overuse safety: h = 18 leaves only
  4x headroom (112-bit floor at 2^22 signatures), so the 2^20 budget
  must be taken seriously. Spec-derived, no KAT vectors.
- **E-2/E-6**: the same paper's 2^30-budget picks (Table 7), both
  h32 d4 under the 10^6-hash signing bound (~70-76 ms signing).
  E-2 (w = 32, fifteen FORS trees of 2^10) is near-minimal size at
  4,960 B; w = 32 means log2 w does not divide 8, exercising FIPS
  205's bit-stream base_2b, and since [FD24] specifies no wire
  format the trailing-chunk convention (zero right-padding) is
  defined here (`tests/sp230.rs`). E-6 (w = 16, eleven FORS trees of
  2^13) trades 272 B for byte-aligned digits and ~1,230-hash
  verification, with 15x overuse safety against E-2's 8x.
- **N-7/S-2/R-5/R-6 (level 3)**: the category-3 rows (n = 24, 48 B
  pk), all [FD24], all w = 16, run with shake-simple because the
  crate's SHA-2 port is level-1 only (the reference switches to
  SHA-512 at n = 24). S-2 (Table 22: h30 d2 at 2^30 under a 10^8
  signing bound) is the small/cheap-verify pick: 8,664 B, 53% of
  FIPS 192s's 16,224 B, verifying in 982 hashes, at the price of
  ~40 s signing. R-5 and R-6 (Table 21, 10^7 bound) sign in 5-6 s at
  9.7-10.2 kB, and N-7 (Table 16: 2^20, 10^6 bound) signs in ~0.5 s
  at 9,888 B with 364x overuse safety. Overuse floors for level-3
  sets are quoted at 128 bits, not 112. All four reproduce the
  paper's rows; spec-derived, no KAT vectors.
- **cc-9/bb-6/bb-18/aa-1 (KES leaf)**: [FD24]'s 2^10-budget sets
  (Appendix C, Tables 36-38), evaluated in `../pq-kes/` as a stateless
  per-period KES leaf, where a pool signs ~13 headers per period. The
  rows here are the uncached reference flow; the KES signer caches the
  top hypertree tree at keygen (`cached.rs`), which removes the tree
  rebuild from d = 1 signing and leaves the FORS instance as the
  per-signature floor (cc-9 ~885k hashes, bb-6 ~540k, bb-18 ~250k,
  aa-1 ~26k: the sets trade signature bytes for FORS depth, 3,072 B
  at 272 ms down to 4,048 B at 8 ms).

### Measured sizes and timings

The FD24 rows are ordered by signatures per key, then by signature size.
They target NIST category 1 unless the set is marked level 3.

| scheme              | set                        | hash                 | budget | sig B | keygen ms | sign ms (med) | verify ms | keygen hashes | sign hashes (med) | vf hashes | FTS grinds          | WOTS grinds (sum) |
| ------------------- | -------------------------- | -------------------- | ------ | ----- | --------- | ------------- | --------- | ------------- | ----------------- | --------- | ------------------- | ----------------- |
| SLH-DSA (baseline)  | 128s                       | shake-robust         | 2^64   | 7856  | 295.6     | 2374.0        | 2.367     | 557566        | 4189672           | 4137      | -                   | -                 |
| SLH-DSA (baseline)  | 128s                       | sha2-simple (SHA-NI) | 2^64   | 7856  | 24.5      | 184.9         | 0.191     | 287743        | 2186237           | 2205      | -                   | -                 |
| SLH-DSA (SP800-230 ipd) | 128-24                 | sha2-simple (SHA-NI) | 2^24   | 3856  | 98628.6   | 123345.6      | 0.028     | 1149239295    | 1451229187        | 284       | -                   | -                 |
| SLH-DSA ([FD24])    | cc-9 (Table 38, KES leaf)  | sha2-simple (SHA-NI) | 2^10   | 3072  | 208.4     | 272.1         | 0.033     | 2301951       | 3186691           | 370       | -                   | -                 |
| SLH-DSA ([FD24])    | bb-6 (Table 37, KES leaf)  | sha2-simple (SHA-NI) | 2^10   | 3360  | 25.8      | 75.3          | 0.042     | 287743        | 828419            | 418       | -                   | -                 |
| SLH-DSA ([FD24])    | bb-18 (Table 37, KES leaf) | sha2-simple (SHA-NI) | 2^10   | 3632  | 13.9      | 47.1          | 0.064     | 143871        | 533506            | 701       | -                   | -                 |
| SLH-DSA ([FD24])    | aa-1 (Table 36, KES leaf)  | sha2-simple (SHA-NI) | 2^10   | 4048  | 4.1       | 8.0           | 0.063     | 35967         | 98050             | 772       | -                   | -                 |
| SLH-DSA ([FD24])    | B-7 (Table 3)              | sha2-simple (SHA-NI) | 2^20   | 4336  | 25.0      | 71.1          | 0.056     | 287743        | 894978            | 670       | -                   | -                 |
| SLH-DSA ([FD24])    | B-10 (Table 3)             | sha2-simple (SHA-NI) | 2^20   | 4368  | 17.7      | 45.3          | 0.082     | 143871        | 566785            | 998       | -                   | -                 |
| SLH-DSA ([FD24])    | N-7 (Table 16, level 3)    | shake-simple         | 2^20   | 9888  | 126.9     | 516.8         | 0.907     | 209407        | 849408            | 1478      | -                   | -                 |
| SLH-DSA ([FD24])    | E-2 (Table 7)              | sha2-simple (SHA-NI) | 2^30   | 4960  | 19.6      | 76.2          | 0.140     | 229887        | 965632            | 1723      | -                   | -                 |
| SLH-DSA ([FD24])    | E-6 (Table 7)              | sha2-simple (SHA-NI) | 2^30   | 5232  | 11.4      | 68.0          | 0.107     | 143871        | 845824            | 1228      | -                   | -                 |
| SLH-DSA ([FD24])    | S-2 (Table 22, level 3)    | shake-simple         | 2^30   | 8664  | 15731.2   | 39526.1       | 0.845     | 26804223      | 63045633          | 982       | -                   | -                 |
| SLH-DSA ([FD24])    | R-5 (Table 21, level 3)    | shake-simple         | 2^30   | 9672  | 951.8     | 6021.5        | 0.972     | 1675263       | 9744384           | 1454      | -                   | -                 |
| SLH-DSA ([FD24])    | R-6 (Table 21, level 3)    | shake-simple         | 2^30   | 10200 | 1145.0    | 4695.7        | 0.917     | 1675263       | 7778304           | 1521      | -                   | -                 |
| SLH-DSA ([FD24])    | I-2 (Table 11)             | sha2-simple (SHA-NI) | 2^40   | 4592  | 138.2     | 781.0         | 0.629     | 1377279       | 8459263           | 7301      | -                   | -                 |
| SLH-DSA ([FD24])    | I-6 (Table 11)             | sha2-simple (SHA-NI) | 2^40   | 4784  | 135.8     | 865.3         | 0.408     | 1574911       | 8660991           | 4155      | -                   | -                 |
| SLH-DSA ([FD24])    | I-12 (Table 11)            | sha2-simple (SHA-NI) | 2^40   | 5136  | 114.0     | 722.2         | 0.134     | 1150975       | 6176768           | 1282      | -                   | -                 |
| SLH-DSA ([FD24])    | H-1 (Table 10)             | sha2-simple (SHA-NI) | 2^40   | 5840  | 8.7       | 82.1          | 0.564     | 98431         | 959357            | 5750      | -                   | -                 |
| SLH-DSA ([FD24])    | H-5 (Table 10)             | sha2-simple (SHA-NI) | 2^40   | 6160  | 13.3      | 85.5          | 0.169     | 143871        | 879103            | 1762      | -                   | -                 |
| SPHINCS+C (W+C+F+C) | 128s (Table 2 in [HKRY23]) | shake-robust         | 2^64   | 6304  | 169.7     | 2272.3        | 15.199    | 294014        | 3855439           | 25577     | 230719 (max 482556) | 14220 (max 17520) |
| SPHINCS+C (W+C+F+C) | 128f (Table 2 in [HKRY23]) | shake-robust         | 2^64   | 14904 | 4.7       | 129.8         | 6.377     | 7966          | 218005            | 10673     | 232 (max 590)       | 1654 (max 2008)   |
| PORS+FP (W+C+P+FP)  | 128s2 (Table 6 in [AK25])  | shake-robust         | 2^64   | 6096  | 175.3     | 2476.8        | 15.418    | 294014        | 3967596           | 25565     | 65188 (max 146302)  | 13201 (max 20937) |
| PORS+FP (W+C+P+FP)  | h32d4 w256 in [KN25]       | sha2-simple (SHA-NI) | 2^30   | 3428  | 91.2      | 578.6         | 0.774     | 1049087       | 4932152           | 8322      | 129986 (max 399320) | 3986 (max 5352)   |
| PORS+FP (W+C+P+FP)  | h20d2 w256 in [KN25]       | sha2-simple (SHA-NI) | 2^20   | 2844  | 368.5     | 1843.1        | 0.382     | 4196351       | 10840755          | 4240      | 451383 (max 605694) | 840 (max 1965)    |
| PORS+FP (W+C+P+FP)  | h24d2 w16 in [KN25]        | sha2-simple (SHA-NI) | 2^20   | 3116  | 183.9     | 645.3         | 0.063     | 2105343       | 5977769           | 621       | 69298 (max 134109)  | 153 (max 275)     |
| SPHINCS+C (W+C+F+C) | h24d2 w16 in [KN25]        | sha2-simple (SHA-NI) | 2^20   | 3340  | 183.3     | 505.5         | 0.056     | 2105343       | 5826679           | 630       | 106353 (max 168654) | 156 (max 288)     |

For H-1, H-5, I-2, I-6 and I-12, the measured signature sizes match
Tables 10 and 11 of [Fluhrer and Dang](https://eprint.iacr.org/2024/018).

Cross-checks against the Blockstream model (`scheme_metrics`): measured
verify hash counts land within 0.2-2% of its `sv` column (8322 vs 8334,
4240 vs 4238, 621 vs 631, 630 vs 648), and median sign hash counts
within grind variance of its `sg` (1.08e7 vs 1.045e7 on the 2^20
headline row). Measured sizes are exactly model+4 (our explicit FTS
counter) and KN25-paper-minus-12 (their table counts 16 B more than the
model); wire bytes for our format are the measured column.

The ~13x sign-time gap between the two SLH-DSA-128s rows (2374.0 vs
184.9 ms) is the product of two factors: robust thashes cost two
primitive invocations each (bitmask expansion plus the masked hash),
giving 4.19M vs 2.19M sign hashes, and each SHAKE256 finalize is
software Keccak while SHA-256 runs on SHA-NI, roughly another 6-7x per
hash on short inputs. The absolute cost is the "s" geometry itself:
every sign rebuilds d Merkle trees with a full WOTS keygen per leaf,
hence millions of hashes in any instantiation.

SHA-NI availability caveat: AMD has shipped it since Zen 1 (2017) and
ARMv8's crypto extensions give equivalent SHA-256 acceleration on
virtually all 64-bit ARM, but Intel mainstream cores only have it from
Ice Lake (2019, mobile) / Rocket Lake (2021, desktop), and Xeons only
from Ice Lake-SP (2021), so Skylake/Cascade Lake server instances fall
back to software SHA-256. That narrows the SHA-2 vs SHAKE per-hash gap
to roughly 2-3x rather than 6-7x. No mainstream CPU accelerates Keccak
(only ARMv8.2's optional SHA-3 instructions, e.g. Apple M-series).

Signing-time tail: the FTS grind dominates variance, exactly as both
papers predict. Over only 5 signs the 2^30 headline row already shows a
3x spread around the mean grind count (mean ~130k trials, max ~399k);
the analytical tails (SPHINCS+C Table 3 f-factors, up to ~5.7x expected
at 2^-32 for large t') are the authority for worst-case provisioning,
not this sample.

## Design notes

- **Why not the RustCrypto `slh-dsa` crate:** it hardcodes W = 16 and
  builds everything from typenum type-level FIPS-205 parameters. The
  variants need w in {16, 256} (and later 64/128 with the generalised
  zero-bits condition), checksum-free WOTS chains, non-power-of-2 PORS
  trees, and dozens of experimental parameter tuples driven from data;
  supporting all that would mean rewriting most of that crate, against
  its type machinery.
- Addresses use the SHAKE byte layout internally; the SHA-2 backend
  re-encodes to the 22-byte compressed layout at the hash boundary
  (`Addr::compressed`), so tree/chain logic is layout-agnostic.
- The SHA-2 backend recomputes the padded-pub*seed prefix block per call
  instead of caching the SHA-256 midstate as the reference does. Byte
  output is identical; only speed differs. Revisit if the benchmarks
  ever need honest SHA-2 timings (hash \_counts* are unaffected).
- `sign_detached` takes `optrand` explicitly; deterministic signing is
  the caller passing a constant. This is what lets the KAT test drive
  everything from the NIST DRBG.

## Tests

```
cargo test --release                    # unit tests + first 3 KAT counts (~20 s)
PQ_SPHINCS_KAT_ALL=1 cargo test --release --test kat   # all 100 counts (~6 min)
cargo test --release --test fp_stats    # PORS+FP statistical validation
cargo run --release --bin bench -- --quick   # benchmark, small iteration counts

# Reproduce the five FD24 2^40 measurements on logical CPU 2
cargo build --release --bin bench
taskset -c 2 target/release/bench --only '2^40'
```

Both test modes use the four reference files in [tests/fixtures/](tests/fixtures/).
The default checks three cases per file (12 total). Setting `PQ_SPHINCS_KAT_ALL=1`
checks all 400. Set `PQ_SPHINCS_KAT_DIR` to test another copy of the files.
See [vector provenance and SHA-256 checksums](PARAMETERS.md#kat-files).

## References

- [BHK+19] Bernstein, Hülsing, Kölbl, Niederhagen, Rijneveld, Schwabe,
  [The SPHINCS+ signature framework](https://eprint.iacr.org/2019/1086)
  (CCS 2019); standardised as
  [FIPS 205, SLH-DSA](https://nvlpubs.nist.gov/nistpubs/fips/nist.fips.205.pdf).
- [HKRY23] Hülsing, Kudinov, Ronen, Yogev,
  [SPHINCS+C: Compressing SPHINCS+ with (Almost) No Cost](https://eprint.iacr.org/2022/778)
  (IEEE S&P 2023). WOTS+C and FORS+C; author fork at
  [eyalr0/sphincsplusc](https://github.com/eyalr0/sphincsplusc).
- [AK25] Abri, Katz,
  [Shorter Hash-Based Signatures Using Forced Pruning](https://eprint.iacr.org/2025/2069).
  PORS+FP; estimator at
  [MehdiAbri/PORS-FP](https://github.com/MehdiAbri/PORS-FP) (no signer).
- [AE18] Aumasson, Endignoux,
  [Improving Stateless Hash-Based Signatures](https://eprint.iacr.org/2017/933)
  (CT-RSA 2018). PORS and the Octopus multipath authentication this
  crate extends to left-filled trees.
- [KN25] Kudinov, Nick, _Hash-based Signature Schemes for Bitcoin_ (Blockstream
  Research, 2025); the reduced-budget parameter rows and
  the cost model cross-checked in the benchmark, scripts at
  [BlockstreamResearch/SPHINCS-Parameters](https://github.com/BlockstreamResearch/SPHINCS-Parameters).
- [FD24] Fluhrer, Dang,
  [Smaller SPHINCS+](https://eprint.iacr.org/2024/018).
  Reduced-budget SLH-DSA parameter search with FIPS 205 mechanisms
  unchanged; source of the pinned C-1/D-1/F-1/G-1 sets
  (PARAMETERS.md) and the basis for [SP800-230].
- [KP24] Kölbl, Philipoom,
  [A Note on SPHINCS+ Parameter Sets](https://csrc.nist.gov/csrc/media/Events/2024/fifth-pqc-standardization-conference/documents/papers/a-note-on-sphincs-plus-parameter-sets.pdf)
  (5th NIST PQC Standardization Conference, April 2024; earlier
  version at [eprint 2022/1725](https://eprint.iacr.org/2022/1725)).
  The other parameter-space exploration behind [SP800-230], with a
  published search script for evaluating custom sets.
- [DKKW25] Drake, Khovratovich, Kudinov, Wagner,
  [Hash-Based Multi-Signatures for Post-Quantum Ethereum](https://eprint.iacr.org/2025/055)
  (IACR CiC 2025). Target-sum WOTS encoding used by the slot-XMSS
  prototypes measured as KES leaves in [pq-kes](../pq-kes/).
- [SP800-230] NIST,
  [Additional SLH-DSA Parameter Sets for Limited-Signature Use Cases](https://csrc.nist.gov/pubs/sp/800/230/ipd)
  (initial public draft, April 2026). Budget-only reduction to 2^24
  signatures per key with FIPS 205 mechanisms unchanged; grew out
  of [FD24].
