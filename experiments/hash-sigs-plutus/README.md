# Hash-based signature verification in Plutus

This experiment implements and measures hash-based signature verification
in Aiken using existing Plutus V3 builtins. It includes standard-based
verifiers, reduced-budget variants and simplified implementations for
cost comparison.

Several verifiers fit within transaction execution limits without new
builtins. The SLH-DSA-SHA2-128s test vector uses 47% of the memory limit
and 36% of the CPU limit. Reduced-budget and compressed variants give
smaller signatures and lower verification costs, but their parameters
or constructions are not standardised.

## Results

Each row gives the cost of verifying one valid signature with Aiken v1.1.21
and the Plutus V3 cost model. Percentages use transaction limits of
17,500,000 memory units and 10,000,000,000 CPU steps. Signature data sizes
count the bytes supplied to the verifier. Some verifiers omit fields from
the standard wire encoding.

| Scheme | Signature data (bytes) | SHA-256 calls (bound) | Memory units (% limit) | CPU steps (% limit) | Worst memory / CPU (% limit) |
|:---|---:|---:|---:|---:|---:|
| [SLH-DSA-SHA2-128s](lib/slhdsa/fips.ak) | 7,856 | 2,070 | 8,239,802 (47.08%) | 3,560,550,168 (35.61%) | ~66% / ~53% |
| [B-10](lib/fd24/verify.ak) | 4,368 | 1,043 | 4,333,676 (24.76%) | 1,902,237,195 (19.02%) | ~35% / ~27% |
| [E-2](lib/fd24/verify.ak) | 4,960 | 2,157 | 6,955,105 (39.74%) | 3,180,152,898 (31.80%) | ~56% / ~46% |
| [E-6](lib/fd24/verify.ak) | 5,232 | 1,348 | 5,444,141 (31.11%) | 2,370,648,566 (23.71%) | ~44% / ~34% |
| [H-5](lib/fd24/verify.ak) | 6,160 | 1,507 (2,842) | 6,264,924 (35.80%) | 2,700,417,179 (27.00%) | ~54% / ~42% |
| [I-12](lib/fd24/verify.ak) | 5,136 | 1,267 (2,287) | 5,198,473 (29.71%) | 2,258,804,745 (22.59%) | ~39% / ~32% |
| [SPHINCS+C](lib/wcfc/verify.ak) | 3,340 | 630 | 3,028,488 (17.31%) | 1,346,378,209 (13.46%) | 18%\* / 14%\* |
| [PORS+FP](lib/porsfp/verify.ak) | 3,116 | 622 | 4,386,186 (25.06%) | 1,747,900,073 (17.48%) | 28%\* / 20%\* |
| [LM-OTS N32/W4](lib/lmots.ak) | 2,176 | 497 | 2,631,886 (15.04%) | 1,597,043,656 (15.97%) | ~25% / ~29% |
| [WOTS+ SHA-256, w=16](lib/wots/rfc.ak) | 2,144 | 1,576 | 4,128,881 (23.59%) | 2,667,432,708 (26.67%) | 40% / 46% |
| [LMS, height 10, LM-OTS N32/W4](lib/lms.ak) | 2,500 | 598 | 3,042,263 (17.38%) | 1,868,854,815 (18.69%) | ~26% / ~29% |
| [XMSS-SHA2_10_256](lib/xmss/rfc.ak) | 2,496 | 1,790 | 4,834,398 (27.63%) | 3,061,010,195 (30.61%) | ~45% / ~52% |

A tilde (~) marks a worst-case estimate from hash-chain lengths. An asterisk
(\*) marks the highest cost observed across test vectors. The WOTS+ worst case
is measured with a digest chosen to maximise the chain work.

For H-5 and I-12, the SHA-256 call bound in parentheses counts 35 chains
of up to 15 steps per WOTS+ layer. H-5 has five layers and 217 other calls.
I-12 has four layers and 187 other calls. The two 32-byte message vectors
per variant give a linear estimate of memory and CPU at the call bound.
Their hash counts are close together, so the extrapolated costs are approximate.

Lamport's 16,384-byte witness alone reaches the transaction-size limit.

B-10 has a signing budget of 2^20 requests per key. E-2 and E-6 allow
2^30, and H-5 and I-12 allow 2^40. The SPHINCS+C and PORS+FP configurations use 2^20.
Signers must count all signing requests and stay within the budget to
maintain the target security level. LMS and XMSS require signing-state
management to prevent one-time-key reuse. Standalone WOTS+ must receive
a hash digest that binds the intended message.

## Findings

- SLH-DSA verification cost varies with the number of hash-chain steps.
  Extrapolating measured costs to a conservative bound of 3,675 steps
  gives about 66% of the memory limit and 53% of the CPU limit for
  SLH-DSA-SHA2-128s. The chain digits depend on hash outputs, so a signer
  cannot choose them directly to force this case. These figures are
  estimates for budgeting, rather than measurements of a valid signature
  reaching the bound. Transaction construction must also allow for vault
  logic and any other scripts.

