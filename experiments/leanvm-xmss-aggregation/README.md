# leanVM hash-based vote aggregation

Measurements of Ethereum's [leanVM](https://github.com/leanEthereum/leanVM), covering proof size,
proving time and verification cost at 500 and 1,000 votes. The experiment
also records what its proof statement covers for a Leios certificate.

The [build guide](BUILD.md) contains setup and benchmark commands and
lists the supporting scripts and patches. [HISTORY.md](HISTORY.md)
contains the full testing record; the main results and their limitations
are presented below. Raw logs are retained locally.

## What the proof covers

leanVM proves that a set of hash-based signatures verifies. It can also
verify up to 16 child proofs in the same statement, allowing smaller
batches of votes to be combined into one proof. It publishes a digest
of the sorted, deduplicated signer set, with up to 2^16 keys per aggregate.
A Leios verifier would reconstruct that digest from the committee list
and sum the signers' stake outside the proof.

| Vote scheme | Signature | Public key | Hashes to verify | Signing constraint |
|---|---:|---:|---:|---|
| leanXMSS | 1,208 B | 32 B | 133 | One message per epoch index |
| leanSPHINCS | 4,924 B | 32 B | 497 | Stateless |

XMSS votes are grouped by (epoch, message); SPHINCS votes each carry
their own message. Leios would map its slots and vote messages into
this statement. The tests use the upstream benchmark statement.

leanXMSS uses a height-32 Merkle tree, with up to 2^32 one-time
signing positions. The aggregation benchmark activates only 16
positions per key. A 64-KES-period Leios lifetime needs 8,294,400
positions (64 × 129,600 slots); the individual-signature benchmark
below measures that full range. Both use the same 32-level path and
1,208-byte signature. The one-time signature has 42 Winternitz chains
of 8 positions, 16-byte digests, a target sum of 195 and a 24-byte
randomizer.

## Implementation and security status

