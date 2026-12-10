# PQ KES candidates measured inside cardano-base

The numbers in
[pq-kes/README.md](../../pq-kes/README.md) come from a Rust prototype. Mainnet runs the Haskell library `cardano-base`, whose
`cardano-crypto-class` package holds the KES (key evolving signature: the
scheme a stake pool signs block headers with, evolving its key every period
so that a stolen key cannot forge old headers) and the DSIGN (plain digital
signature) classes. This report puts the same candidates into that
library, measures them on one machine with one harness, and reads the
results next to the Rust ones. 

## What was built

All code lives in a fork of `cardano-base`,
[dkaidalov/cardano-base](https://github.com/dkaidalov/cardano-base), branch
`pq-kes`, checked out as the submodule [external/cardano-base](../../../external/cardano-base)
of this repository. `master` of the fork mirrors upstream
[IntersectMBO/cardano-base](https://github.com/IntersectMBO/cardano-base);
the fix-only branch `fix/kes-bench-env` is meant for an upstream pull
request. Everything below is in `cardano-crypto-class`.

**Benchmark fixes.** The upstream KES benchmark timed key generation inside
every row and never forced verification. Inputs are now prepared in a
Criterion `env` and only the operation under test is timed; a worst-case
`updateKES` row was added (the step from period 31 to 32 of a 64-period
key regenerates the whole second half of the tree). Sign and verify rows
cycle through 1024 distinct messages, because ML-DSA signs by rejection
sampling and one fixed message measured 2.7 times the average.

**Leaves.** A KES key is a binary tree of one-period keys, and the scheme at
the leaves is what changes. Five are available; the first is mainnet's.

| Leaf | Implementation, vendored as C sources | Portable build | With `pq-native-backends` | Status |
|---|---|---|---|---|
| Ed25519 | libsodium (as today) | libsodium | libsodium | production |
| ML-DSA-44 | [mldsa-native](https://github.com/pq-code-package/mldsa-native) 14d195a8 (2026-09-23) | C | AVX2 assembly | instance complete, CPS-0027 prerequisite |
| Falcon-512 | [PQClean](https://github.com/PQClean/PQClean) `falcon-padded-512` 0586a824 (2026-08-04) | C, emulated floating point | AVX2, hardware doubles | benchmark-grade |
| SLH-DSA bb-6 | [SPHINCS+ reference](https://github.com/sphincs/sphincsplus) 7ec789ac (2024-04-15), own parameter header | C | 8-way AVX2 SHA-256 | benchmark-grade, non-standard parameters |
| XMSS-SHA2_10_256 | [XMSS reference](https://github.com/XMSS/xmss-reference) 171ccbd (2021-03-16), BDS traversal | C over libsodium SHA-256 | SHA-NI plus cached PRF midstates | mock |

Every leaf implements the pure and the mlocked DSIGN classes (mlocked
memory is memory pinned so it is never swapped to disk, which is where
`cardano-base` keeps signing keys), so the existing `Sum` and `CompactSum`
KES compositions accept it unchanged. Each derives its key pair from a
32-byte seed and signs deterministically, because the pure class has no
source of randomness; only the seed is serialized. Where that departs from
a standard the module says so:

- Falcon defines no seed-to-key mapping and draws its signing nonce and
  Gaussian-sampler randomness fresh. The instance derives both from the key
  and the message. The construction is the usual derandomization and a
  verifier cannot tell, but its security for Falcon is unproven, and it
  gives up the hedging fresh randomness offers against fault and multi-trace
  side-channel attacks. Not for production.
- bb-6 is a reduced-budget SLH-DSA parameter set from Fluhrer and Dang
  (n = 16, one tree of height 9, FORS 11 x 2^14, w = 16), sized for 2^10
  signatures per key. FIPS 205 mechanisms, but the set is published, not
  standardized. The build was cross-checked byte for byte against the
  KAT-verified Rust crate [pq-sphincs](../../pq-sphincs/) on the same seed and
  message.
- XMSS is stateful: each signature consumes one of 1024 one-time keys, and
  the DSIGN classes cannot return an updated key. The mock keeps the index
  and traversal state inside the mlocked key and advances it in the
  monadic sign; the pure sign works on a copy and so reuses a one-time key.
  It exists to measure cost and must not be used for anything else.

**Hashed leaf.** `HashedSingleKES` is a one-period KES whose verification
key is the 32-byte Blake2b hash of the leaf's key, with the real key
carried in the signature. `CompactSumKES` composes over it unchanged. Only
the innermost level of a compact sum carries a full leaf key as the
sibling; with the hashed leaf that too becomes a hash, so the signature
shrinks by (key size minus 32) bytes. `HashedCompactSum6KES` over ML-DSA-44
is 3924 bytes against 5204 for the plain compact sum, and it is exactly the
`HashedCompactSum6` of the Rust prototype.

**Also fixed.** An exit-time segfault in the mlocked memory pools: a
block's erase finalizer could run after its page was unmapped, since GHC
orders finalizers arbitrarily when both die in one garbage collection. The
pool now tracks its mapped pages. Independent of the PQ work and a
candidate upstream fix.

## Results

Container on an Intel Core i7-12700H (WSL2 exposes the six performance
cores), GHC 9.6.7, cabal 3.14.1, gcc 12.2 at `-O3`, IOG libsodium, 32-byte
messages, Criterion defaults. Sessions on this machine drift by 10 to 15%,
so every table below comes from one session, and comparisons within a
table are more reliable than absolute values. Criterion's CSV output for
each run is in [results/](results/).

### The signature schemes alone

Left group: portable build. Right group: `pq-native-backends` build. Criterion means, one session each.

| Scheme | pk / sig bytes | keygen | sign | verify | keygen | sign | verify |
|---|--:|--:|--:|--:|--:|--:|--:|
| Ed25519 (libsodium) | 32 / 64 | 13.0 us | 14.8 us | 40.5 us | 13.1 us | 14.3 us | 40.6 us |
| ML-DSA-44 | 1312 / 2420 | 52.4 us | 221 us | 61.3 us | 19.9 us | 62.3 us | 21.8 us |
| Falcon-512 | 897 / 666 | 10 ms | 3.26 ms | 36.9 us | 5.21 ms | 174 us | 34.6 us |
| SLH-DSA bb-6 | 32 / 3360 | 58 ms | 165 ms | 93.0 us | 17 ms | 48 ms | 56.5 us |

### As 64-period KES keys

`HashedCompactSum6KES` over Blake2b-256 for the post-quantum leaves, next to
today's `Sum6KES` and `CompactSum6KES` over Ed25519. "update p0" evolves
from period 0 (one leaf key generation); "update p31" is the worst boundary
(32 of them). `cardano-base` has no evolution cache, so these are the costs
a pool pays.

Left group: portable build. Right group: `pq-native-backends` build. Criterion means, one session each.

| KES key | sig bytes | keygen | sign | verify | update p0 | update p31 | keygen | sign | verify | update p0 | update p31 |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| Sum6KES Ed25519 (mainnet) | 448 | 1.36 ms | 15.3 us | 42.7 us | 21.7 us | 656 us | 1.35 ms | 15.1 us | 42.7 us | 21.7 us | 678 us |
| CompactSum6KES Ed25519 | 288 | 1.43 ms | 16.1 us | 43.3 us | 21.9 us | 671 us | 1.34 ms | 15.8 us | 43.1 us | 21.8 us | 673 us |
| Sum6KES ML-DSA-44 | 5364 | 6.18 ms | 224 us | 67.0 us | 91.0 us | 3.05 ms | 3.77 ms | 63.6 us | 26.6 us | 55.8 us | 1.90 ms |
| CompactSum6KES ML-DSA-44 | 5204 | 6.11 ms | 224 us | 66.2 us | 90.6 us | 3.04 ms | 3.81 ms | 64.3 us | 26.9 us | 56.0 us | 1.86 ms |
| HashedCompactSum6 ML-DSA-44 | 3924 | 6.08 ms | 222 us | 65.4 us | 91.1 us | 3.07 ms | 3.86 ms | 65.1 us | 25.7 us | 55.7 us | 1.89 ms |
| HashedCompactSum6 Falcon-512 | 1755 | 778 ms | 3.28 ms | 40.6 us | 12 ms | 395 ms | 355 ms | 176 us | 38.3 us | 5.73 ms | 181 ms |
| HashedCompactSum6 SLH-DSA bb-6 | 3584 | 3.7 s | 167 ms | 96.3 us | 58 ms | 1.8 s | 1.1 s | 48 ms | 59.3 us | 17 ms | 549 ms |

The XMSS mock's rows come from separate sessions (its portable key
generation alone takes 90 s per 64-period key), so they are set apart:

Left group: portable build. Right group: `pq-native-backends` build. Criterion means, one session each.

| Scheme | pk / sig bytes | keygen | sign (index 0) | verify | keygen | sign (index 0) | verify |
|---|--:|--:|--:|--:|--:|--:|--:|
| XMSS-SHA2_10_256 mock | 64 / 2500 | 1.4 s | 2.00 ms | 715 us | 288 ms | 416 us | 156 us |

| KES key | sig bytes | keygen | sign | verify | update p0 | update p31 | keygen | sign | verify | update p0 | update p31 |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| HashedCompactSum6 XMSS mock | 2756 | 89 s | 5.73 ms | 936 us | 1.7 s | 56 s | 18 s | 1.13 ms | 158 us | 288 ms | 9.2 s |

Time is identical within noise between the plain, compact and hashed
compact sums over one leaf: the wrapper adds one hash of the leaf key. Size
is the only thing it changes.

## Compared with the Rust prototype

The Rust numbers are from [pq-kes/README.md](../../pq-kes/README.md), a
different machine (a
developer laptop, Core i7-1260P for the slot rows) and different
implementations, so read ratios, not microseconds.

**Where the two agree.**

- Sizes are identical wherever the construction is the same: 288 bytes for
  the Ed25519 compact sum, 3924 for ML-DSA-44 over the hashed compact sum,
  2756 for XMSS-SHA2_10_256 over it. The composition and the hashed leaf are
  the same design in both code bases.
- Structure. In both, a 64-period key costs 64 leaf key generations and the
  worst boundary 32, on every leaf. The hashed leaf costs no time in either.
- ML-DSA-44 verification: about 26 us here (AVX2), 86 us in Rust; the Rust
  `fips204` crate is pure Rust without a vectorized backend, and the
  portable C build here (61 us) sits between the two. Same picture for
  signing: 62 us here against 279 us.
- XMSS: with the same parameter set and SHA-NI on both sides, key
  generation (288 ms against 214 ms), verification (156 against 116 us) and
  both boundaries are within 1.35 times, the remaining factor being the C
  reference's per-call buffer building.

**Where they differ.**

- Signing with XMSS: 416 us here against 99 us in Rust. The Rust key stores
  the whole 2^11-node tree, so a signature is one WOTS signature; the
  reference's BDS traversal recomputes about five leaves per signature to
  keep a 1.4 KB state instead of 64 KB. Either choice is defensible: the
  Rust one signs faster, the reference keeps a smaller key.
- Statefulness. The Rust `PeriodScheme` trait has `keygen_at` and `spent`,
  so a counter-based leaf regenerated from its seed does not reuse one-time
  keys. `cardano-base`'s classes have no such hook, which is why XMSS is a
  mock here and why LMS and the slot-indexed shapes were not ported at all.
- Evolution cache. Rust's `CachedSum` makes every boundary cost one leaf
  key generation; `cardano-base` regenerates subtrees. The "evolve, cached"
  column of the Rust table corresponds to "update p0" here, and "evolve,
  worst" to "update p31".
- Leaves. Rust has LMS, slot-indexed LMS and XMSS, and the SLH-DSA cc-9,
  bb-18 and aa-1 sets; this work has Falcon-512, which the Rust prototype
  does not. Falcon-512 is the smallest stateless option measured anywhere
  in the two experiments: 1755 bytes, 38 us verification, 176 us signing,
  at the price of a 5 ms leaf key generation and the caveats above.

## What the numbers say

For the lattice slot, ML-DSA-44 over the hashed compact sum verifies faster
than today's Ed25519 KES (26 against 43 us) and signs in 65 us, at 3924
bytes and a 4 ms key generation. Falcon-512 halves the size again at equal
verification cost, with slower signing and a 0.4 s key generation, but it
is not a shippable instance as built. For the hash-based slot, bb-6
verifies in 59 us at 3584 bytes with no signer state, and pays 48 ms per
signature and 1.1 s per key. The stateful mock is the slowest on every row
that a pool pays. It would need an evolution cache and a faster leaf design
before it could be considered; what it offers in return is 2756 bytes.

## Reproducing

The benchmark suite is included in the current `pq-kes` checkout of
`cardano-base`. No branch change is needed. From the repository root,
initialize the pinned submodule revision:

```sh
git submodule update --init external/cardano-base
cd external/cardano-base
```

Native dependencies: IOG's libsodium fork, libblst 0.3.14 or later,
libsecp256k1 (see the package's `cabal.project`). These commands rerun the suite on the current source; the tables above
contain the recorded measurements from 2026-09-29. Build the portable
variant and the optimized one into separate build directories; the
optimized one needs a CPU with AVX2, BMI2 and FMA:

```sh
cabal build --builddir=dist-portable cardano-crypto-class:bench:bench cardano-crypto-class:test:tests
cabal build --builddir=dist-native -f pq-native-backends cardano-crypto-class:bench:bench cardano-crypto-class:test:tests
```

Benchmark rows are selected by prefix; `--csv` writes Criterion's output:

```sh
BENCH=$(cabal list-bin --builddir=dist-native cardano-crypto-class:bench:bench)
$BENCH -m prefix "DSIGN/Ed25519" "DSIGN/MLDSA44" "DSIGN/Falcon512" "DSIGN/SlhDsaBb6" --csv dsign.csv
$BENCH -m prefix "KES/Sum6KES" "KES/CompactSum6KES" "KES/HashedCompactSum6KES" --csv kes.csv
$BENCH -m prefix "KES/HashedCompactSum6KES XmssMock" --csv xmss.csv   # 10 to 30 minutes
```

Tests run with `cabal test cardano-crypto-class:test:tests`, or directly
from the binary with hspec's `--match`. The XMSS mock's own test groups
take about a quarter of an hour and sit behind the flag
`-f stateful-mock-tests`.

Cabal does not recompile C objects when only C flags change; after
changing flags, remove the package's `cache` directory under the build
directory and check the object with `nm` before measuring.

## Open items
- An evolution cache in the composition, which the stateful leaf needs and
  the others do not; it changes the node's key-file format.
