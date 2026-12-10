# leanVM measurement history

Detailed measurements and investigations from 2026-09-29 through 2026-10-09.
The main build uses commit `b95e8945`; branch comparisons identify
their own revisions in the build guide.
The [README](README.md) summarizes the results for 500 and 1,000 votes;
[BUILD.md](BUILD.md) contains the commands and source revisions.
Raw AWS logs and the terminal transcript are retained locally and are
not included in the repository.

Dated entries retain their measurement context. Later sections record
follow-up runs; conclusions below identify where those runs changed an
earlier interpretation. Host addresses and machine-state notes describe
the recorded sessions, not the current benchmark environment.

## What the code is, as of this commit

- A minimal zkVM over a 64-bit binary field with a 192-bit extension,
  WHIR/Ligerito polynomial commitments, Flock batch proving for the hash
  circuit, Binius-style ring switching. Hash: BLAKE2s, described by the
  authors as a placeholder (SHA-2, SHA-3, BLAKE3 under consideration).
  Not zero-knowledge. An ISA move to RISC-V is planned. The previous
  design (KoalaBear field, Poseidon1) lives on a `koalabear` branch.
- Soundness claims: 128-bit round-by-round in the ROM, 64-bit QROM,
  proven Johnson list-decoding regime, no proximity-gap conjecture.
- leanXMSS: 16-byte digests, WOTS with 42 chains of length 8 and a
  target-sum encoding (about 2^15 grinding trials per signature), Merkle
  tree of height 32 so a key covers 2^32 epochs, one message per epoch.
  Signature 1,208 B, public key 32 B, 133 hashes to verify. The pinned
  formal statement establishes 127-bit classical security in the random
  oracle model for full-tree key generation under its usage limits.
  Restricted epoch-range key generation is outside that theorem; it
  does not establish quantum security of the complete aggregate scheme.
- leanSPHINCS: the stateless variant, same digest size. Signature
  4,924 B, public key 32 B, 497 hashes to verify, key generation 1.38M
  hashes.
- The aggregation statement: a node verifies raw XMSS signatures grouped
  by (epoch, message), raw SPHINCS signatures each with its own message,
  and up to 16 child proofs of the same program, and publishes the
  sorted deduplicated signer set as a digest. Up to 2^16 keys per
  aggregate. Stake weights are not part of the statement; a Leios
  verifier would recompute the signer-set digest from the committee list
  and sum stake outside the proof.

## Why the rate stops at 1/16

The rate exponent is capped at 4 by a constant in the WHIR
configuration (`crates/pcs/src/whir_config.rs`) and again by the
command-line parser (`src/main.rs`). We tried raising both to 8 to see
how far the proof would shrink. The build succeeds and a standalone
workload proves at rate 1/32 (a small Fibonacci trace: 102.5 KiB,
0.44 GiB), but every aggregation run then aborts while building the
guest's per-rate verifier table:

```
stacked whir config: "L5: no eta candidate satisfies 128-bit Johnson/OOD
soundness at rate 1/2^20"
```

The project's own check of the supported window
(`supported_window_is_configurable` in `crates/lean_vm/src/pcs.rs`)
names the first failure: trace size 2^28 at exponent 5. Each fold in
the WHIR ladder raises the running inverse rate, so a fine starting
rate reaches a level where no slack value meets the 128-bit
round-by-round target in the proven Johnson regime. The cap of 4 is
therefore the largest exponent at which every trace size in the window
is configurable at the stated security level. Going finer means
lowering the security target or changing the folding schedule, and
neither is a benchmark knob.

What the measured points already say: at 1,000 votes the proof goes
314, 218, 183, 164 KiB across exponents 1 to 4, close to 122 + 192/r
KiB. Even if the ladder allowed 1/256, that curve lands near 145 KiB,
and the memory would be about 480 GiB. The rate lever is exhausted at
about 160 KiB for a single proof of this size at 128 bits.

The scratch changes were discarded after this investigation.

## Results, laptop, 2026-09-29

leanVM `b95e8945`, nightly rustc 1.99 (2026-07-05), release build with
`target-cpu=native`, laptop otherwise idle. Sizes and memory are as the
tool prints them (KiB, GiB). "Prove" is the whole aggregate call for one
node; for the recursion row it is the recursion step alone, the two
leaves having been proved beforehand. The M4 Max rows are the authors'
README figures for the same commands.

| Run | Votes | RS rate | Proof | Prove | Verify | Peak RAM |
|---|---|---|---|---|---|---|
| Authors, M4 Max | 900 XMSS | 1/2 | 317.4 KiB | 0.545 s | 4.0 ms | 7.4 GiB |
| Here, 3 repeats | 900 XMSS | 1/2 | 317.4 KiB | 1.48 s, ±6% | 8.4 ms | 7.2 GiB |
| Here, 3 repeats | 500 XMSS | 1/2 | 301.4 KiB | 1.24 s, ±2% | 5.8 ms | 6.7 GiB |
| Here, 3 repeats | 1,000 XMSS | 1/2 | 314.3 KiB | 2.97 s, ±9% | 11.5 ms | 13.3 GiB |
| Here | 900 XMSS | 1/4 | 218.0 KiB | 1.74 s | 5.7 ms | 8.2 GiB |
| Here | 900 XMSS | 1/8 | 180.8 KiB | 2.38 s | 5.9 ms | 10.2 GiB |
| Authors, M4 Max | 245 SPHINCS | 1/2 | 299.9 KiB | 0.831 s | 3.6 ms | 9.3 GiB |
| Here | 245 SPHINCS | 1/2 | 299.9 KiB | 2.23 s | 9.1 ms | 9.0 GiB |
| Here, 2-to-1 recursion over two 450-vote leaves, step only | 900 XMSS | 1/2 | 309.9 KiB | 0.84 s | 7.3 ms | 3.8 GiB |

Not run on the laptop: 1,000 votes at rates 1/4 and finer, and 900 at 1/16. The
1,000-vote run at rate 1/4 was killed by the kernel for memory on this
30 GB machine with about 12 GB free, and the others would need more
still.

Recursion shapes for 1,000 votes, laptop, rate 1/2, single pass. The
root rows time the root step alone; the leaves are proved beforehand
and in practice on other machines.

| Node | VM steps | Proof | Prove | Verify | Peak RAM |
|---|---|---|---|---|---|
| leaf, 250 votes | 279,320 | 289.0 KiB | 0.66 s | 5.4 ms | 3.5 GiB |
| leaf, 500 votes | about 550,000 | 301.4 KiB | 1.24 s | 5.8 ms | 6.7 GiB |
| root over 2 leaves of 500 | 732,653 | 310.6 KiB | 0.80 s | 10.4 ms | 6.8 GiB |
| root over 4 leaves of 250 | 1,402,866 | 323.8 KiB | 1.50 s | 10.8 ms | 7.3 GiB |

The difference between the two roots, 670,000 steps for two more
children, puts one child at about 335,000 VM steps, and a raw vote
costs about 1,100 (995,578 steps for 900 votes), so verifying a child
inside the VM costs what 300 votes would. The benchmark CLI does one
level with up to 16 children (`--n`); a deeper tree needs the library
call, since a node can take children and raw votes in one statement.

Leaves and root at different rates, laptop, two leaves of 100 votes,
root at rate 1/8, with leaf-rate.patch applied to
the benchmark:

| Leaves at | Root proof | Root step | Verify | Root peak RAM |
|---|---|---|---|---|
| 1/8 (CLI default, same as root) | 161.2 KiB | 1.32 s | 12.7 ms | 3.5 GiB |
| 1/2 | 171.1 KiB | 1.78 s | 15.9 ms | 4.5 GiB |

The library accepts the mix: the root reads each child's rate from the
child's proof and has verifier tables for every rate in range. But a
coarser child proof carries more queries, so it costs the root more to
verify: leaves at 1/2 made the root's step 35% slower and its proof
10 KiB larger. The cheap leaves are paid for in the root.

## Results, AWS r7i.8xlarge, 2026-09-29

Same commit and toolchain, default build. Xeon Platinum 8488C, 16
cores as 32 threads, 247 GB. Three measured passes per run. The terminal
transcript (`aws-r7i-2026-09-29.txt`) and per-run logs (`aws-logs/`) are
retained locally and are not included in the repository.

Committee sizes against the rate:

| Votes | RS rate | Proof | Prove | Verify | Peak RAM |
|---|---|---|---|---|---|
| 500 XMSS | 1/2 | 301.4 KiB | 0.563 s | 5.9 ms | 5.2 GiB |
| 500 XMSS | 1/4 | 210.6 KiB | 0.651 s | 6.1 ms | 6.0 GiB |
| 500 XMSS | 1/8 | 175.1 KiB | 0.821 s | 4.7 ms | 7.8 GiB |
| 500 XMSS | 1/16 | 157.1 KiB | 1.149 s | 4.6 ms | 15.3 GiB |
| 1,000 XMSS | 1/2 | 314.3 KiB | 1.086 s | 5.4 ms | 10.1 GiB |
| 1,000 XMSS | 1/4 | 218.4 KiB | 1.278 s | 5.5 ms | 11.9 GiB |
| 1,000 XMSS | 1/8 | 182.9 KiB | 1.679 s | 5.2 ms | 15.4 GiB |
| 1,000 XMSS | 1/16 | 164.3 KiB | 2.399 s | 4.6 ms | 30.2 GiB |
| 500 SPHINCS | 1/2 | 355.4 KiB | 2.854 s | 5.9 ms | 24.2 GiB |