At commit `b95e8945`, leanVM runs over a 64-bit binary field with a
192-bit extension. It uses [WHIR](https://eprint.iacr.org/2024/1586)
and [Ligerito](https://eprint.iacr.org/2025/1187) for cryptographic
commitments and [Flock](https://eprint.iacr.org/2026/1329) to prove hash
circuits in batches. It uses BLAKE2s for hashing. The authors describe
this choice as a placeholder, with SHA-2, SHA-3 and BLAKE3 under
consideration. The proof is not zero-knowledge; signature aggregation
does not require that property.

The claimed round-by-round soundness is 128 bits in the random-oracle
model and 64 bits in the quantum random-oracle model, in the proven
Johnson list-decoding regime without a proximity-gap conjecture.
At this revision, formal verification of the VM is in progress, a move
of the instruction set to RISC-V is planned, and the upstream README
states that the implementation is not production ready.

The pinned formal statements for
[leanXMSS](https://github.com/leanEthereum/leanVM/blob/b95e8945d4f946b127f2624a50b8f90d7e6adf50/formal/xmss/README.md)
and [leanSPHINCS](https://github.com/leanEthereum/leanVM/blob/b95e8945d4f946b127f2624a50b8f90d7e6adf50/formal/sphincs/README.md)
are proved in Lean 4 and establish 127-bit classical signature security
in the random-oracle model under their usage limits. The XMSS theorem
covers full-tree key generation; the restricted slot ranges used by the
Rust benchmarks are outside it.

The 16-byte internal digests are subject to generic collision attacks
costing about 2^64 classical hash evaluations, but finding an arbitrary
collision does not by itself forge a signature under a registered key.
Neither the classical signature proofs nor the proof-system soundness
claim establishes the quantum security of the complete aggregation
scheme. NIST security categories compare
attack costs against reference primitives; they are not a rule that
halves classical security bits
([NIST criteria](https://csrc.nist.gov/Projects/Post-Quantum-Cryptography/Post-Quantum-Cryptography-Standardization/Evaluation-Criteria/Security-%28Evaluation-Criteria%29)).

## Individual signatures

Measured on AWS r7i.8xlarge at `b95e8945`, with release optimization
and `target-cpu=native`. Both schemes use three distinct keys. leanXMSS
keys activate **8,294,400 slots** (64 KES periods); leanSPHINCS uses
its standard **2^24 signing-request budget**. Key generation uses
**32 workers**; signing and verification use one thread. This initial
measurement uses leanXMSS's default subtree height of 12; the separate
paired-height experiment follows below.

| Measurement | leanXMSS | leanSPHINCS |
|---|---:|---:|
| Generate a key pair, median | **19.79 s** | **10.25 ms** |
| Sign, median | **8.81 ms** | **22.78 ms** |
| Sign, mean | 12.91 ms | 23.25 ms |
| Sign, 95th percentile | 38.67 ms | 28.52 ms |
| Verify one signature | **16.62 µs** | **62.40 µs** |

leanXMSS signing in the table uses a cached authentication subtree.
Entering a new full subtree costs **172.03 ms median** over 24 calls;
`prepare()` moves about **160.44 ms** of work ahead of signing. A full
subtree spans 4,096 slots. leanSPHINCS uses the public-node cache built
during key generation and includes all message-specific lower-tree
construction in signing; signing without that cache was not measured.
Its key generation builds only the top tree; leanXMSS key generation
computes every active one-time public key.

Key-generation and leanXMSS preparation times are medians of three
calls. Each scheme has 3,072 timed signing samples and 307,200 timed
verification calls. Verification is the median of 30 batch means with
warm inputs. Signing includes the randomizer and encoding searches.
Both APIs accept a 32-byte message digest; payload hashing,
serialization, key reload and persistent state handling are excluded.

All 3,102 leanXMSS signatures verified, all 12,288 altered-input checks
were rejected, and all six out-of-range signing attempts failed.
All 3,072 leanSPHINCS signatures verified, including serialization
roundtrips; all 15,360 altered-input checks were rejected, and repeated
signing was deterministic for each tested key.

The serialized secret keys are 65,328 B for leanXMSS and 48 B for
leanSPHINCS. These encodings retain different amounts of precomputed
work: leanXMSS includes its upper tree but omits the transient subtree
cache; leanSPHINCS rebuilds its top tree and cache when loaded.

The local leanXMSS and leanSPHINCS logs retain the raw samples and
source snapshots. The build guide covers
[leanXMSS](BUILD.md#individual-leanxmss-benchmark) and
[leanSPHINCS](BUILD.md#individual-leansphincs-benchmark).

### XMSS subtree heights

The leanXMSS results above use the default subtree height of 12.
A smaller cached subtree reduces preparation latency when signing slots
are sparse. On the same r7i.8xlarge, an experimental override at
`b95e8945` compared heights 12 (the default), 10 and 8 across three
paired keys covering 8,294,400 slots. All heights used identical
messages and slot sequences. Timings below are medians.

| Subtree height | Leaves | Upper-tree cache storage | Subtree cache storage | Subtree construction | Sign, cached | Sign, cache miss |
|---|---:|---:|---:|---:|---:|---:|
| 12 | 4,096 | 63.6 KiB | 128.0 KiB | 157.25 ms | 8.80 ms | 166.05 ms |
| 10 | 1,024 | 253.4 KiB | 32.0 KiB | 39.64 ms | 8.86 ms | 47.57 ms |
| 8 | 256 | 1,012.8 KiB | 8.0 KiB | 9.89 ms | 8.81 ms | 17.62 ms |

Each height has 384 preparation samples, 768 cached signatures and 384
cache-miss signatures. Cache-miss signing includes subtree construction
and uses the 4,096-slot-gap workload. Storage counts 16-byte hashes,
excluding allocator and container overhead.

Height 8 cuts preparation by about 16 times, at the cost of roughly
1 MiB of upper-tree storage. In the separate 4,096-slot-gap test, with
a cache miss on every signature, it cuts median signing latency by
about nine times, including preparation.
Cached signing stays at 8.8–8.9 ms, verification at 16.1–16.3 µs, and
key generation at 17.4–17.6 s. Every active leaf is still computed during
key generation. Public keys match across heights for each paired key;
signatures remain 1,208 B and use the unchanged verifier.

The benefit depends on slot spacing. At one vote every 256 slots,
mean signing times are 22.60 / 22.94 / 22.69 ms for heights 12 / 10 / 8:
smaller subtrees are cheaper to build but are rebuilt more often.
Their medians are 10.20 / 15.50 / 19.13 ms because cache-miss frequencies
differ. These fixed gaps are synthetic access patterns, not measured
Leios committee schedules. Advance preparation brings median signing
back to 8.8–9.0 ms at every height, moving rather than removing the work.

All 5,850 full-range test signatures passed verification and serialization
roundtrips; 23,400 tamper checks and 18 out-of-range signing attempts were
rejected. The cache split is an experimental signer optimization. It
does not extend the formal security theorem to restricted-range keys.

The [build guide](BUILD.md#xmss-subtree-height-experiment) gives the
reproduction commands and summary checks.

### Recommended configuration

We recommend leanXMSS subtree height 8 to reduce cache-miss latency.
This comparison combines the paired-height leanXMSS results above with
the initial leanSPHINCS measurements; it does not represent a new run.

| Measurement                  | **leanXMSS, height 8** | leanXMSS, height 12 |         leanSPHINCS |
| ---------------------------- | ---------------------: | ------------------: | ------------------: |
| Signature                    |            **1,208 B** |             1,208 B |             4,924 B |
| Keygen (32 threads)          |            **17.43 s** |             17.43 s |            10.25 ms |
| Upper-tree cache storage     |            **1.04 MB** |            63.6 KiB |             1.0 KiB |
| Subtree construction, median |            **9.89 ms** |           157.25 ms | Included in signing |
| Sign, cached, median         |            **8.81 ms** |             8.80 ms |            22.78 ms |
| Sign, cache miss, median     |           **17.62 ms** |           166.05 ms |                 N/A |
| Verify                       |           **16.17 µs** |            16.14 µs |            62.40 µs |

Upper-tree storage excludes the additional subtree cache listed in the
[paired-height results](#xmss-subtree-heights). The cache accounting and
signing conditions described above apply to this comparison.

## Aggregation measurement conventions

Unless stated otherwise, the binary-field aggregation results below use commit `b95e8945`,
a release build with `target-cpu=native`, and an AWS r7i.8xlarge
(Intel Xeon Platinum 8488C, 16 physical cores, 32 threads and 247 GB
reported RAM). Proving uses 32 workers. Sizes and memory are as the
tool prints them. These native AWS builds enable AVX-512.
Experiment-specific sampling details accompany the
results; the later KoalaBear experiments use a different build.

Recursive totals estimate sequential proving by summing the separately
timed leaves and root on one machine. Root proving time excludes leaf
proving, although the recursive process's peak memory includes leaf
construction. Peak RAM is the largest of the leaf and recursive process
peaks. Concurrent leaf proving was not measured; parallel estimates
assume equally fast machines, simultaneous starts and no transfer
overhead. Signer generation and cache loading are outside the proving
timers.

## Single-proof aggregation

Each run uses three measured passes after warmup.

The Reed–Solomon (RS) rate controls the proof-size trade-off: a lower
rate produces a smaller proof at greater proving cost. `Prove` covers
the whole aggregate call for one node, including native verification
of the raw votes. The benchmark caches signers separately.

| Votes | RS rate | Proof | Prove | Verify | Peak RAM |
|---|---|---:|---:|---:|---:|
| 500 XMSS | 1/2 | 301.4 KiB | 0.563 s | 5.9 ms | 5.2 GiB |
| 500 XMSS | 1/4 | 210.6 KiB | 0.651 s | 6.1 ms | 6.0 GiB |
| 500 XMSS | 1/8 | 175.1 KiB | 0.821 s | 4.7 ms | 7.8 GiB |
| 500 XMSS | 1/16 | 157.1 KiB | 1.149 s | 4.6 ms | 15.3 GiB |
| 1,000 XMSS | 1/2 | 314.3 KiB | 1.086 s | 5.4 ms | 10.1 GiB |
| 1,000 XMSS | 1/4 | 218.4 KiB | 1.278 s | 5.5 ms | 11.9 GiB |
| 1,000 XMSS | 1/8 | 182.9 KiB | 1.679 s | 5.2 ms | 15.4 GiB |
| 1,000 XMSS | 1/16 | 164.3 KiB | 2.399 s | 4.6 ms | 30.2 GiB |
| 500 SPHINCS | 1/2 | 355.4 KiB | 2.854 s | 5.9 ms | 24.2 GiB |

### Combining two 500-vote proofs

At 1,000 votes, the smallest measured XMSS proof uses two 500-vote
leaves at rate 1/4, combined by a recursion step at rate 1/16. The benchmark needs
[leaf-rate.patch](aggregation/leaf-rate.patch) to select different leaf and step rates.

| Measurement | Result |
|---|---:|
| Final proof | **145.3 KiB** |
| Prove each leaf | 0.651 s |
| Prove the recursion step | 0.502 s |
| Total proving, two leaves then step | **1.80 s** |
| Verify the final proof | **5.6 ms** |
| Largest per-node peak RAM | **6.8 GiB** |

This shape uses less time and memory than one 1,000-vote proof at
rate 1/16. Its proof still exceeds the 88 KiB block-body cap used in
the report. The [build guide](BUILD.md#independent-leaf-and-root-rates)
gives commands for comparing leaf and root rates.

## Two 250-vote leaves

For 500 votes, we tested two 250-vote leaves with one root for both
schemes. XMSS uses leaves at 1/4 and the root at 1/16.
SPHINCS uses the rates from the 1,000-vote tests: leaves at 1/2 and
root at 1/16; its rates have not been swept separately at 500 votes.

| Scheme | Proof generation | Final proof | Total proving, estimated for recursion | Verify | Peak RAM |
|---|---|---:|---:|---:|---:|
| XMSS | Single, rate 1/16 | 157.1 KiB | 1.112 s | 5.019 ms | 15.2 GiB |
| XMSS | Two 250-vote leaves + root | 144.5 KiB | **1.276 s** | 5.078 ms | 6.8 GiB |
| SPHINCS | Single, rate 1/16 | 187.2 KiB | 6.240 s | 4.778 ms | 66.7 GiB |
| SPHINCS | Two 250-vote leaves + root | 156.2 KiB | **3.629 s** | 5.849 ms | 12.3 GiB |

XMSS recursion takes slightly longer but reduces proof size and
memory. SPHINCS recursion reduces all three compared with a single
proof at rate 1/16. The single SPHINCS proof at rate 1/2 remains faster
(2.878 s), with a larger 355.4 KiB proof.

Each XMSS leaf takes 0.357 s and its root 0.562 s; each SPHINCS leaf
takes 1.423 s and its root 0.783 s. Under the
[measurement conventions](#aggregation-measurement-conventions), ideal
parallel estimates are 0.919 s and 2.206 s respectively.

All runs completed successfully. Each used one proving warmup, three
measured passes and three verification calls on the final proof. The
XMSS rows use the dedicated 500-vote sweep below. The single-500
SPHINCS comparison comes from the SPHINCS rate sweep.

The [build guide](BUILD.md#two-250-vote-leaves-for-xmss-and-sphincs)
gives the comparison commands for both schemes.

### XMSS rate sweep at 500 votes

All 16 combinations of leaf and root rates 1/2 through 1/16 were
measured, using the same rate for both 250-vote leaves. The table
shows selected trade-offs; totals estimate sequential proving.

| Choice | Leaf rate | Root rate | Final proof | Total proving, estimated | Peak RAM |
|---|---|---|---:|---:|---:|
| Fastest measured recursion | 1/4 | 1/2 | 263.0 KiB | 0.999 s | 3.3 GiB |
| Faster, lower-memory alternative | 1/4 | 1/8 | 161.8 KiB | 1.119 s | 3.6 GiB |
| Preferred compact proof | 1/4 | 1/16 | **144.5 KiB** | **1.276 s** | **6.8 GiB** |

The preferred configuration is also the smallest proof observed in
this sweep, at the CLI's 0.1 KiB precision. Leaves at 1/8 and 1/16
with the same root rate produce 145.9 and 145.5 KiB respectively,
with longer total proving times. Root rate 1/8 offers a useful
alternative: 17.3 KiB more proof saves about 0.16 s and nearly halves
peak memory. The single-500 control shown above had a measured peak
of 15.217 GiB, rounded to 15.2 GiB in the comparison table.

All 21 processes completed successfully: four leaf runs, 16 recursive
runs and one single-proof control. The binary and worker count match
the other aggregation tests; no proof-system parameters were changed.
The [build guide](BUILD.md#xmss-rate-sweep-at-500-votes) gives commands
for the sweep and summary checks.

## Why the rate stops at 1/16

In the pinned binary-field build (`b95e8945`), 1/16 is the lowest
supported Reed–Solomon rate at the stated 128-bit security target.
Reducing it further requires changes to the proof system or its security
target, beyond adjusting the benchmark parameters.

The rate exponent is capped at 4 in both the WHIR proof-system
configuration (`crates/pcs/src/whir_config.rs`) and the command-line
parser (`src/main.rs`). Raising both caps to 8 allows the code to build,
and a small standalone Fibonacci workload proves at rate 1/32. However,
every aggregation run aborts when constructing the guest's verifier
table, which must cover all supported rates and trace sizes:

```text
stacked whir config: "L5: no eta candidate satisfies 128-bit Johnson/OOD
soundness at rate 1/2^20"
```

The upstream `supported_window_is_configurable` check identifies the
first failure at trace size 2^28 and exponent 5 (rate 1/32). Each WHIR
folding round increases the inverse rate. With a finer starting rate,
the parameter search eventually finds no setting that meets the
128-bit soundness target, the bound on accepting an invalid proof,
under the implementation's proven Johnson analysis. Exponent 4 is the
largest value that works across the whole supported trace-size window.

At 1,000 XMSS votes, lowering the rate from 1/2 to 1/16 reduces the
measured single proof from 314.3 to 164.3 KiB, while peak memory rises
from 10.1 to 30.2 GiB. The smaller recursive proofs above already use
1/16 at the root. Further size reductions therefore need a change
beyond this rate setting.

## Aggregating 1,000 SPHINCS votes

A direct 1,000-vote aggregate fails with
`WitnessOutOfRange { log_committed: 29 }`, above this build's 2^28
committed-witness limit. Two 500-vote leaves combined recursively
succeed.

We tested all 16 combinations of the supported leaf and root rates,
using the same rate for both leaves. These options show the trade-off
between final proof size and estimated sequential proving time.

| Choice | Leaf rate | Root rate | Final proof | Total proving, estimated | Peak RAM |
|---|---|---|---:|---:|---:|
| Fastest tested | 1/2 | 1/2 | 309.7 KiB | 6.18 s | 24.1 GiB |
| Preferred size/time compromise | 1/2 | 1/16 | **157.6 KiB** | **6.55 s** | **24.1 GiB** |
| Smaller proof | 1/4 | 1/16 | 152.6 KiB | 7.40 s | 28.2 GiB |
| Smallest measured proof | 1/8 | 1/16 | 144.8 KiB | 9.33 s | 37.2 GiB |

For the preferred compromise, each leaf takes 2.878 s and the root
0.789 s; the final proof verifies in 5.184 ms. It costs only about
0.37 s more than the fastest tested option while nearly halving the
proof size. Compared with the smallest proof, it adds 12.8 KiB but
cuts estimated proving time by about 30% and uses less memory.

This is a benchmark trade-off, not an established Leios timing fit.
Even the fastest tested combination takes about 6.18 s. The report's
pipeline window also includes other work and does not establish a
dedicated proving budget. Rate tuning alone does not bring this
SPHINCS setup near the estimated 1.80 s of recursive XMSS.

All four leaf runs and 16 recursive runs completed successfully.
Timings are means of three measured passes after one proving warmup;
each run verifies its final proof three times.

The build guide gives commands for the
[rate sweep](BUILD.md#sphincs-leaf-and-root-rate-sweep) and the
[direct-proof and rate-1/2 comparison](BUILD.md#sphincs-aggregation-at-1000-votes).

### Four smaller SPHINCS leaves

Four 250-vote leaves feeding one root reduce memory but increase
sequential proving time. Both shapes below use leaves at 1/2 and the
root at 1/16.

| Shape | Final proof | Total proving, estimated | Verify | Peak RAM |
|---|---:|---:|---:|---:|
| Two 500-vote leaves + root | 157.6 KiB | 6.55 s | 5.184 ms | 24.1 GiB |
| Four 250-vote leaves + root | 163.8 KiB | 7.16 s | 5.247 ms | 18.2 GiB |

Each 250-vote leaf takes 1.413 s and the four-child root takes
1.503 s. The estimated total is 4 × 1.413 s + 1.503 s = 7.155 s.
The two-leaf shape remains preferable for size and sequential proving
time. Both runs completed and verified their final proofs three
times.
The [build guide](BUILD.md#four-250-vote-sphincs-leaves) gives the
comparison commands.

## KoalaBear verification

The older build (`15946578`) uses the KoalaBear prime field and
Poseidon1 hash. Proving is slightly faster than the binary-field build
at rate 1/2 but slower at finer rates, with similar proof sizes.
For a single 1,000-vote proof at rate 1/16, it uses 13.2 GiB versus
30.2 GiB, but takes 3.38 s versus 2.40 s.

The KoalaBear/Poseidon1 build verifies single XMSS
aggregate proofs in **30 to 61 ms** on the r7i.8xlarge. Its claimed
security target is 124 bits, compared with the binary-field build's
128 bits.
These measurements compare complete implementations and do not isolate
the cost of the hash or field.

| Proof generation | Votes | RS rate | Verify, mean |
|---|---:|---|---:|
| Single | 500 | 1/2 | 55.5 ms |
| Single | 500 | 1/4 | 39.2 ms |
| Single | 500 | 1/8 | 33.1 ms |
| Single | 500 | 1/16 | 29.9 ms |
| Single | 1,000 | 1/2 | 60.8 ms |
| Single | 1,000 | 1/4 | 43.4 ms |
| Single | 1,000 | 1/8 | 37.3 ms |
| Single | 1,000 | 1/16 | 33.8 ms |
| Two 500-vote leaves + root | 1,000 | All 1/2 | 56.3 ms |
| Two 500-vote leaves + root | 1,000 | All 1/8 | 33.2 ms |

Each mean covers 30 warm verification calls on the final proof after
three proving passes. All 300 timed calls passed. Verification runs
on one thread and includes public-key checks, public-input construction
and the verifier's internal proof clone. Setup and decoding are
excluded; the bytecode claim is already prepared by the prover.
Proving uses the machine's 32 threads. Recursive rows time verification
of the root aggregate, which covers both leaves.

Raw results and metadata,
summary and
[reproduction steps](BUILD.md#koalabear-verification-timing) retain the
measurement details.

## KoalaBear verifier profiling

CPU profiling identifies **Poseidon1 hashing as the main verifier
bottleneck** in the pinned `15946578` build. This checkout selects
`Poseidon1KoalaBear16` for its transcript, commitments and public-input
hashing. These tests do not measure Poseidon2.

All rows verify one final proof covering 1,000 votes. Wall times are
means of 30 calls without the profiler; CPU shares come from a separate
300-call loop sampled with Linux `perf` at 499 Hz.

| Final proof | Verify | Poseidon1 share of sampled CPU | Sequential multilinear evaluation share |
|---|---:|---:|---:|
| Single, rate 1/2 | 61.42 ms | 80.9% | 14.0% |
| Single, rate 1/16 | 34.03 ms | 71.5% | 24.7% |
| Two 500-vote leaves + root, all at 1/8 | 33.59 ms | 70.2% | 25.6% |

Separate stage timings put public-key checks below 0.005 ms,
public-input construction at about 2.95 ms, and proof cloning below
0.2 ms. The inner verifier takes 58.23, 31.00 and 30.47 ms respectively.
Hashing occurs in both input construction and the inner verifier, so
the stage timings and CPU shares are overlapping views of the work.
The polynomial evaluation is field arithmetic used in the proof check.

All 900 profiled verification calls, 90 ordinary calls and 90 staged
checks passed. These repeat the final proof for each configuration;
they are not tests of 1,080 independently generated proofs. Setup and
decoding remain excluded. Sampling attributes CPU cost within this
implementation; it does not isolate hash speed from hash-call count,
or predict the effect of replacing the hash.

Raw profiles and timings,
summary and
[reproduction steps](BUILD.md#koalabear-verifier-profiling) retain the
evidence.

## Poseidon leaves with a BLAKE2s root

An experimental patch to KoalaBear `15946578` reduces final-proof
verification by **2.5–3.5 times** when the root's transcript and Merkle
commitments use BLAKE2s. Both leaves still use Poseidon1. The root keeps
KoalaBear arithmetic and executes the existing Poseidon child verifier;
this does not combine the KoalaBear and binary-field builds.

Each row uses two equal XMSS leaves plus one root on the r7i.8xlarge.
The rate applies to both leaves and the root. Verification checks only
the final root, including public-key checks and public-input construction.

| Votes | Rate | Root hash | Root proving | Final verification | Estimated proof | Serialized, without keys |
|---|---:|---|---:|---:|---:|---:|
| 500 | 1/2 | Poseidon1 | 0.723 s | 66.42 ms | 281.2 KiB | 350.4 KiB |
| 500 | 1/2 | BLAKE2s | 0.737 s | 19.03 ms | 281.2 KiB | 350.4 KiB |
| 500 | 1/8 | Poseidon1 | 0.725 s | 37.97 ms | 141.0 KiB | 177.6 KiB |
| 500 | 1/8 | BLAKE2s | 0.783 s | 14.80 ms | 140.1 KiB | 176.4 KiB |
| 1,000 | 1/2 | Poseidon1 | 0.953 s | 68.81 ms | 267.2 KiB | 335.6 KiB |
| 1,000 | 1/2 | BLAKE2s | 0.946 s | 20.67 ms | 266.6 KiB | 334.7 KiB |
| 1,000 | 1/8 | Poseidon1 | 0.888 s | 39.66 ms | 150.8 KiB | 189.7 KiB |
| 1,000 | 1/8 | BLAKE2s | 0.949 s | 16.04 ms | 149.7 KiB | 188.4 KiB |

Root proving is the mean of three calls after one warmup; verification
is the mean of 30 warm calls. Proving uses 32 threads. Setup and proof
decoding are excluded. The table's proving time excludes the leaves;
estimated sequential totals for the BLAKE2s rows are 1.55, 2.17, 2.57
and 3.53 s respectively. Proof sizes use the library's packed-field
estimate. The serialized sizes include the aggregate core and proof
encoding, excluding signer public keys. Neither size column represents
a complete Leios certificate.

**This is a performance experiment with an unreviewed hash adapter.**
Its BLAKE2s state update is not a permutation, although it uses the
existing permutation interface. The upstream security argument does
not automatically carry over. Public-input hashing remains Poseidon1,
and the unchanged guest verifier cannot consume a BLAKE2s root as a
child. All tested proofs verified and the negative checks passed;
these checks do not establish cryptographic soundness.

The local [patch](koalabear/mixed-outer-hash.patch), raw logs and summary,
and [build commands](BUILD.md#poseidon-leaves-with-a-blake2s-root)
preserve the experiment.

## Without AVX-512

A paired comparison on the same AWS host disables AVX-512 with
`-C target-cpu=native -C target-feature=-avx512f`. It retains AVX2, GFNI
and carry-less multiplication. Both builds use `b95e8945`, the leaf-rate
patch, rustc 1.101.0-nightly (2026-09-28), the same cached signatures and
32 workers. The comparison isolates AVX-512 on this host.

Recursive configurations use two equal leaves: XMSS at rate 1/4,
SPHINCS at 1/2, and roots at 1/16. Their proving times are sequential
estimates, adding two leaf medians to the root median. The single-proof
control uses rate 1/2.

| Configuration | Votes | Prove, native | Prove, no AVX-512 | Verify, native | Verify, no AVX-512 | Peak RAM, native | Peak RAM, no AVX-512 |
|---|---:|---:|---:|---:|---:|---:|---:|
| XMSS, two leaves + root | 500 | 1.110 s | 1.331 s | 5.671 ms | 5.225 ms | 6.81 GiB | 6.81 GiB |
| XMSS, two leaves + root | 1,000 | 1.611 s | 1.959 s | 5.315 ms | 5.810 ms | 6.86 GiB | 8.20 GiB |
| SPHINCS, two leaves + root | 500 | 3.190 s | 3.734 s | 5.216 ms | 5.352 ms | 12.34 GiB | 15.05 GiB |
| SPHINCS, two leaves + root | 1,000 | 5.765 s | 6.690 s | 4.917 ms | 5.543 ms | 24.24 GiB | 29.66 GiB |
| XMSS, single proof | 1,000 | 0.961 s | 1.160 s | 5.206 ms | 6.122 ms | 10.15 GiB | 13.56 GiB |

Disabling AVX-512 increases estimated recursive proving time by 16-22%.
Peak memory is nearly unchanged for 500-vote XMSS recursion and rises
20-22% for the other recursive configurations. The single-proof control
uses 34% more memory. Reported proof sizes are unchanged. Final-proof
verification remains around 5-6 ms; process timing ranges overlap in
three of the four recursive comparisons.

Each build and configuration ran in three processes, with randomized
pair order. Each process discarded one proving warmup, measured three
proving passes and verified its final proof three times. Proving values
are medians of nine passes; verification values are medians of three
process means. Memory is the largest whole-process RSS. All 54 processes
completed successfully. Compiler feature checks and binary inspection
confirmed AVX-512 was disabled. The [build guide](BUILD.md#avx-512-comparison)
gives the compiler settings and comparison commands.

## Other findings and limits

- Proving uses multiple cores. At 1,000 votes and rate 1/2, 4, 8, 16
  and 32 workers take 3.654, 2.003, 1.249 and 1.107 s respectively.
- The SHA3-256 branch costs 2.8 times the proving time and 3.2 times
  the memory at 500 votes and rate 1/2, compared with its own BLAKE2s
  base commit, with little change in proof size. Its
  single 1,000-vote proof was rejected after exceeding the configured
  commitment-size limit; two leaves and a recursion step verified.
  No SHA-256 variant was available in the upstream checkout inspected
  on 2026-09-30; these measurements do not measure SHA-256.
