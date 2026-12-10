# Implementation and assurance

[Back to the experiment README](README.md).

## Running and testing

Run commands from `experiments/pq-kes/`. They use the current code.

### Tests

```sh
# Baseline and hash-based schemes with the default hash backend
cargo test --release

# Include ML-DSA-44 and SHA-256 XMSS
cargo test --release --features 'sha2,mldsa'

# Independent XMSS reference vectors (requires SHA-256)
cargo test --release --features sha2 --test xmss_reference

# Slower full-height slot-indexed and cached-tree checks
cargo test --release --features 'sha2,mldsa' --lib slot_ -- --ignored
cargo test --release --features 'sha2,mldsa' --test slot_indexed -- --ignored
cargo test --release --features 'sha2,mldsa' --test slot_cached -- --ignored
```

The [validation notes](#shared-code-and-validation) describe the reference
tests and their scope. The full-height checks cover slot binding, subtree
and period boundaries, preparation and saved-state recovery.

### Candidate benchmarks

```sh
cargo bench --features 'mldsa sha2'
KES_ONLY=slot-XMSS cargo bench --bench candidates --features 'sha2,mldsa'
KES_ONLY=window cargo bench --bench candidates --features 'sha2,mldsa'
```

`KES_ONLY` selects report rows by substring and skips the separate Criterion
benchmarks. The bench profile is optimized. See the
[candidate benchmarks](measurements.md#candidate-benchmarks) and
[two-tree window costs](measurements.md#two-tree-window-costs) for methods
and results.

### Cached slot-XMSS benchmarks

```sh
cargo bench --bench slot_cached --features sha2 > sweep.csv
KES_CACHED_MODE=composition cargo bench --bench slot_cached --features sha2 > composition.csv
KES_CACHED_MODE=evolution cargo bench --bench slot_cached --features sha2 > evolution.csv
KES_CACHED_MODE=upper cargo bench --bench slot_cached --features sha2 > upper.csv
```

The modes measure the subtree-height and thread-count benchmarks, default-policy
composition, default-policy evolution, and retained upper trees with lazy
signing, respectively. Results and sampling methods are in
[benchmark methods](measurements.md#benchmark-methods).

Run the serial and parallel key-generation comparisons and worst-boundary
regeneration separately:

```sh
cargo run --release --offline --features sha2 --example slot_keygen_compare
KES_KEYGEN_THREADS=8 cargo run --release --offline --features sha2 --example slot_keygen_compare
cargo run --release --offline --features sha2 --example slot_evolve_worst_compare
```

The keygen comparison defaults to one thread; the setting of eight applies
to both one-tree variants, while two-tree keygen remains serial. The
worst-boundary comparison uses eight threads. See
[key generation](measurements.md#serial-and-parallel-key-generation) and
[regeneration](measurements.md#parallel-worst-boundary-regeneration) for
what each timer includes.

### Memory measurements

```sh
cargo build --release --example slot_cached_memory --features sha2
target/release/examples/slot_cached_memory full
target/release/examples/slot_cached_memory cached
target/release/examples/slot_cached_memory sum
target/release/examples/slot_cached_memory upper
```

These measure the full-tree leaf, cached leaf, default-policy KES signer
and retained-upper-tree KES signer. Run memory measurements separately
from timing benchmarks; see the [memory accounting](measurements.md#retained-memory)
for inclusions and exclusions.

## Why not fork `input-output-hk/kes`

That crate (`kes-summed-ed25519`, cloned at `../../../kes`) implements the
same composition, but `sum_kes!` and `sum_compact_kes!` are internal
`macro_rules!` with no `#[macro_export]`, and the ladder from `Sum0Kes` to
`Sum7Kes` is hard-wired to an Ed25519 leaf. A different leaf cannot be
instantiated from outside, so reuse would mean patching internals and
maintaining a fork of the code we are trying to replace. It is a
dev-dependency here instead, as the baseline and for its interoperability
vectors.

## Implementation

### KES compositions

The Rust crate stores the KES period inside the secret key, adding 4 bytes
that `cardano-base` does not store there. Account for this when comparing
secret-key sizes.

[`Sum`](src/sum.rs) is generic over the period signing scheme.
[`Hashed<S>`](src/leaf.rs) replaces public keys with 32-byte commitments,
so each signature carries one full leaf public key instead of two.
This saves space when the public key exceeds 64 B, as it does for ML-DSA.

[`HashedCompactSum6`](src/sum_compact.rs) uses the sibling-and-recover
structure of `cardano-base`'s `CompactSumKES`, with a committed leaf key
instead of a raw key. The distinction is invisible for 32-byte keys and
saves 1280 B for ML-DSA. `CompactSumKES` is implemented in `cardano-base`
but not deployed; mainnet uses the plain `Sum6KES` with 448-byte signatures.

[`CachedSum`](src/sum_cached.rs) retains public tree data while preserving
sum-composition signature bytes. The KES evolution cache reduces each
boundary update to one leaf key generation. Its compact saved state follows
the `SumKES` layout, with leaf progress added for stateful schemes, and
rebuilds the cache on loading. Retaining future slot-XMSS upper trees also
removes their reconstruction from the update; see
[cached one-tree slot-XMSS](#cached-one-tree-slot-xmss).

Two other constructions remain for comparison:
[`merkle.rs`](src/merkle.rs) builds a Merkle tree over one-period keys,
subsumed in the report by the compact sum, and
[`xmss_single.rs`](src/xmss_single.rs) puts every period in one XMSS tree.
The latter's key-generation structure does not match the standard.

### Period signing schemes

The Ed25519 and ML-DSA-44 leaves are in [`leaf.rs`](src/leaf.rs).
Ed25519 reproduces the `Sum6KES` baseline; ML-DSA-44 requires
`--features mldsa`.

The ML-DSA leaf derives its keypair by seeding a cryptographically secure
pseudorandom number generator (CSPRNG), rather than using FIPS 204's
32-byte seed expansion. A production implementation should use the
standard's seed ξ so that an erased subtree regenerates identically across
implementations.

[`fd24.rs`](src/fd24.rs) implements the SLH-DSA candidate using
[`pq-sphincs`](../pq-sphincs): a reduced-budget SLH-DSA instance per period
with Fluhrer-Dang's 2^10-budget parameter sets (cc-9, bb-6, bb-18, aa-1).
FIPS 205 mechanisms are unchanged. Signing within a period needs no
counter: `spent()` is zero and `keygen_at` uses the default implementation.
The top hypertree tree is retained from key generation
(`pq_sphincs::TopTree`), leaving a FORS instance and one WOTS leaf to
compute during signing.

The counter-indexed implementations use a separate hash-based keypair for each period:
[`xmss.rs`](src/xmss.rs) provides the RFC 8391 XMSS construction, while
[`lms.rs`](src/lms.rs) provides LMS at both approved Winternitz widths.
The LMS verifier is checked against the RFC 8554 Appendix F test vector.
These implementations remain for comparison; the Praos report excludes
them because losing or rolling back the signing counter can reuse a
one-time key.

### Slot-indexed schemes

[`slot_ots.rs`](src/slot_ots.rs) implements the slot-indexed candidate: one-time keys
indexed by slot offset within a period. A height-17 tree covers 129,600
slots. The verifier derives the leaf index from the header's slot, and
the signer tracks the last-signed slot instead of a signature counter.
The one-time scheme is target-sum WOTS+C [DKKW25] with 16-byte hashes,
using leanEthereum's XMSS encoding with our SHA-256 instantiation.
Deterministic signing produces the same signature for the same header.

The flat tree produces 968 B leaf signatures. The two-tree construction
produces 1,664 B leaf signatures with the measured 10+7 height split;
the split is configurable. A lower subtree is built for the first header
in its window, or ahead of time with `prepare`.
[`CachedSlotXmss`](src/slot_ots/cached.rs) keeps the flat tree's signature
format while retaining public upper nodes and one lower subtree.

[`slot_lms.rs`](src/slot_lms.rs) applies slot indexing to RFC 8554 LM-OTS
and LMS hashing. Its height of 17 is outside the RFC parameter sets and
uses a private-use typecode. It needs no target-sum search or new encoding,
but produces 2,732 B leaf signatures and computes 2^17 leaves per period
at key generation.

### Shared code and validation

The XMSS constructions share [`wots.rs`](src/wots.rs),
[`adrs.rs`](src/adrs.rs) and [`hash.rs`](src/hash.rs). LMS uses its own
RFC 8554 hashing. [`tree.rs`](src/tree.rs) supplies tree operations for
`xmss.rs`.

[`tests/kat.rs`](tests/kat.rs) pins tree roots and signature bytes for both
hash backends. These known-answer tests complement round-trip tests:
a change that alters every hash consistently can still pass signing and
verification against itself.

[`tests/xmss_reference.rs`](tests/xmss_reference.rs) checks the SHA-256
XMSS verifier against six signatures generated by the official
`xmss-reference` C implementation. It reads the
[same vectors](../hash-sigs-plutus/lib/xmss/vectors_reference.ak) as the
Aiken conformance suite, without generating keys or signatures locally.
The vectors cover leaf indices 0, 1, 2, 250, 511 and 520 and message lengths
32, 0, 1, 64, 100 and 333 bytes, respectively. Tests check signature
serialization and reject altered messages, roots, public seeds, indices,
randomizers, WOTS signatures and authentication paths, as well as
out-of-range indices and incorrect path lengths.

Run the [reference test command](#tests) with SHA-256 enabled.

The reference tests require `sha2`; they do not run with the default
Blake2b backend. They validate `Xmss<10>` verification for
`XMSS-SHA2_10_256`, not key generation, the KES seed schedule or the
experimental slot-indexed variants.

## Slot-indexed API and saved state

Slot-XMSS and slot-LMS require `sign_slot(slot_offset, message)` and
`verify_slot(public_key, period, slot_offset, message, signature)` through
the KES composition. The caller derives the relative KES period and slot
offset from the header and operational certificate. Plain, compact and
cached sums pass the offset through to the leaf; compact recovery uses
`recover_slot`, and cached compact signing uses `sign_compact_slot`.
For these leaves, slot-less signing panics and slot-less verification
rejects. The unchecked signing helpers are private.

`CachedSum::save_compact()` stores the last-signed slot plus one in `spent`:
zero means unused, one means slot zero has been signed, and skipped slots
are also unavailable. `load()` restores this limit, so signing the same
or an earlier slot is refused after a reload. Persist the updated state
before releasing a signature. The prototype does not provide disk writes,
rollback protection or coordination between producers sharing a key.

The integration tests cover slot binding, subtree and period boundaries,
and saved-state recovery. See [tests](#tests) for the slower height-17
checks.

## Cached one-tree slot-XMSS

[`CachedSlotXmss<LOWER>`](src/slot_ots/cached.rs), composed with
`CachedSum` and `RetainPublic`, keeps the public upper trees for all
remaining KES periods and caches one lower subtree for signing. At a
period boundary it derives the next secret, installs the retained upper
tree and erases the spent key. The lower subtree is built only when signing
an actual slot, then reused for later signatures in that subtree. A period
with no signatures needs no lower-subtree generation.

Public keys and signature bytes match the full-tree construction:
**1,192 B** with `HashedCompactSum6` (968 B per leaf signature),
compared with 1,888 B for the two-tree variant. Verification is unchanged.
Initial key generation still computes all 131,072 real leaves in each of
64 period trees, including those beyond the 129,600 valid slots. There
are no filler nodes or extra signatures certifying subtree roots.

### Use and limitations

```rust
use pq_kes::leaf::Hashed;
use pq_kes::slot_ots::cached::CachedSlotXmss;
use pq_kes::sum::Kes;
use pq_kes::sum_cached::{CachedSum, RetainPublic};

type Signer = CachedSum<Hashed<CachedSlotXmss<8>>, 6, RetainPublic>;
let (signer, public_key) = Signer::keygen_with_threads(&seed, 8);
```

Thread count is a runtime setting; plain `keygen` uses one thread.
`sign_compact_slot(slot, message)` builds the required lower subtree lazily.
Optional `prepare_slot(slot)` and `prepare_next_slot(slot)` calls can move
that work ahead of a known signing slot. Preparation is synchronous and
does not consume a slot.

Each KES period has its own tree. The signer retains only current and
future secrets, and erases spent secrets on update. Callers must erase the
original keygen seed and obsolete saved states. Public caches are RAM-only:
`save_compact()` preserves signing progress, but loading rebuilds the
remaining trees. `load_with_threads` selects the rebuild thread count.
Durable slot-state handling is still required; the prototype provides no
rollback protection, disk persistence or locked secret memory.

Tests check full-tree equivalence, slot guards, preparation and reload.
The signer matched all 256 tested signature byte strings across
64 periods, with unchanged 1,192 B signatures. These are implementation
checks; the
[cryptographic assurance limitations](#conformance)
still apply.

## Conformance

For the XMSS shapes, what follows the standards: the parameters (n = 32,
w = 16, len = 67), the
robust chaining function of RFC 8391 Algorithm 2, the ADRS layout of §2.5, the
L-tree of Algorithm 8, `RAND_HASH` for internal nodes, the randomizer
`r = PRF(SK_PRF, toByte(idx, 32))`, the digest
`M' = H_msg(r || root || toByte(idx, n), M)`, the signature layout
`idx || r || sig_ots || auth` at `4 + n + (len + h) * n` = 2692 bytes, and
secret keys derived by `PRF_keygen` per SP 800-208 §6.2 rather than stored. The
checksum shortcut in `wots::digits` is checked against the RFC's
shift-and-serialize procedure literally, in `wots::tests`.

What does not, in any shape and for either scheme: SP 800-208 has no notion of
a period, and none of XMSS, XMSS^MT, LMS or HSS is forward secure. The period
structure and the seed erasure are additions, so the hash-based candidate is
a bespoke KES assembled from conformant components rather than a standardised
scheme, which is how §2b now states it.

Where the two XMSS shapes differ is key generation, which is why there are two.
SP 800-208 §6.2 requires secret keys to be derived from one secret per key,
`sk[i] = PRF_keygen(S, SEED || ADRS)`, and that is what reduces a 2^16-leaf tree
to 32 bytes of state. It is also precisely what forward security forbids, since
one seed that regenerates every leaf regenerates the spent ones. So a single tree
has to break the rule somewhere, and `xmss_single.rs` breaks it by inserting a
per-leaf seed derivation the standard does not describe: there is no `S` at any
scope.

Splitting the tree moves the problem somewhere the standard already goes. Each
period gets its own tree with its own `S`, so within a period key generation is
§6.2 verbatim, and forward security lives in the chain of secrets that erases
each one at its boundary. The deviation shrinks to a sentence: SP 800-208 derives
every tree from a single secret, and these derive the p-th tree from the p-th
link of a chain.

Splitting the tree raises a second question, and it comes down to what the
verifier knows when. Verification runs digest, then WOTS+ recovery, then L-tree,
then authentication path, then root, so the root arrives last. RFC 8391's digest
binds the root of the tree being verified, which is fine when that root _is_ the
public key and circular when it is an intermediate value.

`xmss.rs` resolves it by handing the verifier the period's public key
before it starts, which is what the sum composition already does. `Sum::verify`
passes the selected child's public key down as it recurses, so the digest can
bind the period's own root and an index local to it, and the inner bytes are a
literal RFC 8391 XMSS signature. `a_period_verifies_as_a_standalone_xmss_key`
checks that directly: the leaf's bytes verify against `(root, SEED)` alone, with
no reference to the composition above. The cost is that a public key is
`(root, SEED)` = 64 B, since the RFC requires a per-keypair `SEED` and
`PeriodScheme::keygen` sees a seed and nothing else, so the innermost level
carries 128 B where a hash pair would carry 64.

LMS (RFC 8554) slots into the same leaf position and dissolves the ordering
problem instead of resolving it: its message digest binds `(I, q)`, the key
identifier and leaf index, both sitting in the public key, so nothing the
verifier needs arrives late. Each period's bytes are a stock RFC 8554
signature, and `tests/lms.rs` drives the verifier with the RFC's own Appendix F
vector — test case 2, level 0, which happens to be exactly the `H = 10`,
`W = 4` deployment geometry, plus tamper checks. The KAT caught a parse bug
that round-trip tests could
never see, a path offset shared by nothing because sign and verify would have
shared it. The seed-schedule caveat is the same as everywhere else: `I` and the
OTS secrets derive from the leaf seed in the shape of SP 800-208 Appendix A but
not its exact ordinals, so key-generation vectors will not reproduce.

A third XMSS arrangement was built, measured and dropped, and it is worth recording
because it is the only way found to get conformant key generation at the smaller
size. Give each period its own subtree, address them by layer and tree address
under one shared public seed, commit the 2^P roots in a Merkle tree, and bind the
_top_ root and a global index in the digest, which is what RFC 8391 §4.2 does for
XMSS^MT and sidesteps the ordering problem without carrying a root. That measured
2692 B and 109.0 us, saving 256 B against `xmss.rs` and verifying 7 us slower.
What it gives up is the property `xmss.rs` exists for: with the digest bound to
the top root, a period's signature is no longer independently verifiable, so a
certified XMSS implementation cannot check one. Since the saving is small and the
claim is the point, only the two shapes above are kept.

Two remaining notes. Key generation in no shape will reproduce published
SP 800-208 vectors, since those start from a single secret and none of these has
one at whole-key scope. And `sum.rs` hashes with Blake2b-256 regardless of
feature, deliberately, mirroring what `Sum6KES` does today, so the composition
levels above a SHA-256 leaf (LMS always, XMSS under `--features sha2`) hash
differently from the leaf itself. That mixing is harmless for size and speed
but untidy for shapes whose whole argument is conformance, and should be
settled before the design is written up.

Under `--features sha2`, the `Xmss<10>` verifier accepts all six independent
`XMSS-SHA2_10_256` reference signatures in
[`tests/xmss_reference.rs`](tests/xmss_reference.rs) and rejects tampered
inputs. This provides an interoperability check for the verification path;
it does not establish key-generation conformance or validate the other
XMSS constructions.

## Optimisations

The conformant construction repeats a great deal of work, and two of the
repetitions are worth removing. Neither changes an output byte, which
`tests/kat.rs` pins for both hash backends and `hash::tests` checks directly
against the unoptimised `prf`.

**Every `PRF` call in the crate shares its first 64 bytes.** `PRF(SEED, ADRS)`
hashes `D_PRF || SEED || ADRS`, and the seed is the same public seed throughout
a key generation, a signature or a verification. Those 64 bytes are exactly one
SHA-256 block, so the state can be absorbed once and cloned per call, leaving
each `PRF` a single 32-byte tail to compress instead of 96 bytes. Since two of
the three hash calls in a chain step are `PRF`, and three of the four in a
`RAND_HASH`, this is most of the hashing. It took SHA-256 verification from
147.5 to 109.6 us, 26%. The same precomputation is what the SPHINCS+ and XMSS
reference implementations make.

It does almost nothing for Blake2b, 251.5 to 242.8 us, and the reason is
instructive: Blake2b's block is 128 bytes, so a 96-byte `PRF` input was already
one compression and there was nothing to save. The optimisation widens the gap
between the two primitives rather than narrowing it.

**Addresses are held as bytes rather than as eight words.** Consecutive hash
calls at one position differ only in the last word, so re-serializing eight
`u32`s two or three times per position was measurable next to the hashing.
This is the remaining few percent in the Blake2b column.

Three further levers, none taken here.

_Counter-indexed XMSS key generation can compute its 2^16 leaves in parallel._
This remains unimplemented for counter-indexed XMSS because key generation
is an offline, once-per-90-days cost. The one-tree slot-XMSS variants support
parallel key generation; see the [measurements](measurements.md#serial-and-parallel-key-generation).

_The Winternitz parameter is the real size dial, and LMS is how to reach it
without leaving the standards._ SP 800-208 locks XMSS to w = 16, making 2692 B
a floor for that scheme, but approves LMS at both W = 4 and W = 8, and the
W = 8 row is exactly this lever pulled: 34 chains of 255 steps instead of 67
of 15, a kilobyte off the signature for slower chains. What was written here
as a hypothetical before LMS existed in the crate is now a measured row.

_Tree height is a smaller one._ 1024 signatures per period is around 80x a
saturated pool's expectation; dropping to 256 removes two levels of
authentication path, 64 bytes, and still leaves 20x headroom.

## What forward security depends on here

For the sum composition, `Sum::update` expands the right-hand child from its
seed at the period boundary, zeroizes that seed, and drops the left child;
each hash-based leaf's secrets derive from the leaf seed the composition hands
it and die with it. For the single-tree XMSS shape, `update` derives the next
period seed and zeroizes the current one, keeping only the public tree.
Nothing retained in either case can rebuild what was erased, which is the
property the whole construction exists for.

The randomizer keys (`SK_PRF` in XMSS, the seed behind `C` in LMS) outlive
nothing extra: they sit inside the per-period leaf secret, and their outputs
travel in the clear anyway, so knowing them forges nothing.

The PoC exercises the structure but makes no attempt at the memory hygiene a
production implementation needs (mlocking, guarding against swapping, zeroizing
every intermediate).
