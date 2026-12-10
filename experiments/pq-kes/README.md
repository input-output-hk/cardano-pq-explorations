# pq-kes

Rust prototype of post-quantum key-evolving signatures (KES) for
[PQ-PRAOS](../../reports/PQ-PRAOS.md). It combines period signing schemes
with the Malkin–Micciancio–Miner (MMM) sum composition, a binary tree of
period signing keys, over 64 KES periods. The Ed25519 baseline
reproduces mainnet's 448-byte `Sum6KES` signatures.

The prototype implements ML-DSA-44, SLH-DSA with reduced-budget, LMS and XMSS under the KES composition. We introduce two leaf-agnostic optimizations: the hashed-pk wrapper (`HashedCompactSum6`) and the KES evolution cache. We also implement experimental slot-indexed variants, including cached slot-XMSS.

## Run

Run these commands from `experiments/pq-kes/`:

```sh
# Baseline and hash-based schemes, including the RFC 8554 LMS test vector
cargo test --release

# Include ML-DSA-44 and use SHA-256 for XMSS
cargo test --release --features 'mldsa sha2'

# Signature sizes and candidate timings with the same features
cargo bench --features 'mldsa sha2'
```

LMS and slot-XMSS always use SHA-256. The `sha2` feature selects SHA-256
for the other XMSS implementations. Full-size slot-indexed tests and
[benchmark commands](implementation.md#running-and-testing) are in the
implementation guide.

## Main results

ML-DSA-44 and reduced-budget SLH-DSA bb-6 are the main report candidates.
Cached slot-XMSS reduces signature size and evolution time with experimental
parameters. Counter-indexed LMS/XMSS measurements remain for comparison;
the report excludes these schemes because counter loss or rollback can
cause one-time key reuse.

All rows below use `HashedCompactSum6`. Timings use one
thread in optimized Rust builds with SHA-256 acceleration. The cached
slot-XMSS row comes from a separate run; the detailed measurements record
the build settings and sampling methods.

| Period scheme | Signature | Sign | Verify | Evolve, cached |
|---|---:|---:|---:|---:|
| ML-DSA-44 | 3924 B | 279.4 µs | 86.4 µs | 111.7 µs |
| SLH-DSA bb-6 | 3584 B | 46.0 ms | 39.5 µs | 24.9 ms |
| LMS W=4 | 2756 B | 33.1 µs | 31.5 µs | 65.1 ms |
| Cached slot-XMSS (experimental) | 1192 B | 5.31 ms (11.15 ms with subtree generation) | 8.68 µs | 4.00 µs |

Evolution timings use the KES evolution cache. Cached slot-XMSS also
retains future periods' public upper trees; lower-subtree reconstruction
is included in signing time. These caches preserve public keys and
signature bytes. Initial key generation and cache reconstruction still
require computing the period trees.

## Limitations

These timings compare Rust prototypes. A deployment choice requires timing
and locked-memory measurements in `cardano-base`.

SLH-DSA bb-6 uses published but non-standard parameters with limited
headroom above its signing budget. Slot-XMSS's 16-byte hashes and target-sum
encoding are experimental. LMS and SHA-256 XMSS verification are checked
against independent test vectors; this does not validate slot-XMSS or the
KES seed schedule. The KES composition itself is not a standardized scheme.

Stateful signers must persist signing progress and erase obsolete secrets.
The prototype provides no disk persistence, rollback protection or locked
secret memory. Public caches need not be stored and can be rebuilt from
saved key state after a restart.

## Documentation

| Document | Contents |
|---|---|
| [Implementation and assurance](implementation.md) | Run commands, source layout, constructions, slot-indexed API, saved state, conformance and secret erasure |
| [Candidate measurements](measurements.md) | Candidate results, cache comparisons, memory use and benchmark methods |