- Hash-chain verification accounts for most of the work. At equal chain
  lengths, standalone LM-OTS costs only about 3% less than full LMS;
  the height-10 Merkle authentication path adds relatively little.
  Reusing hash-input prefixes and reducing loop overhead lowered the
  XMSS test vector's costs from 90% memory and 114% CPU to 28% and 31%,
  while retaining compatibility with the reference vectors.

- Smaller signatures do not always mean cheaper verification. E-2 saves
  272 bytes compared with E-6, but uses 40% memory and 32% CPU versus
  E-6's 31% and 24% on the tested vectors. Both have a 2^30 signing budget.
  Their parameters are not standardised; E-2 also uses a custom
  final-chunk padding convention for its Winternitz digit encoding.

- SPHINCS+C uses 17% memory and 13% CPU, compared with PORS+FP's 25% and
  17%, despite making slightly more SHA-256 calls (630 versus 622).
  Its simpler authentication-path processing saves execution work, while
  PORS+FP gives a 224-byte smaller signature. Both remain experimental
  constructions.

## SLH-DSA vault

The [SLH-DSA vault](validators/slhdsa_fips_vault.ak) verifies a signature
over a spending instruction that fixes the consumed vault input, normal
inputs, outputs, fee and validity interval. A complete transaction passes
local Scalus ledger validation and independent Aiken transaction simulation.
Node and public-testnet deployment have not been tested.

The other validator wrappers are for measurements only and must not be
used as vaults. The [vault README](offchain/README.md) explains the
signed fields, transaction restrictions and tests. All test keys are
public fixtures and must never hold real funds.

## Run

Requirements: Aiken v1.1.21 and Python 3. The project uses Aiken stdlib
v2.2.0. From the repository root:

```sh
cd experiments/hash-sigs-plutus
python3 gen_vectors.py
aiken check
aiken build
```

The tests report memory and CPU execution units. The build writes the
compiled validators to `plutus.json`. If redirected output hides compiler
diagnostics, run `script -qec "aiken check" /dev/null`.

To run the complete vault transaction tests, install Node.js 20 or later
and run these commands from the experiment directory:

```sh
npm ci --ignore-scripts
npm run test:vault
```

For independent Aiken simulation and the test setup, see the
[vault instructions](offchain/README.md#run).

To count SHA-256 builtin calls on the verification vectors:

```sh
python3 offchain/count_verification_hashes.py
```

The counter instruments a temporary source copy. Its execution-unit costs
are discarded; it does not change the verification-cost measurements.

## Implementations and test vectors

The [LMS tests](lib/lms_test.ak) check the level-0 signature in RFC 8554
Appendix F, Test Case 2. The [XMSS tests](lib/xmss/rfc_conformance_test.ak)
check six vectors from the reference implementation. The
[SLH-DSA verification tests](lib/slhdsa/vectors_reference.ak) check all
28 SHA2-128s internal and pure external cases from the
[pinned NIST ACVP sample](https://github.com/usnistgov/ACVP-Server/blob/c719d09ba78c58c8a2083f0967c23fafb2e088bc/gen-val/json-files/SLH-DSA-sigVer-FIPS205/internalProjection.json).
Four cases expect acceptance and 24 expect rejection. Each test name includes
the NIST case ID. The [context-length tests](lib/slhdsa/fips_test.ak) check
that the verifier accepts a valid signature with a 255-byte context and
returns `False` for a 256-byte context.

B-10, E-2, E-6, H-5 and I-12 use the reduced-budget parameters from
[Smaller SPHINCS+](https://eprint.iacr.org/2024/018). The
[SPHINCS+C](https://eprint.iacr.org/2022/778) and
[PORS+FP](https://eprint.iacr.org/2025/2069) configurations use the
implementations in [pq-sphincs](../pq-sphincs/README.md). Their test
vectors are checked in. To regenerate them from this directory:

```sh
cargo run --release --manifest-path ../pq-sphincs/Cargo.toml \
  --bin gen_aiken_porsfp > lib/porsfp/vectors.ak
cargo run --release --manifest-path ../pq-sphincs/Cargo.toml \
  --bin gen_aiken_wcfc > lib/wcfc/vectors.ak
cargo run --release --manifest-path ../pq-sphincs/Cargo.toml \
  --bin gen_aiken_fd24 > lib/fd24/vectors.ak
```

Each generator verifies its signatures before emitting them. Run
`aiken check -m fd24/verify_test` for the [FD24 tests](lib/fd24/verify_test.ak).
The `rejects_wrong_msg` tests change the first byte of the 32-byte message
and verify that the same signature and public key fail.
`python3 gen_vectors_fips205.py --sigver internalProjection.json` regenerates
the checked-in Aiken verification tests from the pinned sample above.
`python3 gen_vectors_fips205.py <dir>` reruns the supported SLH-DSA-SHA2-128s ACVP
suites and regenerates their vectors. Its docstring lists the required
ACVP input files.