Two 500-vote leaves joined by one recursion step. The shipped CLI proves
leaves and step at one rate (the rows where the two rates agree,
2026-09-29); the other rows use leaf-rate.patch to
set the leaf rate separately (2026-09-30). The leaf columns are the
500-vote rows of the committee-size table above, since the recursion
command times only the step. "Total proving time" is both leaves and
the step on one machine. The last two rows are the single 1,000-vote
proofs at the same step rates. The bold row is the recommended shape.

| Leaves at | Step rate | Leaf prove (each) | Leaf peak RAM | Step VM steps | Step prove | Step peak RAM | Total proving time | Proof | Verify |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1/2 | 1/2 | 0.563 s | 5.2 GiB | 732,653 | 0.419 s | 5.3 GiB | 1.55 s | 310.6 KiB | 6.4 ms |
| 1/4 | 1/4 | 0.651 s | 6.0 GiB | 537,431 | 0.328 s | 6.0 GiB | 1.63 s | 190.6 KiB | 5.3 ms |
| 1/2 | 1/8 | 0.563 s | 5.2 GiB | 732,653 | 0.516 s | 5.6 GiB | 1.64 s | 176.6 KiB | 5.7 ms |
| 1/4 | 1/8 | 0.651 s | 6.0 GiB | 537,431 | 0.370 s | 6.0 GiB | 1.67 s | 161.8 KiB | 5.8 ms |
| 1/8 | 1/8 | 0.821 s | 7.8 GiB | 465,554 | 0.416 s | 7.8 GiB | 2.06 s | 160.5 KiB | 5.4 ms |
| 1/2 | 1/16 | 0.563 s | 5.2 GiB | 732,653 | 0.686 s | 9.3 GiB | 1.81 s | 157.1 KiB | 4.8 ms |
| **1/4, recommended** | **1/16** | **0.651 s** | **6.0 GiB** | **537,431** | **0.502 s** | **6.8 GiB** | **1.80 s** | **145.3 KiB** | **5.6 ms** |
| 1/8 | 1/16 | 0.821 s | 7.8 GiB | 465,554 | 0.507 s | 8.3 GiB | 2.15 s | 145.3 KiB | 8.5 ms |
| 1,000 in one proof | 1/8 |  |  |  |  | 15.4 GiB | 1.68 s | 182.9 KiB | 5.2 ms |
| 1,000 in one proof | 1/16 |  |  |  |  | 30.2 GiB | 2.40 s | 164.3 KiB | 4.6 ms |

The leaf rate sets the root's trace: a finer child proof carries fewer
queries, so verifying it in the VM costs fewer steps, 733,000 for
leaves at 1/2, 537,000 at 1/4, 466,000 at 1/8. But the proof size and
most of the step time follow the committed size, which rounds the
trace up to a power of two: leaves at 1/4 and 1/8 both commit
2^24.09 words at the step and produce the same 145.3 KiB proof, while
leaves at 1/2 push the step to 2^24.89 and cost 12 KiB more. So leaves
at 1/4 are the sweet spot for this committee size. Compared with
leaves at 1/2 they add 0.09 s per leaf and take 0.15 to 0.18 s off the
step, for the same total, a 15 KiB smaller proof, and at step rate
1/16 a step peak 2.5 GiB lower. Leaves at 1/8 cost 0.17 s and 1.8 GiB
more each for a step that is no faster and a proof that is no smaller.
The 8.5 ms verification in that row is out of line with the 5 to 6 ms
of every other run and is probably noise; it has not been rerun.

