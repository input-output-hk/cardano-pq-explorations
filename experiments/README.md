# Experiments

Hands-on prototypes, benchmarks, and proofs-of-concept for the post-quantum workstream.

Each experiment should live in its own subfolder with a short README stating the goal,
how to run it, and what was learned.

Benchmarks that need more memory or cores than a laptop run on an AWS
instance. The AWS comparisons of leanVM, LaBRADOR and Aerie use native
builds with AVX-512 enabled.

- [leanvm-xmss-aggregation/](leanvm-xmss-aggregation/) — Ethereum's leanVM
  (binary-field zkVM) aggregating hash-based votes, measured on an x86 laptop
  and an AWS r7i.8xlarge for PQ-LEIOS §4b. Headline: 1,000 leanXMSS votes
  prove in 1.1 s on the server (3.0 s on the laptop) and verify in 5 ms with
  a 314 KiB proof and 10 GiB of prover memory; the rate knob takes the proof
  to 164 KiB for 2.2× the time and 3× the memory and flattens there, while
  two 500-vote leaves at rate 1/4 plus a 0.5 s recursion step at 1/16 give
  145 KiB with no node above 6.8 GiB.
  Individual leanXMSS keys covering 64 KES periods generate in 19.79 s
  using 32 workers. With the subtree cached, signing takes 8.81 ms
  median (12.91 ms mean); verification takes 16.62 µs per signature.
  leanSPHINCS generates a key in 10.25 ms, signs in 22.78 ms median
  (23.25 ms mean) and verifies in 62.40 µs, with a 4,924 B signature
  and a 2^24-request budget per key.
  A direct 1,000-leanSPHINCS aggregate exceeds this build's witness-size
  limit. The preferred size/time compromise uses two 500-vote leaves
  at 1/2 and a root at 1/16: 157.6 KiB, 5.2 ms verification, an
  estimated 6.55 s of sequential proving and 24.1 GiB peak process RAM.
  The smallest proof is 144.8 KiB but takes 9.33 s; neither result
  establishes a Leios timing fit.
  At 500 votes, two 250-vote leaves give 144.5 KiB in an estimated
  1.28 s for XMSS and 156.2 KiB in 3.63 s for SPHINCS, with peak
  process memory of 6.8 and 12.3 GiB respectively.
  A dedicated 500-vote XMSS sweep confirms leaves at 1/4 and the root
  at 1/16 give the smallest proof across all 16 rate combinations.
- [lazer-falcon-aggregation/](lazer-falcon-aggregation/): Falcon-512
  aggregation through LaBRADOR on the same AWS r7i.8xlarge. Our common-salt
  modification of LaZer's demo proves 1,000 signatures from distinct signers
  in 6.51 s and verifies in 2.90 s, including salted-message hashing and
  public-statement construction.
  Estimated proof plus one salt is 113.04 KiB before framing. The
  shared-salt signer lacks an established security proof. The build
  requires a local overflow fix; the faster decomposed proof checks a
  different norm statement whose security is unestablished.
- [aerie-falcon-aggregation/](aerie-falcon-aggregation/): lattice-based
  aggregation of Falcon-512 and Falcon-1024 signatures on AWS r7i.8xlarge.
  At 1,000 Falcon-512 signatures with individual salts, proving takes
  279.7 ms with 16 threads and warm verification takes 9.4 ms on one
  thread. The aggregate is 100.88 KiB and peak process memory is
  221.4 MiB. A common salt reduces the aggregate to
  61.88 KiB with similar timings. The security proof is in the classical
  random-oracle model; common salts require an additional assumption
  about signer security.
- [hash-sigs-plutus/](hash-sigs-plutus/): hash-based signature verification
  in Plutus (Aiken), including WOTS+, XMSS, LMS, SLH-DSA and optimised
  stateless variants. WOTS+/XMSS verification uses up to about 45% of the
  transaction memory limit and 52% of the CPU limit. FIPS 205 SLH-DSA uses
  47% memory and 36% CPU for the typical test vector. Reduced-budget and
  compressed variants give smaller signatures and lower verification
  costs. The experiment also includes an SLH-DSA vault and transaction
  tests.
