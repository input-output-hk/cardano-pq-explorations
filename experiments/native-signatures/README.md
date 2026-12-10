# Native signature benchmarks

Standalone signing and verification benchmarks on an Intel Core i7-1260P
laptop (12 cores, 16 logical CPUs). This experiment covers
ML-DSA-44 and ML-DSA-87, padded Falcon-512/1024, Squirrels-V, LMS (Leighton–Micali Signature) and
XMSS (eXtended Merkle Signature Scheme), with Ed25519 as a baseline.

## Results

Benchmarks used one thread pinned to a performance core. Each benchmark
runs for ten rounds. The sign and verify columns show the median of the
per-round average times, and the ranges show the lowest and highest of
those averages. Timings apply to the implementations and build settings
described below.

### Ed25519, ML-DSA and Falcon results

All five schemes ran on logical CPU 2 of the i7-1260P. Parentheses give the
range of the ten round means. Ed25519 is the classical baseline. The security
categories are the parameter sets’ claimed targets in [FIPS 204, Table 1](https://nvlpubs.nist.gov/nistpubs/FIPS/NIST.FIPS.204.pdf#page=25)
and the [Falcon specification](https://falcon-sign.info/falcon.pdf).

| Scheme | NIST security category | Verification key (bytes) | Signature (bytes) | Key + signature (bytes) | Sign (µs) | Verify (µs) |
|:---|---:|---:|---:|---:|---:|---:|
| Ed25519 | N/A | 32 | 64 | 96 | 14.15 (13.88–14.73) | 32.34 (32.11–32.46) |
| ML-DSA-44 | 2 | 1,312 | 2,420 | 3,732 | 179.66 (172.22–190.95) | 61.82 (61.32–63.11) |
| ML-DSA-87 | 5 | 2,592 | 4,627 | 7,219 | 359.81 (338.64–364.76) | 166.36 (164.11–171.89) |
| Falcon-512, padded | 1 | 897 | 666 | 1,563 | 132.76 (131.47–144.06) | 23.37 (23.14–24.23) |
| Falcon-1024, padded | 5 | 1,793 | 1,280 | 3,073 | 267.81 (264.88–270.89) | 46.67 (46.40–47.00) |

ML-DSA-87 took 2.0 times as long to sign and 2.7 times as long to verify
as ML-DSA-44 in this run. The benchmark saves per-round timings, correctness
checks, the Falcon reference test log, and build and machine settings locally.

### Squirrels-V results

[Squirrels-V](https://www.squirrels-pqc.org/) is an unstructured-lattice
research signature targeting Category 5. We measured the submitters’ optimized
v1.0 implementation on logical CPU 2 of the same i7-1260P.

| Verification key (bytes) | Signature (bytes), mean (min–max) | Sign (µs), median (range) | Verify (µs), median (range) |
|---:|---:|---:|---:|
| 2,786,580 | 1,883.26 (1,876–1,892) | 8,335.66 (8,302.89–8,625.55) | 328.35 (323.21–352.63) |

Signature sizes cover 10,000 fresh signatures. We subtracted the 32-byte
message from the returned signed-message length and counted all signature
framing. The v1.0 API allows up to 2,025 signature bytes. Each timed
verification starts with the encoded public key and checks the recovered
message. The verifier decodes key coefficients as it reads them.

The run used the same warm-up and ten-round workload as ML-DSA and Falcon.
It rotated through the ten published Squirrels-V test keypairs. The other
benchmarks rotated through 100 locally generated keys, so the timings also
reflect different key working sets. All ten published signatures verified
before timing. The verifier accepted all 100,000 timed inputs and rejected
all 10,000 altered messages. The benchmark saves the raw rounds, summary,
build settings and source digests locally.

### Stateful signatures

Both parameter sets use SHA-256 with a 256-bit output. [NIST IR 8547, Table 3](https://nvlpubs.nist.gov/nistpubs/ir/2026/NIST.IR.8547.pdf#page=23)

| Scheme | NIST security category | Verification key (bytes) | Signature (bytes) | Sign (µs) | Round-mean range (µs) | Verify (µs) | Round-mean range (µs) |
|:---|---:|---:|---:|---:|---:|---:|---:|
| LMS_SHA256_M32_H10 / LMOTS_SHA256_N32_W4 | 5 | 56 | 2,508 | 33.41 | 32.89-34.77 | 31.54 | 31.40-33.96 |
| XMSS-SHA2_10_256 | 5 | 68 | 2,500 | 105.30 | 100.83-107.39 | 121.67 | 118.95-135.25 |

## Run

Run the commands from the repository root. For the Rust benchmarks,
fetch dependencies once before building with Cargo in offline mode:

```sh
cargo fetch --locked --manifest-path experiments/native-signatures/Cargo.toml
```

### Ed25519, ML-DSA and Falcon

Requirements: Python 3, Rust/Cargo, GCC, Git, Linux `taskset` and `lscpu`,
and an x86 CPU with AVX2 support.

Clone the [labrador sources](https://github.com/lazer-crypto/labrador)
into a new sibling directory and select the benchmark revision:

```sh
git clone https://github.com/lazer-crypto/labrador.git ../labrador-native-bench
git -C ../labrador-native-bench checkout 18b6814bc81ebcdf1c6b7e033fe648d35005937d
```

Build and run the benchmarks:

```sh
python3 experiments/native-signatures/run.py \
  --falcon-source ../labrador-native-bench/Falcon-impl-20211101 \
  --cpu 2 \
  --output experiments/native-signatures/results/new-run
```

Choose an available performance core on another machine. The output
directory must be new. The script checks the Falcon revision and rejects
tracked modifications in its source directory, builds both harnesses,
runs the reference tests, and records JSONL measurements plus a JSON
summary.

### Squirrels-V

Download the v1.0 submission archive and the separate Level V known-answer
test archive from the [submitters’ resource page](https://www.squirrels-pqc.org/#resources).
The runner needs Python 3.11 or later, GCC, Linux `taskset` and `lscpu`,
and the FLINT, GMP, MPFR and OpenSSL development headers. It compiles the
signing and verification routines from the optimized submission. Key generation
is outside this benchmark. The runner checks the submission and test-vector
digests before timing and writes the raw rounds, summary and build settings
to a new output directory.

```sh
python3 experiments/native-signatures/run_squirrels.py \
  --submission /path/to/squirrels-v1.0.zip \
  --kat /path/to/squirrels-v1.0-KAT-V.zip \
  --cpu 2 --output experiments/native-signatures/results/new-squirrels-run
```

Use `--include` for headers outside the compiler’s normal search paths.

### LMS and XMSS

Requirements: Python 3, Rust/Cargo, Git and Linux `taskset` and `lscpu`. No external source
checkout is needed. From the repository root, run:

```sh
python3 experiments/native-signatures/run_stateful.py \
  --cpu 2 \
  --output experiments/native-signatures/results/new-stateful-run
```

This uses the same offline Cargo build policy. It checks the reference
vectors, runs both benchmarks sequentially and saves source hashes, raw
JSONL, summary statistics and power settings. Each output directory must
be new.

## Implementations and method

### Ed25519, ML-DSA and Falcon

ML-DSA uses the pure Rust `fips204` 0.4.6 crate, also used in the
[pq-kes experiment](../pq-kes/README.md), with randomised signing and an
empty context. Ed25519 uses `ed25519-dalek` 2.2.0. Rust 1.95.0 built both
with the release profile
and `-C target-cpu=native`.

Falcon uses the unmodified `Falcon-impl-20211101` sources in
[labrador revision 18b6814b](https://github.com/lazer-crypto/labrador/tree/18b6814bc81ebcdf1c6b7e033fe648d35005937d/Falcon-impl-20211101).
GCC 15.2.0 compiled them with `-O3 -march=native`, native floating point
and AVX2 enabled, and FMA disabled. Signing uses the ordinary randomised
`falcon_sign_dyn` API and padded signatures, 666 or 1,280 bytes.

The Ed25519, ML-DSA and Falcon benchmarks use 100 generated keys and 32-byte
messages. After warming up with 1,000 signatures and 1,000 verifications,
each of ten rounds signs 1,000 fresh messages and checks each signature
ten times. Each round also checks that all 1,000 signatures fail on
altered messages, outside timing.
Every timed verification succeeded. Falcon's reference test suite,
including its known-answer tests, passed under the same build options.

Message generation and initial random-generator seeding are excluded from
the timings. ML-DSA's ChaCha20 and Falcon's SHAKE256 generators are seeded
from the operating system. Signing times include random-byte generation
and use secret keys already loaded in memory. Rust keys contain precomputed
values, whereas Falcon's dynamic API decodes the secret key and rebuilds
its signing tree on each call. Verification includes public-key decoding
on every call for all schemes. Thus the signing APIs have different
precomputation costs.

### LMS and XMSS

We use the LMS and XMSS implementations from our
[pq-kes experiment](../pq-kes/README.md), compiled with Rust 1.95.0,
the `sha2` feature and `-C target-cpu=native`. SHA-256 uses the laptop's
SHA-NI instructions.

After warm-up, each round uses a fresh height-10 tree to sign 1,024
32-byte messages in index order, using each one-time key once.
Verification checks every signature ten times. Every timed signature
verifies and fails an altered-message check outside timing.

Key generation builds and caches the public tree before signing.
Signing times include index advancement in memory and signature encoding;
verification starts from encoded keys and signatures. Timings exclude
key generation, persisting the signing index, storage recovery and
transaction construction.

The harness checks the level-0 LMS signature from RFC 8554 Appendix F,
Test Case 2, and six XMSS reference vectors from the
[Plutus experiment](../hash-sigs-plutus/README.md),
including rejection of modified messages and signatures. The prototypes
use local seed derivation and do not establish standardised key-generation
conformance or production-ready state management.