For 1,000 XMSS votes, the preferred measured shape uses leaves at 1/4
and the root at 1/16: 145 KiB for 1.8 s of proving on one machine with no
node above 6.8 GiB, against 164 KiB, 2.4 s and 30 GiB for one 1,000-vote
proof at the same rate. No local result is recorded for this
1,000-vote XMSS shape with both levels at 1/16. The later
[500-vote XMSS sweep](#xmss-rate-sweep-at-500-votes-2026-10-02) and
[1,000-vote SPHINCS sweep](#sphincs-leaf-and-root-rate-sweep-2026-10-02)
do include that rate pair.

SHA3-256 branch against its base commit ([SHA3 build commands](BUILD.md#sha3-256-instead-of-blake2s), 2026-09-30).
Rate 1/2, three measured passes. "Committed" is the TOTAL_COMMITTED
the tool prints, the size of the polynomial the PCS commits to. The
recursion rows time the step alone.

| Run | Hash | VM steps | Committed | Proof | Prove | Verify | Peak RAM |
|---|---|---|---|---|---|---|---|
| 500 XMSS | BLAKE2s (base) | 876,081 | 2^25.9 | 322.0 KiB | 0.832 s | 7.4 ms | 7.9 GiB |
| 500 XMSS | SHA3-256 | 929,788 | 2^27.4 | 327.0 KiB | 2.301 s | 10.2 ms | 25.0 GiB |
| 1,000 XMSS | BLAKE2s (base) | 1,747,831 | 2^26.9 | 336.0 KiB | 1.594 s | 7.6 ms | 15.6 GiB |
| 1,000 XMSS | SHA3-256 | | about 2^28.4 | rejected | 4.5 s per pass | | 51 GiB |
| 2x500 step | BLAKE2s (base) | 737,444 | 2^24.9 | 309.6 KiB | 0.499 s | 7.1 ms | |
| 2x500 step | SHA3-256 | 859,224 | 2^25.9 | 322.9 KiB | 0.915 s | 10.8 ms | |

SHA3 costs 2.8 times the proving time and 3.2 times the memory at
500 votes for a proof 5 KiB larger, in line with the authors' A/B.
The VM trace grows only 6%, since the hash count barely changes; the
cost is the witness, whose committed size grows 2.8 times.

The 1,000-vote SHA3 run proved (about 4.5 s and 51 GiB per pass) and
the native verifier then rejected the proof with
`Snark(PublicInput)`: the committed size crossed 2^28, the ceiling
the PCS is configured for on every branch (`MAX_MU` in
`crates/lean_vm/src/pcs.rs`), and the prover does not check the
ceiling itself. With SHA3, 1,000 votes therefore need two leaves and
a step: 5.5 s on one machine or 3.2 s wall with the leaves in
parallel, against 2.2 s and 1.3 s for BLAKE2s on the same base, and
1.6 s for a single BLAKE2s proof. The step is 1.8 times slower
because the child proofs carry more hashes to verify. Verification
stays at 10 to 11 ms.

SHA3 is a sponge over a 1,600-bit state, so this measures Keccak
against BLAKE2s and says little about SHA-256, a 64-byte-block ARX
design much closer to BLAKE2s in circuit shape. Nobody has built a
SHA-256 variant of leanVM to measure: the authors' comparison script
(`doc/bench_blake3_vs_sha2_vs_sha3.sh`) expects a `sha2` branch, but
none exists upstream as of 2026-09-30. A variant is the same scope as
the `sha3` commit, a new VM opcode, a Flock circuit for the
compression, and changes to the Merkle tree, the guest and both
signature schemes. The outcome is predictable to within a factor: a
SHA-256 compression is about 1.5 to 2 times a BLAKE2s compression in
non-linear gates, and its padding turns every 64-byte input, which is
every Merkle node, into two compressions, so 2 to 3 times the proving
cost, the same band as Keccak. This was an unmeasured estimate. A SHA-256 comparison would need
its own pinned implementation and matching build commands.

No decision of ours hangs on the number. We are tracking leanVM, not
choosing its hash. BLAKE2s is a standardized hash (RFC 7693), the
Cardano node already carries the BLAKE2 family, and the one reason to
prefer SHA-256 is NIST approval (FIPS 180-4), which a consensus vote
scheme does not need. What the Keccak measurement establishes is the
cost of this particular replacement: SHA3-256 costs 2.8 times as much
proving in the measured 500-vote comparison. Other hash replacements
need their own measurements. If Cardano
ever wanted its own hash inside the votes, the candidate would be
BLAKE2b, and it would not be cheaper: 64-bit additions and twelve
rounds against BLAKE2s's 32-bit additions and ten make a BLAKE2b
compression roughly 2.4 times the non-linear gates, with no gain from
its 128-byte block on inputs of 64 bytes or less. That would be its
own measurement, and a different branch, not the SHA-256 one.

The previous design, KoalaBear and Poseidon1, against main
([KoalaBear build commands](BUILD.md#koalabear-and-poseidon), 2026-09-30). Single proof, three measured passes, against the
main-branch rows of the committee-size table above:

| Votes | Rate | Koalabear prove | Main prove | Koalabear proof | Main proof | Koalabear RAM | Main RAM |
|---|---|---|---|---|---|---|---|
| 500 | 1/2 | 0.523 s | 0.563 s | 299 KiB | 301 KiB | 5.3 GiB | 5.2 GiB |
| 1,000 | 1/2 | 0.965 s | 1.086 s | 327 KiB | 314 KiB | 9.7 GiB | 10.1 GiB |
| 1,000 | 1/4 | 1.295 s | 1.278 s | 220 KiB | 218 KiB | 10.4 GiB | 11.9 GiB |
| 1,000 | 1/8 | 1.976 s | 1.679 s | 181 KiB | 183 KiB | 11.1 GiB | 15.4 GiB |
| 1,000 | 1/16 | 3.376 s | 2.399 s | 159 KiB | 164 KiB | 13.2 GiB | 30.2 GiB |

Two 500-vote leaves and one step, leaves and step at the same rate,
step only:

| Rate | Koalabear leaf (each) | Koalabear step | Koalabear root proof | Main step | Main root proof |
|---|---|---|---|---|---|
| 1/2 | 0.523 s | 0.653 s | 267 KiB | 0.419 s | 311 KiB |
| 1/8 | 0.992 s | 0.673 s | 150 KiB | 0.416 s | 161 KiB |

The two designs are the same performance class. Proof size is the
same curve to within a few KiB at every rate, since it is WHIR's,
not the field's or the hash's; the koalabear root proof after
recursion is smaller. Proving is 8 to 11% faster on koalabear at
rate 1/2, equal at 1/4, and 18 to 40% slower at 1/8 and 1/16, and its
recursion step is 1.6 times slower. Memory is where koalabear wins:
13 GiB against 30 at 1/16, a 31-bit codeword word against a 192-bit
one. VM cycle counts do not compare across the two ISAs (642 cycles
per vote with Poseidon as a wide table, about 1,100 with BLAKE2s
compressions). The comparison is at 124 against 128 bits, with an
algebraic hash the project no longer wants to rely on.

Worker threads, 1,000 votes at rate 1/2:

| Workers | Prove |
|---|---|
| 4 | 3.654 s |
| 8 | 2.003 s |
| 16 | 1.249 s |
| 32 | 1.107 s |

Portable build: the x86-64-v3 run measured 117 s to prove and 192 ms
to verify, a hundred times the default. That target omits PCLMULQDQ,
the carry-less multiply that GF(2^64) multiplication is built on, so
the arithmetic fell to a bit-serial path. It is a misconfigured test;
the [portable build commands](BUILD.md#portable-build) use haswell,
which keeps the instruction. No corrected-run result is recorded in the
local logs checked on 2026-10-14.

## What was learned

These observations summarize the September measurements, with later
results noted where they change the interpretation.

- On an AWS r7i.8xlarge (32 vCPUs), 500 votes prove in 0.56 s and
  1,000 in 1.09 s at rate 1/2, with verification at 5 to 6 ms whatever
  the size and rate. That is 2.2 to 2.7 times faster than the laptop
  and about 1.8 times slower per signature than the authors' M4 Max.
- The rate knob at 1,000 votes takes the proof from 314 to 164 KiB for
  2.2 times the proving time and 3 times the memory, and memory doubles
  per step at the fine end (15 to 30 GiB from 1/8 to 1/16). Fitting the
  four points gives about 122 + 192/r KiB, so even 1/256 would sit
  near 145 KiB. The knob does not reach the 90,112-byte body cap.
- Recursion is the cheap size lever. Two 500-vote leaves and one step at
  rate 1/8 give a 160 KiB proof for a 0.42 s step and 7.8 GiB, against
  183 KiB, 1.68 s and 15.4 GiB for one 1,000-vote proof at the same
  rate. The leaves at rate 1/8 prove in 0.821 s each. Running them on
  separate machines is an unmeasured parallelization option. Leaves and root may use different rates, and the leaf rate
  sets the root's trace: a finer child proof has fewer queries and is
  cheaper to verify in the VM, but the proof size is quantized by the
  committed size, so beyond a point finer leaves cost more and buy
  nothing. For two 500-vote leaves that point is 1/4. The preferred measured shape
  for 1,000 XMSS votes is leaves at 1/4 and the step at 1/16: 145 KiB, 0.50 s for
  the step and 6.8 GiB, or an estimated sequential total of 1.8 s,
  against 164
  KiB, 2.4 s and 30 GiB for a single proof. Leaves at 1/2 give 157 KiB
  for the same total, and leaves at 1/8 give the same 145 KiB for 0.35 s
  more.
- The original laptop comparison at rate 1/2 found that four 250-vote
  XMSS leaves made the root about 1.9 times slower than two 500-vote
  leaves. This does not establish a general minimum leaf size. The
  later AWS tests found two 250-vote leaves effective for 500 XMSS
  votes, giving a 144.5 KiB proof. At 1,000 SPHINCS votes, four
  250-vote leaves reduced memory but increased proof size and estimated
  sequential proving time relative to two 500-vote leaves. Deeper
  trees and concurrent leaf proving were not measured.
- Proving scales almost linearly to 16 worker threads, one per
  physical core, and gains 11% more from the second hyperthread. With
  8 worker threads 1,000 votes take 2.0 s, with 4 they take 3.7 s.
- The stateless variant at 500 votes costs 2.85 s and 24 GiB for a
  355 KiB proof, five times the XMSS proving time and 4.7 times its
  memory.
- The authors' numbers reproduce in shape on x86. This
  laptop is 2.7 times slower than the M4 Max at 900 votes and 2.1 times
  slower on verification, with the same proof size and memory. Proof
  size and memory are properties of the trace, not the machine.
- The reported final-proof verification times do not establish a
  complete Leios certificate timing fit. The numerical budget in
  [PQ-LEIOS §3](../../reports/PQ-LEIOS.md#3-the-real-constraint-set)
  remains to be established, including public-input processing, quorum
  checks and the time left after vote arrival. Preferred XMSS proofs
  are about 145 KiB, still above the 90,112-byte body cap.
- Proof size barely moves with the vote count (301 KiB at 500, 317 at
  900, 314 at 1,000). The rate knob is the lever: 1/2 to 1/8 takes the
  proof from 317 to 181 KiB for 0.9 s more proving and 3 GiB more
  memory.
- There is a cliff between 900 and 1,000 votes: time and memory double
  because the trace crosses 2^20 VM steps. Committee sizes should be
  chosen with that boundary in mind, or the votes split over two leaves
  and joined by one recursion step, which took 0.84 s and 3.8 GiB here.
- The stateless leanSPHINCS variant costs about four times the vote
  size (4,924 against 1,208 bytes) and about five and a half times the
  proving per vote in the initial rate-1/2 comparison, with a larger
  proof (355.4 KiB versus 301.4 KiB at 500 votes).
- The initial laptop runs at rate 1/2 used about 7 to 13 GiB during
  proving. Later AWS runs show that memory depends strongly on rate
  and proof shape. Proving memory is borne by the aggregator; these
  measurements do not establish verifier memory requirements.
- The hash choice costs more than any other knob measured. The
  authors' SHA3-256 branch proves 500 votes 2.8 times slower (2.30 s
  against 0.83 s on the same base commit) with 3.2 times the memory,
  and a single 1,000-vote proof no longer fits the PCS's 2^28
  committed-size ceiling, so it needs recursion. The VM trace barely
  grows; the Keccak witness is four times a BLAKE2s compression's.
  This is a Keccak measurement, not a SHA-256 one.
- The move from KoalaBear and Poseidon1 to binary fields and BLAKE2s
  cost nothing in proof size and little in proving time: the frozen
  koalabear branch is 8 to 11% faster at rate 1/2 and 18 to 40% slower
  at the fine rates, at 124 rather than 128 bits and with an
  algebraic hash. Its one clear advantage is memory, 13 GiB against
  30 at rate 1/16 for 1,000 votes.

## Caveats carried into the report

- BLAKE2s is a placeholder hash by the authors' own statement; a
  switch to SHA-2 or SHA-3 would change proving time. The SHA3-256
  branch measured 2.8 times slower ([SHA3 build commands](BUILD.md#sha3-256-instead-of-blake2s)); SHA-256 was not measured; the 2 to 3 times estimate remains
  unverified. Cardano hashes
  with BLAKE2b, the 64-bit sibling, which would cost more per
  compression than BLAKE2s, not less ([SHA3 build commands](BUILD.md#sha3-256-instead-of-blake2s)).
- The statement is Ethereum-shaped: no stake weights (the verifier would
  sum stake over the published signer set), epoch and message grouping
  that Leios would map slots and announcing RB hashes onto, and a 2^16-key cap per
  aggregate.
- The project describes itself as not production ready; formal
  verification of the VM is in progress and the instruction set is
  slated to move to RISC-V.

## Individual leanXMSS, 64 KES periods, 2026-10-02

The individual harness calls the unmodified
`xmss` library at `b95e8945d4f946b127f2624a50b8f90d7e6adf50` on the
AWS r7i.8xlarge. This build uses rustc 1.101.0-nightly
(`c1070d693`, 2026-09-28), release optimization and
`target-cpu=native`. This compiler differs from the earlier aggregation
runs. There are no local changes to the XMSS, primitives or parallel
crates, Cargo.lock or compiler configuration. The existing aggregation
benchmark patch is unrelated to this example.

Three distinct deterministic test keys each activate indices
3,000,000,000 through 3,008,294,399 inclusive: 8,294,400 positions,
equivalent to 64 periods of 129,600 slots. The height remains 32.
Key generation computes the entire active range, with deterministic
fillers outside it. The library retains a small upper tree and caches
one lower subtree; each full lower subtree spans 4,096 slots here.
It does not retain 8.3 million independent secret keys in memory.

| Operation | Samples | Median | Mean | 95th percentile | Maximum |
|---|---:|---:|---:|---:|---:|
| Key generation, 32 workers | 3 | 19.787 s | 19.797 s | not meaningful with 3 samples | 19.833 s |
| Signing, subtree cached | 3,072 | 8.813 ms | 12.910 ms | 38.673 ms | 121.233 ms |
| Signing, new full subtree | 24 | 172.030 ms | 173.134 ms | 199.106 ms | 203.816 ms |
| Prepare a full subtree | 3 | 160.436 ms | 160.693 ms | not meaningful with 3 samples | 161.760 ms |
| Verify, per-call batch means | 30 batches | 16.623 µs | 16.606 µs | 16.862 µs | 16.885 µs |

Key-generation times were 19.770, 19.833 and 19.787 s, with 32
workers on 16 physical cores. Signing and verification each use one
execution thread. Verification runs 307,200 timed calls across the
three keys, reusing their signatures in memory. Its percentiles are
across batch means, not individual verification latencies. Cached
signing uses 1,024 consecutive positions in one prepared full subtree
per key; the randomizer search explains its variable latency. Timed
calls include the whole signing API, including grinding and copying
the authentication path. Each signature uses a 32-byte test message
digest; hashing application payloads, serialization and persistent
state handling are outside these timings.

The first sign after key generation had a median of 35.679 ms
(range 28.194–54.348 ms). The range starts only 512 positions before a
subtree boundary, so this builds a partial subtree. It must not be
used as the cost of a full subtree transition. Eight subsequent
transitions per key measure the full 4,096-position cost in the table.
A separate `prepare()` call measures moving that work ahead of
signing; the three subsequent signing calls took 8.552, 13.656 and
1.680 ms. The 3,072-sample cached-signing distribution is the better
estimate of signing latency once prepared.

Every generated signature verified: 3,102 checks in addition to the
timed repeated verification. All 12,288 tamper checks rejected changed
messages, indices, authentication paths or public keys. Six signing
attempts outside the key ranges were rejected. The small 16-position
control also passed 20 positive checks, 64 tamper checks and two
out-of-range checks. All processes exited successfully.

The signature is 1,208 B and the public key 32 B. Each serialized
secret key is 65,328 B (63.80 KiB), including the stored upper tree but
excluding the transient lower-subtree cache. GNU `time` reports peak
process RSS of 4,268, 4,264 and 4,316 KiB; these are whole-process
measurements, not per-operation memory measurements.

Raw logs, source snapshot and metadata
and the machine-readable summary
retain the evidence. The [build guide](BUILD.md#individual-leanxmss-benchmark)
has the commands. The AWS instance was left running after the trials.

## Individual leanSPHINCS, 2026-10-02

The leanSPHINCS harness calls the
unmodified `sphincs` crate at
`b95e8945d4f946b127f2624a50b8f90d7e6adf50` on the same AWS
r7i.8xlarge used for the individual leanXMSS run. The compiler is
rustc 1.101.0-nightly (`c1070d693`, 2026-09-28), with release
optimization and `target-cpu=native`. No changes to the library,
primitives, thread pool, lockfile or compiler configuration were needed.

Parameters are BLAKE2s with 16-byte digests, three hypertree layers
of heights 12, 7 and 7, 42 Winternitz chains of eight positions,
encoding target sum 191, and 14 transmitted FORS trees of height 10.
There are 2^26 few-time key positions, with a lifetime budget of 2^24
signing requests per key. This is the standard pinned configuration;
there is no active slot range to configure.

| Operation | Samples | Median | Mean | 95th percentile | Maximum |
|---|---:|---:|---:|---:|---:|
| Key generation, 32 workers | 3 | 10.253 ms | 10.287 ms | not meaningful with 3 samples | 10.377 ms |
| Signing | 3,072 | 22.783 ms | 23.253 ms | 28.522 ms | 41.404 ms |
| Verify, per-call batch means | 30 | 62.404 µs | 62.427 µs | 62.622 µs | 62.712 µs |

Key generation uses 32 workers and builds only the height-12 top
tree, retaining 64 public nodes (1,024 B) as a cache. Signing is
sequential and includes message-digest grinding, FORS construction,
the three Winternitz signatures and their authentication paths. The
lower trees are rebuilt as needed within each call. There is no
separate preparation stage in this benchmark. Three distinct keys
each sign 1,024 different 32-byte message digests, after a separate
warmup key and signature in each process. Seeds are deterministic test
inputs, unsuitable for production keys.

Verification runs ten batches of ten passes over each key's 1,024
signatures, totaling 307,200 calls. Its statistics describe per-call
batch means with warm inputs, rather than individual-call latency
percentiles. The sample counts and timing boundaries match the earlier
leanXMSS run, whose ordinary signing measurements use a prepared
subtree. Both exclude payload hashing, serialization, key reload,
persistent state handling and transport.

All 3,072 measured signatures verified and survived serialization
roundtrips. All 15,360 negative checks rejected a changed message,
randomizer, Merkle path, FORS secret or public key. An extra repeated
signing call per key returned the identical signature. The eight-sample
smoke test also passed its positive checks, serialization roundtrips,
40 tamper checks and deterministic-repeat check. All processes exited
successfully.

The public key is 32 B and each signature is 4,924 B. The 48 B
serialized secret key contains the public parameter and master secret;
loading it reconstructs the top tree and public-node cache. This is
not directly comparable to leanXMSS's 65,328 B encoding, which retains
its upper tree. GNU `time` reports peak process RSS of 7,088, 7,300 and
7,140 KiB. These process measurements include the harness's retained
1,024-signature batch and are not the signer's working-memory cost.

Compared with cached leanXMSS signing, leanSPHINCS has a higher median
and mean but a lower measured 95th percentile. Key generation is much
cheaper because it constructs only the top tree; lower-tree work is
paid during signing. Verification and signatures are larger than
leanXMSS's. The comparison table is in the
[README](README.md#individual-signatures).

Raw logs, source snapshot and metadata
and the summary
retain the evidence. The [build guide](BUILD.md#individual-leansphincs-benchmark)
has commands, and summarize_sphincs_individual.py
regenerates the summary after validating the trial counts. The AWS
instance was left running.


## SPHINCS aggregation at 1,000 votes, 2026-10-02

AWS r7i.8xlarge, 32 workers, commit `b95e8945`. The existing release
binary's embedded compiler identification is rustc 1.101.0-nightly
(2026-09-28), with `target-cpu=native`. Its SHA-256 is
`b84b7f6171adbba2b5463bbe451f75caed6663a23f7af2a47cd25bba15f1dbe6`.
The only tracked source change is the existing leaf-rate override in
`run_recursion`; no source or security parameters were changed for
these runs.

A direct 1,000-SPHINCS aggregate at rate 1/2 failed during warmup with
`ProofError(WitnessOutOfRange { log_committed: 29 })` and exit status
101. The witness requires a padded commitment of size 2^29, but
`crates/lean_vm/src/pcs.rs` sets `MAX_MU = 28`. The guard in
`cpu::prove` rejects it before proof generation. This is an
implementation-size limit, not a verification failure or an
out-of-memory kill. No proving or verification result is reported
for the direct run.

The supported alternative uses two disjoint 500-signature leaves,
then a recursion step, all at rate 1/2. A separate 500-signature
control provides a leaf cost with the same binary. Signer generation
and loading are outside the timed aggregate calls.

| Measurement | 500-vote control | Recursion over two 500-vote leaves |
|---|---:|---:|
| Proving passes | 2.878 / 2.868 / 2.884 s | 0.431 / 0.425 / 0.426 s |
| Proving mean | 2.877 s | 0.427 s |
| Final proof | 355.4 KiB | 309.7 KiB |
| Verification mean | 5.467 ms | 5.887 ms |
| Peak process RAM | 24.199 GiB | 23.792 GiB |
| VM steps | 4,349,324 | 806,961 |
| Exit status | 0 | 0 |

Each successful run performs one discarded proving warmup and three
measured passes, with a two-second cooldown before each measured pass.
It verifies the final proof three times; it does not independently
verify every discarded proof. The recursive parent proves verification
of both child proofs. The peak RSS is for the whole process, including
leaf proving in the recursion run, so it is not the parent's isolated
memory requirement.

The estimated sequential total is 2 × 2.877 s + 0.427 s = 6.181 s,
using the control's mean for both leaves. This is a sum of separately
measured stage costs, not a measured end-to-end latency. The recursion
process's 15.98 s wall time includes leaf construction, compilation,
warmup, three measured parent proofs, cooldowns and verification.

Raw logs, runner scripts and metadata
and the summary
record all three runs. The
[build guide](BUILD.md#sphincs-aggregation-at-1000-votes) gives the
commands. The instance was left running.


## SPHINCS leaf and root rate sweep, 2026-10-02

All 16 combinations of leaf and root rates 1/2, 1/4, 1/8 and 1/16
were measured on two 500-vote SPHINCS leaves, with both leaves using
the same rate. Four separate leaf runs
provide comparable leaf costs. This uses the same r7i.8xlarge,
32 workers, `b95e8945` source and existing binary as the preceding
experiment: rustc 1.101.0-nightly (2026-09-28), native CPU instructions,
and the leaf-rate patch. No security parameters were changed. Runs
were sequential, with no other benchmark sharing the instance.

| Leaf rate | Leaf proof | Prove, mean | Verify, mean | Peak process RAM |
|---|---:|---:|---:|---:|
| 1/2 | 355.4 KiB | 2.878 s | 5.773 ms | 24.130 GiB |
| 1/4 | 248.2 KiB | 3.353 s | 5.180 ms | 28.154 GiB |
| 1/8 | 208.7 KiB | 4.378 s | 4.965 ms | 37.164 GiB |
| 1/16 | 187.2 KiB | 6.240 s | 4.778 ms | 66.737 GiB |

| Leaf rate | Root rate | Final proof | Root prove, mean | Estimated sequential total | Verify, mean | Peak process RAM |
|---|---|---:|---:|---:|---:|---:|
| 1/2 | 1/2 | 309.7 KiB | 0.420 s | 6.176 s | 7.100 ms | 23.877 GiB |
| 1/2 | 1/4 | 213.0 KiB | 0.482 s | 6.238 s | 6.149 ms | 23.922 GiB |
| 1/2 | 1/8 | 177.2 KiB | 0.581 s | 6.337 s | 5.924 ms | 23.805 GiB |
| 1/2 | 1/16 | 157.6 KiB | 0.789 s | 6.545 s | 5.184 ms | 23.929 GiB |
| 1/4 | 1/2 | 286.6 KiB | 0.356 s | 7.062 s | 6.231 ms | 27.890 GiB |
| 1/4 | 1/4 | 201.4 KiB | 0.405 s | 7.111 s | 7.228 ms | 27.932 GiB |
| 1/4 | 1/8 | 169.1 KiB | 0.503 s | 7.209 s | 5.215 ms | 27.892 GiB |
| 1/4 | 1/16 | 152.6 KiB | 0.693 s | 7.399 s | 5.047 ms | 27.992 GiB |
| 1/8 | 1/2 | 264.3 KiB | 0.294 s | 9.050 s | 5.909 ms | 37.001 GiB |
| 1/8 | 1/4 | 190.2 KiB | 0.335 s | 9.091 s | 5.934 ms | 36.997 GiB |
| 1/8 | 1/8 | 162.5 KiB | 0.411 s | 9.167 s | 5.639 ms | 37.027 GiB |
| 1/8 | 1/16 | 144.8 KiB | 0.576 s | 9.332 s | 6.086 ms | 37.117 GiB |
| 1/16 | 1/2 | 264.4 KiB | 0.294 s | 12.774 s | 6.540 ms | 66.427 GiB |
| 1/16 | 1/4 | 191.6 KiB | 0.328 s | 12.808 s | 5.537 ms | 66.483 GiB |
| 1/16 | 1/8 | 161.7 KiB | 0.415 s | 12.895 s | 5.741 ms | 66.535 GiB |
| 1/16 | 1/16 | 144.9 KiB | 0.576 s | 13.056 s | 5.188 ms | 66.473 GiB |

The smallest final proof is **144.8 KiB**, at leaf rate **1/8** and
root rate **1/16**. Leaf rate 1/16 produces 144.9 KiB at the same root
rate, with higher leaf cost and memory. This is the minimum observed
across the tested combinations at the CLI's 0.1 KiB reporting
precision; it is not a claim about every possible recursion shape.
For a faster nearby option, leaves at 1/4 and the root at 1/16 give
152.6 KiB in an estimated 7.399 s, versus 9.332 s for the minimum.

Each of the 20 processes completed with exit status zero, after one
proving warmup and three measured proving passes. The default
cooldown is two seconds before each measured pass. Each process
explicitly verifies its final proof three times, for 60 successful
checks overall; discarded proving passes are not independently
verified. Recursive parents prove verification of their two children.

Estimated sequential totals use twice the separate leaf mean plus
the root mean, excluding signer preparation, compilation, cooldowns
and process startup. They are not measured end-to-end latencies.
Peak process RAM in each recursive run includes generating both
child proofs; it is not the root's isolated memory use. The largest
observed process peak for the selected combination is 37.164 GiB
in the separate leaf run.

Raw logs, runner and metadata
and the summary
retain the measurements. The summary script
checks all 20 completion statuses and the three-pass counts before
producing the JSON. The [build guide](BUILD.md#sphincs-leaf-and-root-rate-sweep)
contains reproduction commands. The instance was left running.


### Choosing for proving time as well as size

The smallest-proof configuration is not the preferred size/time
compromise. Leaves at 1/2 and the root at 1/16 give 157.6 KiB with an
estimated sequential total of 6.545 s, verification of 5.184 ms and
24.130 GiB peak RAM across the leaf and recursive runs. Compared
with the 144.8 KiB minimum, this adds 12.8 KiB and saves 2.787 s,
about 30% of proving time. It is only 0.369 s slower than the fastest
tested combination (both rates 1/2, 6.176 s), whose proof is 309.7 KiB.

The report and README use this compromise as the SPHINCS reference.
The full sweep and smallest-proof result remain above. No dedicated
Leios proving budget was established by these measurements; the
announcement-to-inclusion pipeline window also includes other work.
Even the fastest measured configuration takes over six seconds.
Concurrent leaf proving was not measured, so the sequential estimates
must not be presented as measured parallel latency.


## Four 250-vote SPHINCS leaves, 2026-10-02

The smaller-leaf test keeps 1,000 votes, leaf rate 1/2 and root rate
1/16, but changes two 500-vote leaves into four 250-vote leaves.
All four children feed one root directly, so this still has two proof
layers. The host, 32 workers, `b95e8945` source and existing binary
are unchanged from the preceding rate sweep. A separate 250-vote
aggregate measures the leaf cost.

| Measurement | 250-vote leaf | Root over four 250-vote leaves |
|---|---:|---:|
| Proof | 331.2 KiB | 163.8 KiB |
| Prove, mean | 1.413 s | 1.503 s |
| Verify, mean | 5.389 ms | 5.247 ms |
| Peak process RAM | 12.175 GiB | 18.195 GiB |

The estimated sequential total is 4 × 1.413 s + 1.503 s = 7.155 s.
For comparison, two 500-vote leaves at the same rates give 157.6 KiB
in an estimated 6.545 s, with 24.130 GiB maximum process RSS across
the leaf and root runs. Four leaves reduce that maximum to 18.195 GiB,
about 25% less, but take about 9% longer and add 6.2 KiB to the final
proof. Leaf work falls slightly (5.652 s versus 5.756 s), while root
work rises from 0.789 s to 1.503 s. The two-leaf shape remains the
preferred measured size/time compromise.

Both processes exited zero. Each used one discarded proving warmup,
three measured proving passes with the default two-second cooldown,
and three explicit verification calls on its final proof. The root
proves verification of all four children. These are sequential stage
measurements, not a measurement of concurrent leaf proving or of
end-to-end certificate latency. Process peak RAM includes leaf
construction in the recursive run.

Raw logs, runner and metadata
and the summary
retain the result. The [commands](BUILD.md#four-250-vote-sphincs-leaves)
reproduce the two runs. AWS was left running.


## Two 250-vote leaves for XMSS and SPHINCS, 2026-10-02

Both schemes were tested at 500 votes as two 250-vote leaves feeding
one root. XMSS uses leaf rate 1/4, SPHINCS leaf rate 1/2, and both
roots rate 1/16, matching the chosen rates for their 1,000-vote
configurations. This initial comparison did not establish optimal rates
at 500 votes; the [later XMSS sweep](#xmss-rate-sweep-at-500-votes-2026-10-02)
tested all 16 leaf/root rate pairs for that scheme.
The AWS r7i.8xlarge, 32 workers, `b95e8945` source, native CPU flags
and existing binary are unchanged from the preceding tests. Embedded
compiler identification remains rustc 1.101.0-nightly (2026-09-28).
The binary hash and source diff are preserved in the run metadata.

| Run | Proof | Prove, mean | Verify, mean | Peak process RAM |
|---|---:|---:|---:|---:|
| XMSS, 250-vote leaf at 1/4 | 202.0 KiB | 0.368 s | 5.335 ms | 3.144 GiB |
| XMSS, root at 1/16 over two leaves | 144.5 KiB | 0.569 s | 6.358 ms | 6.789 GiB |
| SPHINCS, 250-vote leaf at 1/2 | 331.2 KiB | 1.423 s | 5.928 ms | 12.121 GiB |
| SPHINCS, root at 1/16 over two leaves | 156.2 KiB | 0.783 s | 5.849 ms | 12.272 GiB |
| XMSS, single-500 control at 1/16 | 157.1 KiB | 1.162 s | 5.711 ms | 15.255 GiB |

Estimated sequential proving totals are 2 × 0.368 s + 0.569 s =
1.305 s for XMSS and 2 × 1.423 s + 0.783 s = 3.629 s for SPHINCS.
These use the separately measured leaf mean twice, rather than
measuring end-to-end latency. The same-day SPHINCS rate sweep's
single-500 proof at 1/16 is 187.2 KiB, 6.240 s and 66.737 GiB.
Compared with a single proof at 1/16, XMSS recursion trades 0.143 s
more time for 12.6 KiB less proof and lower memory, while SPHINCS
recursion reduces time, size and memory. A single SPHINCS proof at
1/2 is faster (2.878 s) but larger (355.4 KiB).

All five processes exited zero. Each performed one discarded proving
warmup, three measured proving passes with two-second cooldowns,
and three explicit verification calls on its final proof, for 15
successful checks overall. Discarded proving passes are not checked
independently. Recursive proofs prove verification of both children.
Peak process RAM in recursion includes constructing the leaves.
Signer preparation, process startup and cooldowns are not in the
proving timers.

For two independent machines retaining the measured leaf throughput,
ideal elapsed proving would be one leaf plus the root: 0.937 s for
XMSS and 2.206 s for SPHINCS. These are unmeasured estimates assuming
simultaneous starts and no proof transfer or coordination overhead.
Running leaves concurrently on the same 32-vCPU host was not tested.

Raw logs, runner and metadata
and the summary
retain the results. The
[build guide](BUILD.md#two-250-vote-leaves-for-xmss-and-sphincs) gives
the commands. The instance was left running.


## XMSS rate sweep at 500 votes, 2026-10-02

The restarted r7i.8xlarge at `16.171.129.46` ran every combination of
leaf and root rate exponents 1 through 4 for two 250-vote XMSS leaves.
Both leaves use the same rate. Four separate leaf benchmarks provide
stage costs; a fresh single-500 proof at 1/16 provides a control.
Runs were sequential, using 32 workers, `b95e8945`, native CPU
instructions and the existing leaf-rate patch. The binary SHA-256
remains `b84b7f6171adbba2b5463bbe451f75caed6663a23f7af2a47cd25bba15f1dbe6`,
with embedded rustc 1.101.0-nightly (2026-09-28). No implementation
or security parameters were changed.

| Leaf rate | Leaf proof | Prove, mean | Verify, mean | Peak process RAM |
|---|---:|---:|---:|---:|
| 1/2 | 289.0 KiB | 0.311 s | 5.294 ms | 2.703 GiB |
| 1/4 | 202.0 KiB | 0.357 s | 4.752 ms | 3.147 GiB |
| 1/8 | 169.3 KiB | 0.438 s | 4.533 ms | 4.032 GiB |
| 1/16 | 150.7 KiB | 0.621 s | 4.956 ms | 7.742 GiB |

| Leaf rate | Root rate | Final proof | Root prove, mean | Estimated sequential total | Verify, mean | Peak across leaf/root runs |
|---|---|---:|---:|---:|---:|---:|
| 1/2 | 1/2 | 308.0 KiB | 0.411 s | 1.033 s | 6.394 ms | 3.885 GiB |
| 1/2 | 1/4 | 213.8 KiB | 0.461 s | 1.083 s | 5.925 ms | 4.465 GiB |
| 1/2 | 1/8 | 176.9 KiB | 0.568 s | 1.190 s | 6.167 ms | 5.453 GiB |
| 1/2 | 1/16 | 157.3 KiB | 0.759 s | 1.381 s | 5.498 ms | 9.222 GiB |
| 1/4 | 1/2 | 263.0 KiB | 0.285 s | 0.999 s | 6.217 ms | 3.253 GiB |
| 1/4 | 1/4 | 191.0 KiB | 0.322 s | 1.036 s | 5.300 ms | 3.255 GiB |
| 1/4 | 1/8 | 161.8 KiB | 0.405 s | 1.119 s | 6.179 ms | 3.581 GiB |
| 1/4 | 1/16 | 144.5 KiB | 0.562 s | 1.276 s | 5.078 ms | 6.809 GiB |
| 1/8 | 1/2 | 263.9 KiB | 0.276 s | 1.152 s | 5.703 ms | 4.135 GiB |
| 1/8 | 1/4 | 189.6 KiB | 0.314 s | 1.190 s | 5.659 ms | 4.151 GiB |
| 1/8 | 1/8 | 160.7 KiB | 0.396 s | 1.272 s | 5.750 ms | 4.152 GiB |
| 1/8 | 1/16 | 145.9 KiB | 0.551 s | 1.427 s | 5.418 ms | 6.812 GiB |
| 1/16 | 1/2 | 263.6 KiB | 0.275 s | 1.517 s | 5.670 ms | 7.772 GiB |
| 1/16 | 1/4 | 190.2 KiB | 0.313 s | 1.555 s | 5.511 ms | 7.773 GiB |
| 1/16 | 1/8 | 161.7 KiB | 0.388 s | 1.630 s | 6.368 ms | 7.775 GiB |
| 1/16 | 1/16 | 145.5 KiB | 0.551 s | 1.793 s | 4.892 ms | 7.858 GiB |

The single-500 control at rate 1/16 gives 157.1 KiB, 1.112 s proving,
5.019 ms verification and 15.217 GiB peak RAM. The smallest measured
recursive proof remains **144.5 KiB**, with leaves at **1/4** and a
root at **1/16**. Its sequential estimate is 2 × 0.357 s + 0.562 s =
1.276 s, verification is 5.078 ms and peak process RAM is 6.809 GiB.
It is the preferred compact-proof option, rather than the fastest
option in the sweep. The fastest recursive configuration uses root
rate 1/2 with the same leaf rate: 0.999 s and 263.0 KiB. For an
intermediate trade-off, a root at 1/8 gives 161.8 KiB in 1.119 s
and uses 3.581 GiB. Finer leaf rates did not improve the minimum
reported proof size and increased total proving time.

The selected rates therefore remain unchanged from the initial
2-by-250 trial. The report and README use the fresh sweep's timing
and memory figures. The earlier 1.305 s and 6.358 ms are retained in
the initial trial's history and raw logs; their differences should
not be interpreted as an implementation change.

All 21 processes exited zero. Each performed one discarded proving
warmup, three measured proving passes with the default two-second
cooldown and three explicit verification calls on the final proof,
for 63 successful checks overall. Discarded proofs are not
independently verified. Sequential totals use the separate leaf mean
twice plus the root mean. Peak RSS for a recursive process includes
constructing its children; the table takes the maximum across that
process and its separate leaf run. Signer preparation, compilation,
startup and cooldowns are excluded from the proving estimates.

The ideal parallel estimate for the selected combination is one
leaf plus the root, 0.919 s, assuming independent equally fast
machines, simultaneous starts and no transfer or coordination cost.
Concurrent leaf proving was not measured. The proof-size minimum is
only across these combinations, at the CLI's 0.1 KiB precision.
The SPHINCS rates at 500 votes were not swept in this experiment.

Raw logs, runner and metadata
and the summary
retain the evidence. The summary script
requires every run to complete successfully with three measured
passes; the [build guide](BUILD.md#xmss-rate-sweep-at-500-votes)
contains reproduction commands. The instance was left running.


## KoalaBear verification timing, 2026-10-05

Measured on the restarted r7i.8xlarge at `13.60.168.223`, using commit
`159465781266ae0fe582bb54e7b8b189e3ca74f7`, rustc 1.101.0-nightly
(`c1070d693`, 2026-09-28), release optimization and `target-cpu=native`.
The existing leaf-size patch was retained. A separate
verification timing patch wraps the
existing `verify_single_message_aggregate` call without changing the
proof or security parameters. The binary SHA-256 is
`d4d0e67b3dec95744ad71aa5e0b0510988fa17553f2f0d4530cb5495abb4dec2`.

Each topology gets a largest-leaf warmup and three proving passes per
node. The final root proof is checked once, then verified 30 times
with each duration recorded. The warmup benchmark also runs the
instrumented verifier, but its timings are discarded. All ten
processes exited successfully and all 300 reported timed calls passed.
These repeated calls use one final proof per topology, not 30 distinct
proofs. Proofs discarded during the proving loop are not each checked.

Verification uses one thread. Its timer includes checking the public
keys, hashing the keys and message into public inputs, constructing
slot tweaks, cloning the proof and verifying it. Verifier setup and
serialization/decoding are excluded. The in-memory bytecode claim is
trusted here; the API requires recomputation for untrusted claims
(which its serde deserializer performs). Proving uses 32 threads,
automatically detected by this branch from available parallelism.

| Configuration | Verify mean | Verify median |
|---|---:|---:|
| `xmss500-r1` | 55.471 ms | 55.472 ms |
| `xmss500-r2` | 39.214 ms | 39.217 ms |
| `xmss500-r3` | 33.136 ms | 33.141 ms |
| `xmss500-r4` | 29.867 ms | 29.835 ms |
| `xmss1000-r1` | 60.768 ms | 60.757 ms |
| `xmss1000-r2` | 43.443 ms | 43.451 ms |
| `xmss1000-r3` | 37.258 ms | 37.241 ms |
| `xmss1000-r4` | 33.809 ms | 33.785 ms |
| `rec2x500-r1` | 56.294 ms | 56.280 ms |
| `rec2x500-r3` | 33.247 ms | 33.260 ms |

Recursive configurations use the same rate for both leaves and root.
The root verification covers both 500-vote leaves. KoalaBear's
30 to 61 ms verification range is slower than the binary-field
build's reported 4 to 7 ms. The comparison changes the complete
implementation, with a 124-bit rather than 128-bit claimed security
target, and does not isolate hash or field costs.

The raw JSON also retains proving times and the old CLI's proof-size
estimates. Those estimates count proof field elements at 31 bits each,
truncate to whole KiB and are not serialized certificate sizes.
Existing historical proving and size tables have not been replaced.

Raw logs, runner, source diff and metadata
and the summary
retain the measurements. The
summary script checks completion,
exit status and sample counts. The instance was left running.

## KoalaBear verifier profiling, 2026-10-06

The r7i.8xlarge was restarted at `13.61.173.146`. We profiled the
existing `159465781266ae0fe582bb54e7b8b189e3ca74f7` checkout to identify
why its verifier takes longer than the binary-field build's verifier.
The compiler remains rustc 1.101.0-nightly (`c1070d693`, 2026-09-28),
with release optimization and `target-cpu=native`. The profiled
binary's SHA-256 is
`f133d56370db925c84a45c12c521365f9c65f542172f77dbb7d4a88324c22b0b`.

Source inspection corrected an error in our earlier documentation:
this frozen build uses **Poseidon1**, not Poseidon2. The type alias in
`crates/backend/symetric/src/poseidon_utils.rs` selects
`Poseidon1KoalaBear16`, constructed by `default_koalabear_poseidon1_16`.
The proof verifier selects that same instance for its transcript, and
WHIR's Merkle code also constructs it. The instance has width 16,
eight full rounds, twenty partial rounds and a cubic S-box. The
active permutation implementation and verifier sources are copied into
the result bundle. The earlier report, README, build guide and history
labels have been corrected; their measured results are unchanged.

The profiling patch adds a diagnostic phase
after the existing verification benchmark. No cryptographic code or
parameters changed. It records 30 staged calls without sampling,
then signals the runner to attach Linux `perf` before 300 calls to
the normal verifier API. Proving, setup and the warmup verification
are outside the sampled interval. The existing ordinary 30-call loop
provides unprofiled wall times.

| Final proof, 1,000 votes | Ordinary verify | Key checks | Public inputs | Proof clone | Inner verifier | Poseidon1 CPU | Sequential multilinear evaluation CPU |
|---|---:|---:|---:|---:|---:|---:|---:|
| Single, rate 1/2 | 61.416 ms | 0.0046 ms | 2.966 ms | 0.188 ms | 58.227 ms | 80.86% | 14.02% |
| Single, rate 1/16 | 34.029 ms | 0.0043 ms | 2.940 ms | 0.071 ms | 31.004 ms | 71.52% | 24.74% |
| Two 500-vote leaves + root, all at 1/8 | 33.593 ms | 0.0041 ms | 2.945 ms | 0.087 ms | 30.467 ms | 70.19% | 25.62% |

The stage columns are means from a separate loop, so they need not
sum exactly to the ordinary verification mean. Public inputs include
hashing the signer keys, message and slot tweaks. The inner verifier
includes hashing the input vector and the cryptographic proof check.
Its caller supplies an already prepared bytecode claim; decoding and
recomputation of untrusted serialized claims are excluded.

CPU shares use exclusive user CPU samples at 499 Hz. The Poseidon1
share sums the concrete permutation and compression function entries,
including compiler-generated copies, rather than every generic symbol
whose type mentions Poseidon. Field arithmetic inside a hash is
included in its hash cost. The next largest symbol is sequential
multilinear polynomial evaluation. Flat samples support these
function-level attributions; the release binary's partially resolved
call stacks do not justify finer attribution to all callers.

All three processes completed successfully. The 900 profiled calls,
90 ordinary calls and 90 staged checks passed, reusing one final proof
per configuration. There were no lost perf samples. The ordinary
verification times agree closely with the preceding measurements.
Hashing dominates this implementation, but these tests do not compare
Poseidon1 and BLAKE2s on identical inputs or isolate hash speed from
hash-call count. They provide no measurement of Poseidon2 and no
measured speedup from changing the hash.

The first harness build failed because it referenced `serde_json`
without a dependency in the aggregation crate. Standard-library output
formatting fixed it. An early runner attempt used the old binary and
produced no profiling data; it is excluded from the results. The final
build and all reported profiles completed successfully.

Raw timings, perf data, symbol reports and source snapshots
and the summary
retain the evidence. Raw perf data and sample text are gzip-compressed
locally. The summary script verifies
completion, timing counts and raw-profile hashes. The
[build guide](BUILD.md#koalabear-verifier-profiling) contains the commands.
The profiling harness is opt-in, and the instance was left running
with no benchmark process active.


## XMSS subtree-height experiment, 2026-10-06

Tested whether a smaller cached subtree reduces the cost of signing at
sparse slot indices. An isolated export of `b95e8945` on the AWS
r7i.8xlarge used the subtree-height patch,
which changes only the split selected during key generation. Heights
12, 10 and 8 used the same three deterministic test keys and active
range of 8,294,400 slots starting at 3,000,000,000. The automatic split
for this range is height 12. No registered or production keys were used.

The harness checks the range endpoints and boundaries
at each tested split, signature serialization and rejection of altered
messages, indices, paths and public keys. Three small-range controls
also check that the same seed produces the same public key across all
splits. The full-range summary repeats that public-key comparison for
every trial and checks that all heights signed identical slot sequences.
The patched crate passed its existing tests: 11 passed, one ignored.

The runner rotates height order between trials and
executes one process at a time. Key generation uses 32 threads;
preparation, signing and verification are sequential per signature.
Each trial measures 256 cached signatures, 128 signatures at each of
two fixed slot gaps (256 and 4,096), and 128 signatures with separately
timed advance preparation. Both unprepared sparse sequences begin with
a cache miss. These synthetic access patterns do not model Leios
committee selection, vote arrival or a node under concurrent load.

The first launch lacked the Rust toolchain on the non-interactive SSH
path and ran no benchmark. Loading `~/.cargo/env` fixed it; the retained
run log includes that failure and the successful build and tests.

All full-range runs completed successfully. Each height pools three
key-generation calls, 768 cached signatures, 384 signatures per sparse
pattern and 384 preparation/signing pairs. Verification is the median
of 30 batch means, with 640 signatures per batch. The following table
uses medians except where labelled mean.

| Measurement | Height 12 | Height 10 | Height 8 |
|---|---:|---:|---:|
| Key generation | 17.43 s | 17.57 s | 17.43 s |
| Subtree construction | 157.25 ms | 39.64 ms | 9.89 ms |
| Cached signing | 8.80 ms | 8.86 ms | 8.81 ms |
| Sign, gap 256 slots | 10.20 ms | 15.50 ms | 19.13 ms |
| Sign, gap 256 slots, mean | 22.60 ms | 22.94 ms | 22.69 ms |
| Sign, gap 4,096 slots | 166.05 ms | 47.57 ms | 17.62 ms |
| Sign after preparation | 8.79 ms | 9.04 ms | 8.82 ms |
| Verify | 16.14 µs | 16.30 µs | 16.17 µs |
| Upper-tree hashes | 65,088 B | 259,520 B | 1,037,120 B |
| Cached subtree hashes | 131,056 B | 32,752 B | 8,176 B |
| Serialized secret key, no cache | 65,328 B | 259,776 B | 1,037,392 B |

Cache misses in the 256-slot-gap workload were 24/384, 96/384 and
384/384 at heights 12, 10 and 8. Each height rebuilt 98,304 lower-tree
leaves across that workload. At 4,096-slot gaps all 384 signatures missed
the cache, so height 8 rebuilt sixteen times fewer leaves than height 12.
This explains the nearly unchanged mean at 256-slot gaps and the large
latency reduction at 4,096-slot gaps. A lower median at height 12 in the
256-slot workload reflects more cache hits, not cheaper misses.

All 5,850 full-range test signatures passed verification and serialization
roundtrips, 23,400 altered-input checks failed as expected, and all 18
out-of-range signing attempts were rejected. There were 57,600 timed
verification calls, in addition to the correctness checks. Small-range
controls and warmups are excluded from those totals. Every paired
full-range key had the same public key at all three heights. The verifier
and 1,208-byte signature format were unchanged. These checks do not
supply a formal security proof for restricted-range key generation.

Height 8 is the best tested split for the sparse 4,096-slot pattern.
It increases retained upper-tree storage but reduces preparation latency;
it does not reduce grinding or the number of active leaves computed at
key generation. No real-time waits, network traffic, committee selection
or concurrent node workload were simulated. The report's original
height-12 measurements are retained rather than replaced by these
experimental results.

Raw samples, metadata, source patch and summary
retain the evidence. The summary script validates
completion, sample counts, expected cache misses and paired inputs.
The AWS source lives in an isolated directory; the existing leanVM
checkout was not modified. The instance was left running after completion.

## Poseidon leaves with a BLAKE2s root, 2026-10-09

The r7i.8xlarge at `51.21.191.38` ran an isolated copy of KoalaBear
commit `159465781266ae0fe582bb54e7b8b189e3ca74f7`, with the
mixed-root patch. Existing benchmark checkouts
were left unchanged. The build used rustc 1.101.0-nightly
(`c1070d693`, 2026-09-28), release optimization and `target-cpu=native`.
The library selected 32 proving threads from the available CPUs;
verification runs sequentially. This branch does not read the runner's
`LEANVM_NUM_THREADS` environment variable.

The test addresses the cost identified by the earlier verifier profile.
It changes the terminal root's native Fiat–Shamir transcript and WHIR
Merkle commitments to BLAKE2s. The field remains KoalaBear. XMSS, leaf
proofs, guest instructions, bytecode hashing and public-input hashing
retain Poseidon1. In particular, the root proves execution of the
existing Poseidon child verifier. Native child checks before root
proving explicitly select Poseidon, even when the root uses BLAKE2s.

The adapter canonically encodes 16 field elements as little-endian
words, adds a domain byte and expansion counter, and hashes with
`blake2s_simd` using the personalization string `LVMroot1`. It obtains
field elements from 31-bit candidates, rejecting values outside the
KoalaBear modulus rather than reducing them with bias. Separate domain
tags distinguish transcript state updates from Merkle compression.
The scalar and packed implementations agree in the unit test.

This state update is a random-function construction, not a permutation.
Reusing the library's `Permutation` interface does not establish the
security properties assumed by its original sponge construction.
The patch therefore has no established replacement security bound.
It also uses a process-wide mode switch and permits only one top-level
benchmark operation at a time. The root is terminal: recursive use of
that root would require changing the guest verifier.

Each configuration runs in a fresh process. It generates two distinct
leaves from disjoint signer slices in the benchmark cache, then one
warmup root and three measured roots. The rate is the same for leaves
and root. Poseidon and BLAKE2s runs use the same vote inputs. Thirty
warm verification calls check the last root. DFT and bytecode setup,
signature generation, proof decoding and negative checks are outside
the timers. Root proving includes the library's native child checks.
Verification includes public-key checks, public-input construction and
the proof clone performed by the aggregate-verification API.

| Votes | Rate | Root hash | Root proving, mean | Final verify, mean | Sequential estimate | Estimated proof | Serialized, without keys | Process peak RAM |
|---|---:|---|---:|---:|---:|---:|---:|---:|
| 500 | 1/2 | Poseidon1 | 0.723 s | 66.42 ms | 1.55 s | 281.2 KiB | 350.4 KiB | 1.89 GiB |
| 500 | 1/2 | BLAKE2s | 0.737 s | 19.03 ms | 1.55 s | 281.2 KiB | 350.4 KiB | 1.88 GiB |
| 500 | 1/8 | Poseidon1 | 0.725 s | 37.97 ms | 2.09 s | 141.0 KiB | 177.6 KiB | 2.24 GiB |
| 500 | 1/8 | BLAKE2s | 0.783 s | 14.80 ms | 2.17 s | 140.1 KiB | 176.4 KiB | 2.23 GiB |
| 1,000 | 1/2 | Poseidon1 | 0.953 s | 68.81 ms | 2.51 s | 267.2 KiB | 335.6 KiB | 2.96 GiB |
| 1,000 | 1/2 | BLAKE2s | 0.946 s | 20.67 ms | 2.57 s | 266.6 KiB | 334.7 KiB | 2.95 GiB |
| 1,000 | 1/8 | Poseidon1 | 0.888 s | 39.66 ms | 3.48 s | 150.8 KiB | 189.7 KiB | 3.83 GiB |
| 1,000 | 1/8 | BLAKE2s | 0.949 s | 16.04 ms | 3.53 s | 149.7 KiB | 188.4 KiB | 3.79 GiB |

The sequential estimate adds the two separately timed leaf calls to
the three-call root mean. Each leaf has only one proving sample per
process. The backend order is fixed, Poseidon then BLAKE2s; small proving
differences should not be treated as a stable ranking. These paired
controls, rather than earlier runs with a different harness, establish
the measured verification reduction of 2.47–3.49 times. Root proving
changes by −0.8% to +8.1%, with nearly unchanged estimated proof size.

Estimated proof bytes are `ceil(proof_size_fe() * F::bits() / 8)`.
Serialized bytes use `to_bytes_without_pubkeys()` and include the
aggregate core and proof encoding, while excluding signer public keys.
Neither column is a complete Leios certificate. Changing the transcript
changes challenges and can slightly change proof length. Peak RAM is
the maximum for the whole process, including leaf generation, setup,
verification and negative checks.

All eight configurations and a two-by-eight-vote smoke test completed.
Every leaf and root passed verification. Each process rejected the
wrong root hash backend, an altered message or slot, a missing signer,
and a corrupted proof transcript. Root construction also rejected a
child with an altered message or corrupted transcript. Full aggregate
serialization roundtrips verified. These checks exercise correctness
and input binding; they do not prove soundness of the new hash adapter.

Raw logs, metadata and summary
retain the evidence. The summary script
checks completion, sample counts, verification outcomes and negative
checks, and hashes the raw timing logs. The patch includes the tested
dependency lockfile; applying it to a clean archive reproduces the
recorded source hashes. The [build guide](BUILD.md#poseidon-leaves-with-a-blake2s-root)
contains the commands. The instance was left running.

## Native and no-AVX-512 comparison, 2026-10-27

Built `b95e8945` with the leaf-rate patch twice on the AWS r7i.8xlarge,
using rustc 1.101.0-nightly (`c1070d693`, 2026-09-28). The native build
uses `-C target-cpu=native`; the comparison adds
`-C target-feature=-avx512f`. Effective compiler features retain AVX2,
GFNI and PCLMULQDQ/VPCLMULQDQ. Disassembly found no EVEX instructions
in the disabled binary, versus 25,956 in the native binary.

Nine configurations cover the leaves and roots of 500- and 1,000-vote
XMSS and SPHINCS aggregates, plus a single 1,000-XMSS proof at rate 1/2.
Both builds use 32 workers and copies of the same cached signatures.
Three paired rounds randomize configuration and build order. Each of
the 54 processes runs one proving warmup, three measured proving passes
and three verification calls on its final proof. All completed
successfully. The original binary and signer cache were unchanged.

Estimated recursive proving is 16-22% slower without AVX-512. Peak
memory increases by about 20-22% except for 500-vote XMSS recursion,
which is nearly unchanged. The single-proof XMSS control is 21% slower
and uses 34% more memory. Reported proof sizes match at CLI precision;
verification remains around 5-6 ms, with overlapping process ranges in
three of the four recursive comparisons. The [README](README.md#without-avx-512)
contains the paired measurements and their scope; the
[build guide](BUILD.md#avx-512-comparison) records reproduction settings.

The local `leanvm-no-avx512-20261027` result bundle retains the runner,
source archive and hashes, compiler features, binary audits and all raw
logs. All 142 downloaded artifacts matched their manifest hashes, and
recomputing the summary reproduced the recorded results. Existing
published native timings were retained and labelled as AVX-512-enabled.