- [falcon-plutus/](falcon-plutus/) — FN-DSA/Falcon-512 verification in Plutus
  (Aiken), consuming the reference implementation's exact wire formats (897-B pk,
  666-B padded compressed sig), with the ring product done by Kronecker substitution
  (one big-integer multiply) and one deviation: a blake2b counter XOF replaces
  SHAKE-256 (no SHAKE builtin exists — the blocking gap for FIPS 206 conformance).
  Headline: fits a mainnet tx today, barely — ~95% of the memory limit and ~88% of
  the cpu limit — with the smallest witness of any scheme measured (1,563 B) and a
  stateless, unlimited-use key; the cost-optimal build is undeployable at 21 kB
  (> `maxTxSize`), the shipped one is 11.8 kB.
- [mldsa-plutus/](mldsa-plutus/) — ML-DSA-44 (FIPS 204) verification in Plutus
  (Aiken), same blake2b-XOF deviation, real keygen + rejection-sampling signing in
  the vector generator (no synthetic keys), bit-exact FIPS 204 wire formats, and
  the Kronecker trick scaled up (A·z dot products as integer additions of products
  — 20 ring products for five `multiply_integer` calls per output polynomial).
  Headline: does NOT fit — ~2.5× over both mainnet limits, and still ~1.6× mem /
  ~1.4× cpu with the matrix-A expansion (which alone exceeds the whole cpu budget)
  precomputed off-chain. On Plutus the usual guidance inverts: Falcon-512 fits,
  NIST's default ML-DSA-44 needs a native verify builtin or a ~2.5× budget raise.
- [deltaq-header/](deltaq-header/) — ΔQ analysis of Praos block diffusion
  under PQ header sizes (Python, stdlib only): reproduces the published
  Leios TR1 diffusion model exactly, inflates the header-carrying leg with
  a TCP-flight model, and computes the cost for each of §5's 2.5–30 kB
  sizes plus both §2b candidates.
  Headline: header cost is a cliff at the TCP initial congestion window
  (~14.4 kB cold), not a slope — both candidates cost +5–8 ms at p95
  (<0.2% of the 5 s budget), 20–30 kB headers cost +1.3 s at p95 (~84% of
  budget), and the ~10 kB VRF-proof threshold of §5 falls out as
  cliff-minus-our-share. Write-up: [PQ-HEADER-DIFFUSION.md](deltaq-header/PQ-HEADER-DIFFUSION.md).
- [chain-growth/](chain-growth/) — chain growth under PQ primitives
  (Python, stdlib only); summary in
  [PQ-CHAIN-GROWTH-SUMMARY.md](chain-growth/PQ-CHAIN-GROWTH-SUMMARY.md).
  [PQ-HEADER-GROWTH.md](chain-growth/header-growth/PQ-HEADER-GROWTH.md): header bytes
  per year for each PQ-PRAOS §5 header candidate, compared against a
  full 90,112 B body. At 1.58 M blocks a year each kB of header costs
  1.6 GB/yr whatever the traffic; with a PQ KES and today's VRF and op
  cert the header is 3.5% (hash-based KES) to 4.8% (lattice) of a full
  body, a 10 kB VRF proof makes it 14–16%, a 20 kB proof a quarter. [PQ-OPCERT-ROTATIONS.md](chain-growth/opcert-rotations/PQ-OPCERT-ROTATIONS.md):
  every mainnet block from 2025-01-01 to 2026-09-16 (2.66 M blocks).
  Bodies grew 15 GB/yr over the window, 22 GB/yr in early 2025 and
  9.6 GB/yr in the last 90 days. Pools rotate their KES key every 84
  days at the median, mostly just before the 93-day limit, so only ~0.4%
  of headers follow a rotation: an op cert carried only on rotation
  removes over 99% of its bytes (a 3.7 kB PQ certificate with its cold
  key costs 22 MB/yr instead of 5.8 GB). About 1% of rotations keep the counter and 7% of
  counter changes keep the key: 117 pools producing 10.9% of blocks kept
  one KES key beyond the 93-day lifetime, so about 8% of blocks were signed
  under a key older than the rule implies.
  [PQ-TX-WITNESS-GROWTH.md](chain-growth/transaction-witnesses/PQ-TX-WITNESS-GROWTH.md): 1.18 M
  transactions sampled from raw CBOR over epochs 208 to 655. Signatures
  are 12% of transaction bytes today, 1.36 per transaction; with a 3.5 kB
  PQ witness a transaction grows 5.1x, 1.9% of recent transactions pass
  the 16 kB limit, and a full block carries one fifth of today's
  transactions (12% for plain payments, 35% for Plutus).
