# Candidate measurements

[Back to the experiment README](README.md). This document compares all
measured constructions, including cached slot-XMSS. Benchmark methods,
cache benchmarks are collected below. Design, API details
and [run commands](implementation.md#running-and-testing) are in
[implementation.md](implementation.md).

## Measurements

Measurements use the same Intel Core i7-1260P laptop (16 logical CPUs),
Rust 1.95.0 and optimized builds. SHA-256 uses hardware SHA-NI through the
`sha2` feature. The cached slot-XMSS and keygen comparison runs used the
balanced power profile without fixing CPU frequency. Timings exclude
persistence.

Key generation covers 64 KES periods. Timings use one thread unless marked
otherwise. The hash-based rows use SHA-256; the measurements come from
separate runs described under [benchmark methods](#benchmark-methods). The
two bold rows are the main report candidates.

The evolution columns compare configurations without and with public caches.
The KES evolution cache retains period public keys and internal hashes.
Cached slot-XMSS additionally retains future periods' public upper trees,
with lower-subtree reconstruction included in signing time.

| construction                      | signature | sign     | verify   | keygen   | evolve, worst | evolve, cached |
| --------------------------------- | --------- | -------- | -------- | -------- | ------------- | -------------- |
| Ed25519 / Sum6 (today)            | 448 B     | 11.6 us  | 24.6 us  | 755.4 us | 389.5 us      | 11.0 us        |
| Ed25519 / HashedCompactSum6       | 288 B     | 12.3 us  | 25.8 us  | 739.6 us | 386.8 us      | 11.8 us        |
| ML-DSA-44 / Sum6                  | 5364 B    | 289.8 us | 87.7 us  | 7.2 ms   | 3.7 ms        | 112.7 us       |
| ML-DSA-44 hashed / Sum6           | 4116 B    | 279.0 us | 86.8 us  | 7.3 ms   | 3.7 ms        | 113.7 us       |
| **ML-DSA-44 / HashedCompactSum6** | 3924 B    | 279.4 us | 86.4 us  | 7.2 ms   | 3.7 ms        | 111.7 us       |
| ML-DSA-44 / Merkle6               | 3924 B    | 293.8 us | 85.9 us  | 7.1 ms   | 115.3 us      | -              |
| LMS W=4 / Sum6                    | 2940 B    | 32.7 us  | 31.2 us  | 4.1 s    | 2.1 s         | 64.1 ms        |
| LMS W=4 / HashedCompactSum6       | 2756 B    | 33.1 us  | 31.5 us  | 4.2 s    | 2.1 s         | 65.1 ms        |
| LMS W=8 / Sum6                    | 1884 B    | 247.4 us | 255.1 us | 32.6 s   | 16.6 s        | 472.8 ms       |
| LMS W=8 / HashedCompactSum6       | 1700 B    | 269.9 us | 258.0 us | 32.2 s   | 16.7 s        | 515.4 ms       |
| SLH-DSA cc-9 / Sum6               | 3456 B    | 75.5 ms  | 40.0 us  | 12.7 s   | 7.5 s         | 199.3 ms       |
| SLH-DSA cc-9 / HashedCompactSum6  | 3296 B    | 75.2 ms  | 41.1 us  | 12.8 s   | 6.4 s         | 199.4 ms       |
| **SLH-DSA bb-6 / HashedCompactSum6** | 3584 B | 46.0 ms  | 39.5 us  | 1.6 s    | 805.0 ms      | 24.9 ms        |
| SLH-DSA bb-18 / HashedCompactSum6 | 3856 B    | 33.6 ms  | 64.9 us  | 799.8 ms | 402.5 ms      | 12.5 ms        |
| SLH-DSA aa-1 / HashedCompactSum6  | 4272 B    | 5.5 ms   | 74.2 us  | 198.8 ms | 111.2 ms      | 3.3 ms         |
| slot-XMSS h17 / HashedCompactSum6 | 1192 B | 5.4 ms | 8.0 us | 29.21 s (8 threads) | 14.70 s (8 threads) | 2.5 s |
| Cached slot-XMSS h17, lower h8 / HashedCompactSum6 | 1192 B | 5.31 ms (11.15 ms with subtree generation) | 8.68 us | 28.66 s (8 threads) | 14.23 s (8 threads) | 4.00 us |
| slot-XMSS 7+10 / HashedCompactSum6 | 1888 B   | 5.4 ms   | 14.2 us  | 156.6 ms | 79.2 ms       | 2.5 ms         |
| slot-XMSS 10+7 / HashedCompactSum6 | 1888 B   | 5.5 ms   | 14.2 us  | 1.38 s   | 640.1 ms      | 20.3 ms        |
| slot-XMSS 12+5 / HashedCompactSum6 | 1888 B   | 5.4 ms   | 14.9 us  | 5.0 s    | 2.5 s         | 78.8 ms        |
| slot-LMS h17 W=4 / HashedCompactSum6 | 2980 B  | 32.7 us  | 32.3 us  | 527.1 s  | 262.9 s       | 8.3 s          |
| slot-LMS/192 h17 W=4 / HashedCompactSum6 | 1908 B | 24.0 us  | 27.0 us  | 394.7 s  | 198.6 s       | 5.9 s          |
| slot-LMS/128 h17 W=4 / HashedCompactSum6 | 1092 B | 16.7 us  | 15.7 us  | 262.0 s  | 133.8 s       | 4.0 s          |
| XMSS / Sum6                       | 2948 B    | 98.8 us  | 116.1 us | 13.7 s   | 6.9 s         | 214.4 ms       |
| XMSS / HashedCompactSum6          | 2756 B    | 99.9 us  | 115.2 us | 13.7 s   | 6.9 s         | 214.4 ms       |
| XMSS, single tree                 | 2692 B    | 104.0 us | 109.7 us | 13.8 s   | 55 ns         | -              |

For the two height-17 one-tree rows, evolve-worst measures regeneration of
32 period keys at the period 31-to-32 boundary, without the KES evolution
cache or retained future upper trees. It excludes the rest of `update()`.
The cached slot-XMSS evolve-cached figure measures `update()` alone.
Eight-thread key generation and regeneration
figures are single observations; they do not establish a speed difference
between the two one-tree implementations.

## Candidate tradeoffs

### Main candidates

- `ML-DSA-44 / HashedCompactSum6`, the lattice candidate: 3924 B at 86 us, a
  stateless leaf with none of the counter obligations, and millisecond
  boundaries with no cache needed. The composition structure is what
  `cardano-base`'s `CompactSumKES` already has; the committed base case (our
  hashed-pk wrapper) is new, and it is what those 3924 B depend on, since the
  raw-embedding base would give 5204.
- `SLH-DSA bb-6 / HashedCompactSum6`, the hash-based candidate: hash-only
  assumptions and no within-period signing counter, 3584 B, 40 us verification, 1.6 s
  keygen, 46 ms signing (the FORS instance per header). Two caveats the
  lattice row does not carry: the parameter set is published ([FD24]) but
  not standardized, and its overuse headroom is the thinnest of the three
  SLH-DSA sets measured (112 bits hold to ~5,000 signatures per period,
  against ~13 expected).

Cached slot-XMSS is a promising alternative with 1192 B signatures,
compared with 3584 B for SLH-DSA bb-6, and a mean key evolution time of
4.00 µs.
Deployment still requires security proofs covering the concrete
construction and its experimental parameter choices.

### Reduced-budget SLH-DSA

The SLH-DSA rows are a third kind of leaf: hash-only assumptions like LMS,
stateless like ML-DSA. A few-time SLH-DSA instance sized for 2^10 signatures
([FD24] Appendix C sets, see `../pq-sphincs/PARAMETERS.md`) is many-time
within a period without a counter, because the message digest picks the
hypertree leaf and FORS instance pseudorandomly. That removes the whole
counter discipline the LMS row carries (durable advance before signing, the
fsync on the block path, `keygen_at(spent)` when rebuilding from the compact
form, the burned-leaf recovery), and overuse degrades security gradually
instead of enabling forgery; two headers in one slot cost nothing. The price
is per-signature work: the FORS instance is specific to the selected
hypertree leaf, so it cannot be pre-built, and signing costs 5.5-75 ms (aa-1
to cc-9) against 33 us for LMS, even with the top tree cached. Sizes run
from just above LMS to just above ML-DSA (3296-4272 B). Verification is
Ed25519-class (40-65 us). Key generation is 0.8 s for bb-18 and 1.6 s for
bb-6, better than LMS's 4.2 s; cc-9's single 2^12-leaf tree per period costs
12.8 s. The sets trade signature bytes for few-time-tree depth, which is
signing time: cc-9's 12x headroom and 75 ms signing buy the smallest
witness; bb-18 signs in 34 ms with 75x headroom for 560 B more; bb-6 sits
between with the thinnest headroom (5x); and aa-1 (Table 36, the 10^5-hash
signing bound) shows the far end, 5.5 ms signing and a 0.2 s keygen at 4272
B, above the ML-DSA row, with 6x headroom. Whether tens of milliseconds on
the block-production path is acceptable is a `cardano-base` question: these
figures assume SHA-256 with the SHA extensions (the Rust `sha2` crate),
while `cardano-base`'s SHA-256 currently comes from cryptonite's portable C,
several times slower on this workload, so a PQ KES binding would need its
own accelerated hash and a single native call per signature; what the row
settles is that a stateless hash-based KES leaf exists at ML-DSA-class size
with Ed25519-class verification.

### Slot-indexed XMSS

The slot-XMSS rows use a Merkle tree of one-time keys per
period indexed by slot offset, so the one-time key is selected by the
header's slot and the counter of the LMS/XMSS rows becomes a monotonic
last-signed-slot guard. The one-time scheme is the target-sum WOTS+C of
[DKKW25] at 16-byte hashes (the leanEthereum XMSS note's parameters, our
SHA-256 instantiation): 42 chains of 7 steps whose digits must sum to 195,
the checksum replaced by a ~2^15 grind on a randomizer, which we derive
deterministically from the secret, the slot and the message so that
re-signing a header reproduces the signature and only a different header at
the same slot is a reuse (the guard refuses it). Compared with
counter-indexed LMS, these signatures are smaller and faster to verify: 1192
B and 8.0 us for the flat 2^17 tree, 1888 B and 14.2 us for the two-tree
hypertree, against 2756 B and 32 us for LMS. Signing is the grind, about 5.5
ms per header in every shape, plus the window step when the header is the
first in its window (the block of slots one subtree covers): building the
subtree and the top layer's signature on its root, a deterministic grind on
a fixed message done once per window. A pool's ~13 headers per period nearly
always open a fresh window, so the window step is in practice a per-header
cost, and the height split sets it: 23.1 ms for 7+10 (windows of 1,024
slots), 6.7 ms for 10+7 (128 slots), 6.8 ms for 12+5 (32 slots). The rest of
the work moves the other way, a 2.5 ms boundary and 0.16 s keygen for 7+10,
20.3 ms and 1.3 s for 10+7, 78.8 ms and 5.0 s for 12+5. Every split computes
the same 2^17 one-time keys per period, but a pool only ever builds the ~13
windows it signs in, so 10+7 is the preferred two-tree split: the cheapest
worst header (12 ms) and the least work per period (13 window steps plus the
boundary, about 107 ms, against about 300 ms for 7+10 and 170 ms for 12+5),
for a 1.3 s keygen once per 90 days. A signer that calls `prepare` when the
slot clock enters a window pays only the grind per header. Key generation
separates the shapes: the flat tree builds 64 × 2^17 one-time keys up front.
Eight-thread generation takes 29.21 s, and worst-boundary regeneration takes
14.70 s without either evolution cache. With only the KES evolution cache,
rebuilding the next period tree still takes 2.5 s on one thread. Retaining
future public upper trees reduces this boundary work further, as described
below. The signer remains stateful: its saved key must preserve the
last-signed slot. A restart in a later slot selects a fresh key if the node
signs only for the current slot; a same-slot restart must not permit
duplicate signing. Producers must not share a signing key or restore an
obsolete key state. Assurance is the weakest on the table: a peer-reviewed
encoding with a Lean4-checked 127-bit ROM proof for the XMSS note's
instantiation, but no standard, no second implementation, and a hash
instantiation of our own.

### Cached one-tree slot-XMSS

`CachedSlotXmss<8>` with `CachedSum` and `RetainPublic` preserves the
full-tree public key, 968 B leaf signature and 1192 B complete signature. It
retains the public upper trees for all remaining periods and one 2^8-leaf
lower subtree. A period update installs the retained upper tree; signing
builds a lower subtree only when the requested slot is outside the cached
one. A period with no signatures needs no lower-subtree build.

In the [lazy-signing
run](#lazy-lower-subtree-generation-during-signing),
mean evolution time is 4.00 µs across 189 updates on three keys. Signing
averages 11.15 ms when it builds a subtree and 5.31 ms when the subtree is
cached; verification averages 8.68 µs. Both signing cases include the
variable target-sum search and use different slots, so subtracting them does
not isolate reconstruction time. Infrequent signing is more likely to incur
the subtree build.

The signer uses 1.081269 MB of allocated Rust heap initially and 1.089829 MB
with a lower subtree cached (1 MB = 1,000,000 bytes). These are separate
allocation measurements, excluding inline values, allocator bookkeeping,
thread stacks and allocations outside Rust's global allocator. Public caches
need not be persisted, but loading saved key state rebuilds them. All 64 ×
2^17 leaves are still computed during initial key generation. Caching
changes storage and scheduling, not the experimental hash width or
target-sum encoding's assurance.

### Slot-indexed LMS

The slot-LMS rows are the same slot-indexed leaf built from RFC 8554
machinery: stock LM-OTS (W = 4) and LMS hashing in a height-17 tree, the
height being the one non-RFC choice (it carries a private-use typecode), at
three hash widths: RFC 8554's 32 bytes, RFC 9708's SHA-256/192 (24 bytes, a
published parameter set since January 2025) and the 16 bytes slot-XMSS runs
at, which no LMS standard defines. They settle two things. First, the gap
between the slot-XMSS and slot-LMS rows is parameters, not schemes: the two
are the same Merkle-tree-over-Winternitz-chains object, and at the same
16-byte width LMS is 100 B *smaller* (1092 B against 1192 B: 35 four-bit
chains with a checksum beat 42 three-bit target-sum chains on bytes), signs
about 300x faster (17 us against 5.4 ms, there being no grind), verifies at
half the speed (16 us against 8.0 us: 35 chains of up to 15 steps walk ~260
hashes where the target-sum code's 42 chains of 7 walk 99) and costs 1.6x
the keygen in the single-thread measurements (262 s against 162 s,
562 against 337 hashes per leaf). What the target-sum encoding buys, then,
is verification cost and a little keygen, paid for with a per-signature
grind and a non-standard scheme. Second, the price of slot-indexing LMS is
entirely key generation: signing and verification stay at LMS speed at every
width, the signature grows only by the extra path levels, but every one of
the 2^17 slots gets a one-time key whether the pool wins it or not, so a key
costs 262-534 s to generate and a period boundary 4-8 s even with the
evolution cache, against 3.8 s and 60 ms for the counter-based row. The
24-byte row is the standards-conformant middle: 1908 B at 24 us / 27 us with
RFC 9708's own parameters, everything but the tree height inside a published
RFC. A two-layer shape (a 2^7 top tree over 2^10-leaf subtrees built on
first use, RFC 8554's own HSS construction) would bring keygen back to the
counter row's level at roughly one extra LMS signature per header.

### Counter-indexed schemes and public-key commitments

These measurements remain for comparison. The Praos report excludes
counter-indexed LMS/XMSS because losing or rolling back the signing counter
can reuse a one-time key and enable forgery.

**Among the counter-indexed shapes, LMS W = 4 improves on XMSS.** Within
XMSS, the sum-composition leaf beats the single tree: its authentication
path is 10 levels instead of 16, so the standards-faithful arrangement is
also the faster one. LMS then does the same job at a quarter of the hash
count, one 55-byte SHA-256 compression per chain step against robust XMSS's
four calls and one hash in place of the 66-call L-tree. A notation trap: the
two RFCs measure the Winternitz parameter differently, XMSS counting
positions per chain (w = 16) and LMS counting bits per digit (W = 4), so LMS
W = 4 is the _same_ 16-position geometry as XMSS w = 16, and W = 8 is the
256-position setting XMSS notation would call w = 256. At W = 4 that is
XMSS's bytes with verification 3.7x faster and keygen 3x cheaper, plus a
published vector behind the verifier; the cost is a ROM proof rather than
XMSS's standard-model reduction, the choice FIPS 205 also made. W = 8 trades
the speed back for size, 1700 B compact, the smallest counter-indexed row,
at ~255 us message-dependent verification and 33 s keygen.

**For ML-DSA, hashing the leaf public key is the improvement; the tree
carrying it is secondary.** All four lattice rows sign and verify
identically, so only bytes differ: 5364 plain, 4116 with the wrapper, 3924
hashed-compact, equal to the Merkle candidate, which is thereby subsumed
(the equality is asserted in tests). The wrapper's break-even is exact: it
wins when the leaf public key exceeds 64 B, so ML-DSA clearly, XMSS a wash,
Ed25519 and LMS slightly negative. §2b now presents the lattice candidate
this way, the sum over a committed leaf, with the separate Merkle tree
dropped.

**Counter-indexed LMS is smaller and faster to verify than ML-DSA.** LMS W =
4 hashed-compact is 1168 B smaller than the best lattice row and verifies
2.7x faster. ML-DSA retains a stateless leaf and cheaper key generation and
evolution; counter-indexed LMS requires durable signing state.

## Composition and signing state

### Signature layout

Three kinds of row. `Sum6` is the plain composition, with `hashed` marking
the pk-commitment wrapper applied to it. `HashedCompactSum6` carries one
32-byte sibling per level instead of a pair, the own side recovered
bottom-up, which is the design of `CompactSumKES` (`cardano-base`'s compact
composition, implemented but not deployed); what is ours is the base case,
where the leaf's public key _is_ a 32-byte commitment that recovery
recomputes; in comparison, `CompactSingleKES` embeds and returns the raw
key. The two coincide in size for a 32-byte key, which is why the Ed25519
row matches 288 B, and diverge for large keys, where a raw-embedded design
would leave the innermost sibling at full size (5204 B for ML-DSA against
3924 here). Each compact row is its `Sum6` neighbour minus 160 to 192 B
(minus 1440 for raw ML-DSA) at unchanged speed.

The Ed25519 compact row reproduces the 288 B of `cardano-base`'s
`CompactSum6KES`, implemented there but never deployed: mainnet runs the
plain composition, as the Conway CDDL's 448-byte `kes_signature` attests
(size, not bytes: our commitment adds a hash layer its format lacks). The
compact ML-DSA row equals the Merkle candidate exactly, which is the
subsumption argument below made concrete; LMS W=8 compact at 1700 B is the
smallest signature among the counter-indexed candidates.

On the evolution columns: the compact rows' cached cell is measured through
`CachedSum` over the hashed leaf, whose tree _is_ the compact tree; its
`sign_compact` emits the compact wire format from the cache, byte-identical
to `HashedCompactSum` per period
(`compact_signatures_match_the_compact_composition` in
`tests/sum_cached.rs`). The single tree and the Merkle candidate keep their
public structures by construction, so the worst column already shows their
uniform boundary (a seed hash and one leaf keygen respectively) and a cache
adds nothing.

Every size is asserted in a test rather than read off this table, and the
arithmetic is in the open: `4 + 32 + 2144 + 16 * 32` for the single tree,
`2500 + 2 * 64 + 5 * 2 * 32` for the sum over XMSS, RFC 8554's `4 + (4 + 32
+ p * 32) + 4 + 320` inside the same wrapper for the LMS rows, `2420 + 1312
+ 6 * 32` for the Merkle tree, `2420 + 2 * 1312 + 5 * 2 * 32` for the sum
over ML-DSA, and the compact law `|sig'| + |pk'| + 6 * 32` for every
HashedCompactSum6 row. The Ed25519 row reproducing mainnet's 448 B exactly
is what makes the rest believable, since they all come from the same code
with the leaf or the tree swapped.

### Durable signing state

Counter-indexed LMS and XMSS require durable signing state. Every signature
spends a one-time key, and signing two different messages with the same leaf
reveals enough chain values to forge: reuse is hot-key compromise. The index
of the next unspent leaf is therefore security-critical state, and it is
reconstructible from nothing. A pool signs a header per block it attempts,
including headers that lost slot battles or were orphaned, which diffused
their signatures without leaving a chain record, so chain state only
lower-bounds the count, and a lower bound is the unsafe direction. A
production signer must advance the counter durably before signing, so that a
crash burns a leaf rather than reusing one. Durably means `fsync` (or
`fdatasync`), not just `write`: a plain write lands in the kernel's page
cache and returns immediately, which survives a process crash but not a
power loss or kernel panic, and a machine that loses the counter update
while its already-broadcast signature survives in the network's hands
re-signs a spent leaf on recovery. Waiting for the disk to confirm costs 0.1
to 10 ms and lands on the block-production path, but it is rare and small:
only when a block is authored, ~13 times per 36 h for a saturated pool (one
at the ~0.2% stake cap past which rewards stop growing, the largest
economically rational size), and at most 1% of the one-second slot in which
the block must be built, signed and released. The discipline is cheap. The
field this adds to the key format has precedent (the `kes` crate's 4-byte
period), but unlike the period it is derivable from nothing on-chain. If the
counter store is lost outright, Praos supplies the recovery bound: the node
can recompute its own leader schedule for the elapsed part of the period,
and its elected-slot count plus a margin bounds the signatures it could have
made, an expected ~13 burned leaves out of 1024. Ed25519 and ML-DSA leaves
sign statelessly and have none of this surface. It is the qualitative price
of the hash-only assumption, and it belongs in the op-cert design note.

### Key evolution and caching

Public caching reduces work at period boundaries. In the sum composition as
`cardano-base` and the `kes` crate implement it, a key stores only a seed
and a vk pair per level, so crossing the boundary at level `k` regenerates a
whole subtree: nothing retained can rebuild the pending vk pairs short of
every leaf. For the counter-indexed rows, the worst-boundary column measures
what that means on the forging node, the one machine in a pool's deployment
that holds the hot keys and signs blocks when a slot is won (Cardano's term
for block production is forging; relays hold no keys and one pool has
exactly one forger, since running two is how you equivocate): 2.1 s at LMS W
= 4, 6.8 s over XMSS, 16.6 s at W = 8, against an expected block interval of
20 s, landing synchronously at a slot boundary known in advance, once per 36
hours. A pool elected near a boundary would miss its block. Everything being
regenerated is public and derivable from seeds the key already stores, and
`sum_cached.rs` retains it: evolution becomes one period-tree keygen at any
boundary, the cached column's 65 ms to 520 ms, and evolving ahead of the
known boundary slot removes even that from the signing path. Signatures stay
byte-identical to the plain composition, checked per period in
`tests/sum_cached.rs`, and the cache never needs serializing: `CompactKey`
follows the `SumKES` key layout with added leaf progress, and `load`
rebuilds the cache at startup by regenerating pending subtrees from their
stored seeds, at most one keygen-equivalent once per process (measured 13.8
s at period 1, shrinking to 6.5 s by period 32), in ordinary non-mlocked
memory.

For cached slot-XMSS, retaining future upper trees removes their
reconstruction from the boundary. The 4.00 µs update excludes lower-subtree
building, which is charged to signing. The cache does not remove initial key
generation or restart reconstruction costs.

## Benchmark methods

### Candidate benchmarks

The candidate benchmarks used the `mldsa` and
`sha2` features at the deployment geometry of
64 periods. The hash-based rows use SHA-256; see below for Blake2b. Sign and
verify are averaged over 200 iterations; keygen and the worst boundary are
single-shot; the cached boundary is uniform, so a short average suffices.
The slot-XMSS and window-step measurements use the explicit-slot API. The
uncached rows retain those signing, verification and evolution-cache
results. The one-tree keygen and evolve-worst cells and the 10+7 keygen cell
use the later comparison runs below. Other rows retain their earlier
measurements. See [candidate benchmark commands](implementation.md#candidate-benchmarks)
to run the full set of benchmarks, slot-XMSS alone or the window-step benchmark.

### Two-tree window costs

The uncached slot-XMSS sign column averages 200 consecutive slot offsets in
a prepared window. The window step, measured at 50 windows spread over the
period in the window-step benchmark, is 23.1 ms for 7+10, 6.7 ms for 10+7 and 6.8 ms
for 12+5; signing one header in each prepared window is 5.4, 5.5 and 5.7 ms,
verified outside the timed section. The report's sign column gives the two
as a range, grind alone to grind plus window step. These figures replace the
earlier sparse-signing measurements, which timed the same work as one
operation.

### Lazy lower-subtree generation during signing

This run measures signing with lower subtrees generated on demand. It
makes no explicit preparation calls.
Evolution times `update()` alone; signing generates the requested lower
subtree if it is absent. This avoids preparing unused subtrees when signing
slots are sparse, or when a period has no signatures.

The run uses lower height 8 (256 slots per subtree). Key
generation uses eight runtime-selected threads; all other operations use
one thread.

| Operation | Samples | Mean | Median |
|---|---:|---:|---:|
| Generate 64-period key | 3 | 28.26 s | 28.37 s |
| Evolve key | 189 | 4.00 µs | 1.80 µs |
| Sign, including lower-subtree generation | 576 | 11.15 ms | 9.36 ms |
| Sign, lower subtree already cached | 192 | 5.31 ms | 3.22 ms |
| Verify complete compact signature | 192 batches of 100 | 8.68 µs | 8.58 µs |

Each key traverses all 63 boundaries. Slot 0 builds the first lower subtree;
slot 255 reuses it. Slots 256 and 129599 each build another subtree, skipping
unused subtrees. The fixed pattern measures both signing cases; it does not
estimate a deployment cache-hit rate. Both rows include the variable
deterministic target-sum search and use different slots, so their difference
does not isolate subtree-generation time. Evolution has a 27.00 µs 95th
percentile and a 30.86 µs maximum.

The first key matched the rebuilding reference's root and all 256 signature
byte strings across 64 periods. All three keys produced 1,192 B signatures,
verified successfully and rejected wrong periods, slots and messages.
Memory figures come from the earlier allocation run: 1.081269 MB before
signing and 1.089829 MB with the current lower subtree cached
(1 MB = 1,000,000 bytes). These figures include vector storage but exclude
inline values, allocator bookkeeping, thread stacks and allocations outside
Rust's global allocator. Memory measurements were separate from timing runs.
Earlier configurations are summarized below.

### Serial and parallel key generation

The serial and parallel comparisons each generate one complete 64-period
key per variant from seed `[107; 32]`, in the order shown.
Signing, verification and key destruction are outside the timers.

| Variant | Serial run, 1 thread | Parallel comparison | Threads in parallel comparison |
|---|---:|---:|---:|
| One-tree, height 17 / HashedCompactSum6 | 171.23 s | 29.21 s | 8 |
| Cached one-tree, lower height 8, RetainPublic | 170.36 s | 28.66 s | 8 |
| Two-tree, heights 10 and 7 / HashedCompactSum6 | 1.30 s | 1.38 s | 1 |

These are single observations, not means, and do not establish a speed
difference between the two one-tree implementations. The main comparison
uses the parallel-run figures. The 28.26 s cached keygen mean above comes
from a separate three-key run. The candidate benchmarks measured
162.1 s keygen and 83.2 s worst-boundary regeneration for serial full-tree
slot-XMSS; the slot-LMS analysis uses those earlier figures.

Full and cached one-tree roots and signature bytes matched. Both tree
structures verified with unchanged 1192 B and 1888 B signature sizes.
Parallel one-tree key generation computes independent leaf public keys
within each period, preserving global indices; periods remain sequential.
The full-tree implementation builds parent nodes serially, while each
cached worker builds temporary lower subtrees and retains only their
roots. Two-tree key generation remains serial. Tests cover uneven worker
splits and restoration of the last-signed-slot guard.

### Parallel worst-boundary regeneration

This run regenerates the right 32-period half-key at the period 31-to-32 boundary,
using the pending seed derived from `[107; 32]`. Both variants use eight
workers within each period; periods are built sequentially. Neither uses
the KES evolution cache or retained future upper trees. The cached-tree
variant uses lower height 8.

| Variant | Threads | Regenerate 32-period half-key |
|---|---:|---:|
| One-tree, height 17 / HashedCompactSum5 | 8 | 14.70 s |
| Cached one-tree, lower height 8 / HashedCompactSum5 | 8 | 14.23 s |

Each value is one timed regeneration. It excludes signing, verification,
key destruction and the rest of `update()`. These observations do not establish a
speed difference between implementations. The retained-cache update of
4.00 µs is a separate configuration that needs no such regeneration.

Regenerated roots and signatures matched at slots 0, 256 and 129599.
Verification accepted the correct period and rejected the wrong one.
Signatures for the 32-period subtree are 1160 B; the final KES level
adds 32 B, giving a complete signature of 1192 B.

### Thread-count and subtree-height benchmarks

These benchmarks used no `RUSTFLAGS` and the `intel_pstate` powersave governor.
Slot-XMSS uses SHA-256 and the KES
composition uses Blake2b commitments. Memory figures use decimal MB.

| Keygen threads | Generate one period, median |
|---:|---:|
| 1 | 2.542 s |
| 2 | 1.324 s |
| 4 | 0.746 s |
| 8 | 0.393 s |
| 16 | 0.300 s |

The serial full-tree reference took 2.480 s per period. Caching reduces
retained memory but still computes every leaf to obtain the root.

The following benchmark uses the default `CachedSum` policy: it retains the
KES public tree but not future periods' upper trees. Both evolution
columns use eight keygen threads and no advance preparation. Worst
evolution regenerates one 32-period half-key; cached evolution averages
eight actual updates, each generating a period tree. Neither timer
includes preparation of the signing slot's lower subtree.

| Lower height | Slots per subtree | Retained node data | Prepare subtree, median | Prepared sign, median | Uncached-subtree sign, median | Evolve, worst (8 threads) | Evolve, cached (8 threads) |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 7 | 128 | 0.036832 MB | 3.22 ms | 4.87 ms | 6.66 ms | 14.39 s | 437 ms |
| 8 | 256 | 0.024544 MB | 5.18 ms | 3.80 ms | 8.75 ms | 14.05 s | 440 ms |
| 10 | 1,024 | 0.036832 MB | 23.77 ms | 4.50 ms | 25.81 ms | 14.15 s | 445 ms |
| 12 | 4,096 | 0.132064 MB | 85.15 ms | 3.99 ms | 89.32 ms | 14.27 s | 798 ms |

Each split uses three deterministic keys, 192 prepared signatures,
24 preparations and 24 lazy transitions. Verification uses 24 batches of
100 calls; per-call time is the median batch time divided by 100. Keygen
medians use three calls. Height 12's cached updates span 437–993 ms, so
this pass does not establish an intrinsic timing difference between splits.
Prepared signing and verification perform the same hash work at each split;
signing includes the variable deterministic target-sum search.

The full tree retains 4.194288 MB of node data. Heights 8 and 9 minimize
node payload, but height 9 was not timed. Height 7 uses 0.012288 MB more
than height 8 and rebuilds half as many leaves per transition. At height 8
and eight threads, mean signing was 5.22 ms and leaf verification 7.56 µs.
The complete-key and advance-preparation measurements were separate
single-key runs.

### Retained upper trees and eager preparation

The earlier retained-upper-tree run measured `update()` separately from
lower-subtree generation. The default-policy mean covers eight updates;
the retained-policy mean covers 189 updates across three keys. Evolution
runs on the calling thread; key generation uses eight threads.

| Measurement | Outer KES tree cached, default policy | Future upper trees also retained |
|---|---:|---:|
| Update only, mean (lower-subtree rebuild excluded) | 440 ms | 2.21 µs |
| Initial signer heap, with current lower subtree | 0.029845 MB | **1.089829 MB** |
| Serialized KES signature | 1,192 B | **1,192 B** |

The retained update median was 1.92 µs, with a 3.64 µs 95th percentile
and 27.51 µs maximum. This includes seed evolution, restoring the signer
from public data, checking its committed key and dropping the spent key.
It excludes lower-subtree preparation and signing. The later lazy-signing
run supplies the main table's 4.00 µs mean.

| Retained variant, three complete keys | Mean | Median |
|---|---:|---:|
| Generate 64-period key | 28.19 s | 28.15 s |
| Prepare current lower subtree | 5.61 ms | 5.54 ms |
| Sign with lower subtree prepared | 5.93 ms | 3.98 ms |
| Sign including a lower-subtree transition | 11.61 ms | 9.67 ms |
| Verify complete compact signature | 9.23 µs | 9.20 µs |

This run used 192 preparations, 384 signatures per signing row and
192 verification batches of 100 calls. It predates the runtime thread-count
API. Regression tests cover forwarding the runtime setting, changing it
on reload and full-height equivalence.

A separate eager-preparation run times `update()` and `prepare_slot(0)`
together, including the next period's first 256-leaf lower subtree:

| Operation | Samples | Mean | Median |
|---|---:|---:|---:|
| Generate 64-period key | 3 | 28.48 s | 28.48 s |
| Evolve and prepare first lower subtree | 189 | 5.56 ms | 5.61 ms |
| Sign with lower subtree prepared | 384 | 6.00 ms | 4.03 ms |
| Sign including a later lower-subtree transition | 384 | 11.63 ms | 9.79 ms |
| Verify complete compact signature | 192 batches of 100 | 9.27 µs | 9.30 µs |

Combined evolution had a 5.77 ms 95th percentile and 6.27 ms maximum.
Each key traversed all 63 boundaries. Initial subtree preparation was
outside keygen and evolution (three calls, 5.83 ms mean). Slots 0 and 255
used the prepared subtree; slots 256 and 129599 built later subtrees.
Thus the first build is charged to evolution and later builds to signing.
Memory was not remeasured. Lazy signing avoids the first build in periods
with no signatures.

### Retained memory

Allocator-instrumented runs were separate from timing runs. These figures
include vector storage and capacities but exclude inline values, allocator
bookkeeping, thread stacks and allocations outside Rust's global allocator.
Process resident-memory peaks include more than Rust heap and must not be
compared as though they measured the same quantity.

| Configuration | Retained Rust heap |
|---|---:|
| Full-tree period signer | 4.195056 MB |
| Cached period signer, before lower-subtree preparation | 0.016752 MB |
| Cached period signer, lower subtree prepared | 0.025312 MB |
| Default-policy KES signer, current lower subtree prepared | 0.029845 MB |
| Default-policy KES signer, next period also prepared | 0.055157 MB |
| RetainPublic signer, initial state | 1.081269 MB |
| RetainPublic signer, current lower subtree prepared | 1.089829 MB |
| RetainPublic signer, final period with lower subtree prepared | 0.034453 MB |

Retained upper nodes for all 64 periods occupy 1.047552 MB. Preparing one
lower subtree adds 0.008560 MB; replacing it does not increase retained
heap. With `RetainPublic`, preparing the next period adds only this lower
subtree because its upper tree is already retained. Past upper trees are
dropped on update.

Keygen peak heap above the initial baseline was 0.055528 MB for the cached
leaf, 0.086589 MB for default-policy KES and 1.123333 MB for `RetainPublic`.
Separate process peaks were 2.363392 MB for the cached leaf, 6.569984 MB
for the full leaf, 2.441216 MB for default-policy KES and 3.121152 MB for
`RetainPublic`. These are single observations affected by thread scheduling.

The default constructor builds the active period twice, making 65 tree
builds; `RetainPublic` reuses it and makes 64. Both compute every real
leaf in each tree. The retained/default comparison run measured 28.19 s
(mean of three) and 27.07 s (one key) respectively, which does not
establish a keygen speedup from retaining upper trees.

### Validation checks

[Run commands](implementation.md#running-and-testing) cover tests,
benchmarks and memory measurements.

Tests compare small-tree paths across splits and worker counts, then
height-17 roots and signatures at subtree boundaries, sparse slots and the
last valid slot. They reject reused/out-of-range slots and wrong messages,
and cover compact-state reload and next-period preparation. The retained
run matched 256 signatures across all 64 periods, including the 31-to-32
boundary. Instrumented checks confirm that retained-cache evolution
performs no fresh period keygen and drops spent keys. These establish
implementation equivalence, not assurance for the experimental parameters.

### Hash backend and verification costs

**The approved hash is also the fast one, which was not the expectation.**
SHA-256 beats Blake2b-256 by ~2x here (measured back to back, 112.4 us
against 213.4 us) because this CPU has SHA-NI and the workload is millions
of one- and two-block hashes, exactly what the SHA extensions accelerate;
every server CPU since about 2017 has them. SP 800-208's restriction to
approved hashes costs nothing on such hardware, and §2b's former preference
for Blake2b on speed has been dropped. Re-measure on an ARM target without
the SHA2 extensions before treating it as settled.

**Verification is not the binding constraint anywhere in the table.** A
million headers costs 31 s at LMS W = 4's speed, against Ed25519's 25 s, and
about 4.3 minutes at the worst case, LMS W = 8. The spread belongs in the §5
budget; signature size and its effect on diffusion remain the harder limit.

### Counter-indexed key generation

For counter-indexed LMS and XMSS, key generation is costly: 4.2 s at LMS W =
4 up to 33 s at W = 8, against milliseconds for the lattice rows, because
every one of the 2^16 one-time public keys is computed up front. That recurs
once per ~90-day op-cert cycle, offline, so it is affordable; and the
hypertree variants (XMSS^MT, HSS) that would defer it are not preferred for
these counter-indexed candidates, since they add a one-time signature and
authentication path to every header while the keygen work that recurs, one
period tree per boundary, is work a hypertree performs too.