- [mainnet-block-propagation/](mainnet-block-propagation/) — block size versus mainnet
  propagation time (Python, stdlib only): compares the public observer
  networks (PoolTool, Koios, blockperf, clio, own-node traces), settles on
  PoolTool `rawtips` joined with Koios body sizes, and measures 6,000
  blocks from epochs 634–653 stratified across eight size bins, plus a
  304-block small sample that agrees. Headline: adoption time grows 3.8 ms/kB at
  the median relay and 7.3 ms/kB at p95 (empty block p95 0.46 s, 90 kB
  block 0.94 s), stable across all 20 epochs; blocks over 40 kB miss the
  1 s mark at 34–44% of blocks while everything stays under 3 s at 99.7%;
  the curve is concave with no step at the TCP window boundaries the ΔQ
  model predicts, so the deltaq-header "cliff at 14.4 kB" is a pessimistic
  bound and PQ header bytes should be costed at ~7 ms/kB.
- [leios-praos-diffusion/](leios-praos-diffusion/) — header-size and body-size
  sweeps of Praos block diffusion in IOG's Rust Leios simulator with every
  Leios component switched off (the simulator is the `external/leios-tools`
  submodule, one patch; analysis in Python, stdlib only), on the 100-node
  and 750-node mainnet-derived topologies at 10 Mb/s, with the TCP
  congestion-window model on and off. Headline: with the window model on
  the ΔQ cliff appears exactly at 14.6 kB (+370 ms at p95 on 750 nodes
  between 14 and 16 kB, header and body alike, second step past 43.8 kB)
  and both §2b KES candidates cost under 15 ms; with it off, cost is a
  smooth 1 to 2 ms/kB. With mainnet-rate transaction traffic keeping
  links warm the 14.6 kB cliff disappears (header wavefront +10 ms at p95
  between 14 and 16 kB, 2.8 ms/kB at p50 up to 16 kB), the regime that
  resembles mainnet's smooth curve. A 10 ms PQ VRF verify adds 42 ms at
  p95. Also found: the simulator's default actor engine delays some
  deliveries to slot boundaries (all runs use the sequential engine), and
  the 2,685-node v4 mainnet topology joins 99% of nodes by
  sub-millisecond links (round trips used as one-way latency, a constant
  0.5 ms floor, placeholder coordinates); `fix-topology-v4.py` redraws its
  latencies the way the v1 to v3 notebooks do, after which it is a
  structural lower bound rather than a mainnet stand-in.
- [native-signatures/](native-signatures/): standalone signatures on the
  i7-1260P laptop. ML-DSA-44 signs in 0.180 ms
  and verifies in 0.062 ms. Padded Falcon-512 takes 0.133 ms and 0.023 ms,
  respectively. At Category 5, ML-DSA-87 signs in 0.360 ms
  and verifies in 0.166 ms. Padded Falcon-1024 takes 0.268 ms and 0.047 ms.
  Squirrels-V signs in 8.336 ms and verifies in 0.328 ms with a 2,786,580-byte
  verification key and a mean signature size of 1,883 bytes over 10,000 signatures.
  Standalone LMS (SHA-256, height 10, W4) signs/verifies in 0.033/0.032 ms;
  XMSS-SHA2_10_256 takes 0.105/0.122 ms.
- [pq-sphincs/](pq-sphincs/) — runtime-parameterised SPHINCS+ framework (Rust)
  measuring the compressed stateless variants against the plain SLH-DSA
  baseline: the ported reference core (KAT byte-conformant for shake-128s-robust
  and sha2-128s-simple), SPHINCS+C (WOTS+C + FORS+C, byte-conformant against the
  authors' fork for shake-128s/128f), and PORS+FP (Abri-Katz forced pruning; no
  reference implementation exists, so the wire format is defined here in
  [PORS-FP-FORMAT.md](pq-sphincs/PORS-FP-FORMAT.md) and validated statistically
  against the paper's exact |Octopus| PMF), plus nine budget-only sets
  with FIPS 205 mechanisms unchanged: SLH-DSA-128-24 from the NIST
  SP 800-230 draft (3,856 B, cheapest verification measured at 284
  hashes, ~2-minute signing) and eight Fluhrer-Dang sets: level-1
  B-10/B-7 (4.3-4.4 kB at 2^20; B-10 signs in 45 ms, 4x faster than
  FIPS 128s, B-7 verifies in 670 hashes, level with the ground
  variants), E-2/E-6 (5.0-5.2 kB at 2^30, ~70 ms signing), and
  level-3 N-7/S-2/R-5/R-6 (8.7-10.2 kB, roughly half of FIPS 192s,
  signing from 0.5 s to 40 s by set). Pinned
  parameter sets and oracle provenance in PARAMETERS.md;
  `cargo run --release --bin bench` measures all variants.
- [KES benchmarks](pq-cardano-devnet/kes-benchmarks/) inside the real Cardano
  software: ML-DSA-44,
  Falcon-512, SLH-DSA bb-6 and an XMSS mock as DSIGN instances in a
  `cardano-base` fork (submodule `external/cardano-base`), a hashed-leaf
  KES, one Criterion harness next to today's Ed25519 `Sum6KES`, and a
  side-by-side reading against the Rust rows.
- [pq-kes/](pq-kes/): Rust prototypes of post-quantum key-evolving
  signatures (KES) for the [PQ-PRAOS](../reports/PQ-PRAOS.md),
  covering 64 periods. Implements ML-DSA-44, reduced-budget SLH-DSA, LMS,
  XMSS and cached slot-XMSS, with the hashed-pk wrapper (HashedCompactSum6) and the KES evolution cache. The Ed25519 baseline reproduces mainnet's
  448 B `Sum6KES`. The main candidates are ML-DSA-44 / HashedCompactSum6
  (3924 B, ~86 µs verification) and SLH-DSA bb-6 / HashedCompactSum6
  (3584 B, ~40 µs verification), both with stateless leaves; bb-6's
  parameters are not standardized.
  Cached slot-XMSS gives 1192 B signatures and mean evolution of 4.00 µs.
  At lower height 8, signing averages 11.15 ms including subtree generation,
  or 5.31 ms with the subtree cached, using about 1.09 MB of signer heap. Slot-XMSS requires persistent signing-state
  protection and security proofs for its experimental parameters.
  See [measurements](pq-kes/measurements.md) for the full comparison.
- [pq-cardano-devnet/](pq-cardano-devnet/): twelve real Cardano nodes with
  separate virtual interfaces, 50 ms one-way delay and verified 50 Mbit/s
  bandwidth limits. Six current-source configurations compare Ed25519,
  ML-DSA-44 header signatures, padded VRF proofs and transaction witnesses.
  With mainnet's one-second slots and active-slot coefficient of 0.05,
  100-block samples gave median adoption times of 320 ms for empty baseline
  blocks, 326 ms with PQ signatures, and 344 ms with 6,000 bytes of VRF
  padding. Both transaction workloads nearly filled their blocks and had
  similar diffusion times (806 ms classical, 785 ms PQ). At the same offered
  rate of 3.4 tx/s, submission acceptance averaged 3.14 tx/s for Ed25519
  and 0.96 tx/s for ML-DSA-44. The observed block intervals differed between
  these short runs. The experiment records raw timings, missing observations,
  source/build manifests and reproduction commands.
  Supplementary runs with body limits of 180, 360 and 460 kB and nearly
  full blocks show
  decreasing average added p95 delay per kB: 5.86, 4.22 and 3.78 ms,
  respectively. At 460 kB, p95 adoption was 2.22 seconds in this devnet.
