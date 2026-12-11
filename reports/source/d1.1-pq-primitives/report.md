---
title: Post-quantum primitives for Cardano
subtitle: Technical report
author: Input Output (IO)
date: 2 December 2026
abstract: |
  In this report, we analyse post-quantum alternatives to the classical signature schemes used across Cardano. We identify quantum threats and operational requirements. We prototype and benchmark lattice-based and hash-based schemes for native payment and stake credentials, verification in Plutus, Praos cold keys and key-evolving signatures (KES), and Leios signature aggregation. We give recommendations on candidate schemes for those components and identify their security and implementation risks.
---

# 1. Introduction

Cardano relies on public-key cryptography to authorise transactions, determine eligibility for block production and
validate blocks. The upcoming Leios protocol uses committee votes to certify transaction validity. These operations employ elliptic-curve cryptography which is vulnerable to quantum attacks. A _cryptographically relevant quantum computer_ (CRQC)
is a quantum computer capable of breaking classical public-key
cryptography. Such a computer could recover secret keys
from public verification keys.

We analyse the quantum threats to Cardano, identify
the current operational requirements, and assess candidate post-quantum schemes
through prototypes and benchmarks. The cryptographic requirements differ across components. Wallets need signing schemes that remain safe when users restore backups or sign from different devices. Pool cold keys sign infrequently, but their operational certificates
are transmitted in every block header, so their size affects block diffusion time. Block signing uses key-evolving signatures (KES), which require key evolution and erasure of obsolete secrets for forward security. Leios requires forming compact certificates from independent votes, with verification fast enough to keep the block diffusion within the time bound assumed by its security argument [[CIP-0164]]. Therefore, each component has its own post-quantum candidates and evaluation metrics.

We focus on lattice-based and hash-based signatures, covering standardised
schemes and experimental variants for optimisations. We prototype and evaluate native signature
operations, Plutus signature verification, KES constructions, and signature aggregation for Leios. Our
assessments cover verification-key and signature sizes, computational
costs and signing-state requirements. We also propose optimisations to reduce the size and computational overhead of post-quantum signatures, and identify limitations in security analysis
and implementation. Designing efficient post-quantum verifiable random functions (VRFs) remains an open challenge and is out of the scope of this report.

**Cryptographic agility.** Cardano needs cryptographic agility for both hash functions and signature schemes.
It should support alternatives based on different security assumptions and give wallets and stake pools a way to switch quickly if new attacks emerge. Such attacks may come much sooner than expected, as cryptanalysis is advancing rapidly with frontier AI models. Anthropic recently found an asymptotically faster quantum algorithm for certain
structured-lattice problems [[AnthropicLattices26]]. The attack remains impractical at
standardised parameters, but future optimisations could threaten the deployed parameter sets.
For NIST’s standardised lattice-based schemes, the Cryptography Incident Review Group
(CIRG) recommends choosing the highest security level each application can support [[CIRG26]].

```{=latex}
\Needspace{9\baselineskip}
```

**Main recommendations for Cardano components:**

- **Payment and stake credentials:** We prioritise standardised and stateless
  schemes, with ML-DSA-44, ML-DSA-87 and SLH-DSA-SHA2-128s as the main options.
  Falcon-512 and Falcon-1024 have smaller combined signature and verification key size but require careful signing
  implementations. SLH-DSA variants B-10, E-2, H-1 and I-2 give smaller signatures than SLH-DSA-SHA2-128s by reducing signing budgets, although their parameters are not standardised.
- **Plutus:** Plutus can verify a hash-based signature, such as SLH-DSA-SHA2-128s, SLH-DSA variants B-10, E-2, H-5, or I-12, within the execution limits of a single transaction without any new builtins. This enables us to create post-quantum Plutus vaults for long-term cold storage and infrequent
  spending before native post-quantum credentials become available.
- **Praos cold keys and operational certificates:** SLH-DSA-SHA2-128s is the conservative choice for long-lived pool cold keys. Cardano could also support ML-DSA-44 and ML-DSA-87 to keep a lattice-based alternative available. Introducing certificate references or transaction
  registration could reduce repeated transmission in block headers, easing the size constraints on scheme selection.
- **Praos KES:** We recommend the reduced-budget SLH-DSA variant bb-6, cached slot-XMSS and ML-DSA-44, all using our HashedCompactSum6 construction to reduce signature size. Caching the KES Merkle tree speeds up key evolution. Our cached slot-XMSS maps each slot in a KES period to an XMSS index and uses several optimisations to reduce signature size. It gives the smallest signatures and fastest verification, but requires further security analysis and protection against signing different headers for the same slot.
- **Leios:** Leios requires a post-quantum signature aggregation scheme to form committee certificates. Aerie's Falcon aggregation and leanXMSS aggregation with leanVM are among the state-of-the-art approaches. Given their current aggregate sizes and computational costs, Leios’s post-quantum migration may require further scientific advances for more practical signature aggregation schemes.

Section 2 introduces the PQ signature families and our prototypes. Section 3
assesses native payment and stake credentials, and Section 4 evaluates signature verification in Plutus.
Sections 5 and 6 discuss Praos cold keys, operational certificates and
KES constructions, and Section 7 describes quantum threats for VRF. Section 8 evaluates signature aggregation schemes for Leios. Section 9 concludes with our recommendations.

# 2. Overview of post-quantum signatures

We focus on two categories of post-quantum signatures: lattice-based signatures (ML-DSA and Falcon) and hash-based
signatures (XMSS, LMS and SLH-DSA). We prototype and evaluate standardised schemes from both categories, alongside variants with parameters tailored to individual Cardano
components. We did not investigate other recent proposals, including code-based signatures (e.g., SDitH) and isogeny-based signatures (e.g., SQIsign), because they were less mature and had not been standardised at the time of writing [[NIST-Additional]].

## 2.1 Lattice-based signatures

A lattice is a set of points generated by integer combinations of basis
vectors. In high dimensions, finding particular short vectors can be hard
even when the lattice's description is public. ML-DSA and Falcon use
polynomial rings to reduce key sizes and computation costs. Security depends on each scheme’s algebraic structure, secret distribution and parameter choices.

The Module-Lattice-Based Digital Signature Algorithm (ML-DSA), derived
from Dilithium, is standardised in NIST FIPS 204. Its signer masks
secret-dependent arithmetic and rejects unsuitable
responses before releasing a signature. Verification checks a public
algebraic relation and bounds on the response [[FIPS204]].

Falcon [[FalconSpec]] uses NTRU lattices, a structured family built from polynomial
relations. Falcon gives compact signatures, but signing requires Gaussian sampling using floating-point arithmetic, which is challenging to implement and audit securely. Faults in its Gaussian sampler can expose the signing key.
McCarthy et al. analyse these attacks and evaluate countermeasures against fault and timing attacks [[BEARZ]]. Recent work replaces floating-point arithmetic in Falcon signing with
fixed-point arithmetic [[FalconFixed]]. NIST's September 2026 plan for
FN-DSA proposes fixed-point arithmetic for both key generation and signing
[[FNDSAPlan]].
FN-DSA, the standard being developed from Falcon, was not final at the
time of writing.
Falcon signing uses a salt to randomise the message's hash target. Its
security proof requires that a signer never publish two different
signatures for the same hash target. Removing the salt or using a common salt therefore requires
a mechanism such as deterministic signing to prevent generating two signatures for the same message hash
[[FalconSpec], sec. 2.2.2].

Algebraic structure is also a security concern for lattice-based schemes. Recent work [[HJO26]] shows
that ring symmetries can reduce estimated attack costs for module and
ring variants of Learning with Errors (LWE) compared with corresponding
unstructured instances.
The paper quantifies this effect for sparse-secret homomorphic encryption
and Kyber/ML-KEM. In our correspondence, the authors confirmed that their
attack does not impact ML-DSA's security. [[Smart26]] used ChatGPT to explore a conditional subexponential-time attack on certain Ring-LWE instances, although it gives no security estimate for a specific scheme.

Anthropic [[AnthropicLattices26]] published four papers on the security of lattice-based cryptography. The first paper gives quasi-polynomial-time quantum algorithms for certain problems on integral lattices and module lattices. For the module lattices, the algorithm's running time grows roughly as $n^{\mathrm{poly}(k)\log n}$, where $n$ is the ring degree and $k$ the module rank (the number of independent coordinates over the ring).
The improvement over earlier attacks is asymptotic, which is significant. However, the attack remains impractical at current
ML-DSA and ML-KEM parameters. The Cryptography Incident
Review Group (CIRG) estimates that even $2^{1000}$ quantum operations
would fall far short for either ML-DSA-44 or ML-KEM-512 [[CIRG26]].
CIRG recommends continuing the post-quantum transition. For ML-DSA and
ML-KEM, its advice is to use the highest security level the application can support
[[CIRG26]]. Future improvements could make quantum attacks on structured-lattice schemes more efficient at the parameter sizes used today.

## 2.2 Hash-based signatures

Hash-based signature schemes use cryptographic hash functions to construct one-time or few-time signatures and combine them to support many messages. A one-time signing
key can sign at most one message. Its signature reveals secret values
or intermediate hash-chain values selected according to the message.
The verifier hashes these values and checks the result against the verification
key. Signing different messages with the same key can reveal enough
information to forge signatures [[RFC8391]; [RFC8554]].

A many-time signature scheme can be constructed by using a Merkle tree to combine many one-time verification keys into a single root. A signature includes an authentication
path consisting of the sibling hashes needed to reconstruct that root. The eXtended
Merkle Signature Scheme (XMSS) and the Leighton-Micali Signature scheme
(LMS) use this approach. They are _stateful_: signers must track which
one-time keys have been used, including across backups and concurrent
signing [[RFC8391]; [RFC8554]]. NIST approves selected parameter sets through SP 800-208. Its final
transition report cautions that these schemes are not intended for
general use: preventing one-time-key reuse requires strict operational
controls, including across distributed signers. These constraints must
be assessed for each proposed Cardano use [[SP800208]; [IR8547], sec. 2.1.1].

The Stateless Hash-Based Digital Signature Algorithm (SLH-DSA), derived
from SPHINCS+, is specified in FIPS 205. It combines a few-time signature with layers of Merkle-tree
authentication. Message-dependent selection distributes signing requests
across a large space of internal keys. This avoids tracking used keys,
at the cost of larger signatures and more hash computation [[FIPS205]].
SLH-DSA supports a very large number of signatures, but it still has a _signing budget_, which is the maximum number
of signing requests for a given parameter set at the target security level. Exceeding this budget gradually reduces the security level rather than causing an immediate failure. A smaller signing budget can allow parameter choices that reduce signature size, as shown by the reduced-budget SPHINCS+ variants in [[FD24]]. The signer must track the total number of signing requests, including those signatures that are discarded or never published, and stay within the budget to maintain the target security level.

## 2.3 Hybrid signatures

A _hybrid signature scheme_ [[RFC9955]] can combine a post-quantum scheme with a
classical scheme to hedge against unexpected weaknesses in the
post-quantum scheme or its implementation while preventing quantum attacks.
The overhead of adding a classical scheme is very small. For example, Ed25519 adds only 96 bytes for the verification key and signature, with signing and verification times in tens of microseconds. A simple general construction for a hybrid scheme is to pair the
verification keys and signatures:

```text
hybrid_pk  = (pq_pk, classic_pk)
hybrid_sig = (pq_sig, classic_sig)
```

The hybrid verification key `hybrid_pk` is composed of two verification keys and is authenticated as a single verification key. Both signatures must be generated for the same message, and verification succeeds only if both are valid. This protects
against message forgery as long as at least one component remains secure.

Composite ML-DSA, standardised for X.509 in [[RFC10073]], combines ML-DSA with RSA, ECDSA, or Ed25519. It uses the standard component algorithms
with a combiner that prepends a prefix, an algorithm
label and an application context to the message hash before signing.
Silithium [[Silithium]] takes a more integrated approach, combining ML-DSA
with a modified elliptic-curve Schnorr construction. It derives the Schnorr
challenge from the ML-DSA signature and includes the elliptic-curve
commitment and public key in ML-DSA's context, binding the components
together. Silithium is specified in an Internet-Draft and is not yet a standard.

## 2.4 Overview of our prototypes

We prototype and evaluate post-quantum signature schemes with different parameters and constructions tailored to individual Cardano components. The same scheme
may use different parameter sets across applications, depending on their
signing frequency, lifetime budget, signature and verification key sizes and computational costs. Some parameter sets and constructions we explore are experimental. The component sections identify gaps in security analysis, implementation limitations and operational risks.

The prototypes cover native signature operations, verification in Plutus,
key-evolving signatures (KES) for block signing, and signature aggregation
for committee votes. The native signature and KES benchmarks are performed on an Intel Core i7-1260P
laptop, using
[SHA-NI](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sha-extensions.html)
processor instructions to accelerate SHA-256. The hardware support for SHA-NI is widely available
on modern x86 processors. Aggregation benchmarks use an AWS
r7i.8xlarge instance with 32 vCPUs and 256 GiB of memory. All the implementation and benchmark details can be found in [experiments directory](../../../experiments).

| Prototype area        | What we evaluated                                                                                             | Experiments                                                                                                                                                                                                                                        | Benchmark machine          |
| :-------------------- | :------------------------------------------------------------------------------------------------------------ | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :------------------------- |
| Native signatures     | Verification key and signature sizes; signing and verification times for lattice-based and hash-based schemes | [native-signatures](../../../experiments/native-signatures/README.md), [pq-sphincs](../../../experiments/pq-sphincs/README.md)                                                                                                                           | Intel Core i7-1260P laptop |
| Plutus verification   | CPU and memory execution budgets for hash-based verifiers and modified lattice-based verifiers                | [hash-sigs-plutus](../../../experiments/hash-sigs-plutus/README.md), [falcon-plutus](../../../experiments/falcon-plutus/README.md), [mldsa-plutus](../../../experiments/mldsa-plutus/README.md)                                                             | Plutus execution units     |
| KES constructions     | Signature sizes; costs of signing, verification, key generation and key evolution                             | [pq-kes](../../../experiments/pq-kes/README.md)                                                                                                                                                                                                       | Intel Core i7-1260P laptop |
| Signature aggregation | Aggregate proof sizes, proving and verification times, and memory usage                                       | [leanvm-xmss-aggregation](../../../experiments/leanvm-xmss-aggregation/README.md), [lazer-falcon-aggregation](../../../experiments/lazer-falcon-aggregation/README.md), [aerie-falcon-aggregation](../../../experiments/aerie-falcon-aggregation/README.md) | AWS r7i.8xlarge            |

Table: Prototype and benchmark overview.

**Hash choice.** On the benchmark machine, SHA-256 with hardware SHA extensions is about twice as fast as [Blake2b](../../../experiments/pq-kes/measurements.md#hash-backend-and-verification-costs) when hashing millions of short inputs during KES operations. Using SHA-256 therefore meets SP 800-208’s hash requirement without a performance penalty.

# 3. Payment and stake credentials

In Cardano, a credential specifies who can authorise ledger actions, such as spending funds and delegating stake. Payment
credentials control spending from transaction outputs, while stake
credentials authorise staking actions such as delegation and reward
withdrawal [[Shelley]]. Both roles can use a key credential or a script credential. A key
credential contains the hash of a verification key. To authorise an action,
a transaction provides a witness containing the verification key and
an Ed25519 signature. A script credential contains the hash of a native or Plutus script
whose conditions must be satisfied to authorise the action.

## 3.1 Quantum threats

A CRQC could use Shor's algorithm to
recover an Ed25519 signing key from its verification key and forge
signatures [[NIST-PQC]]. For payment credentials, this would allow
unauthorised spending. For stake credentials, it would allow unauthorised
delegation changes and reward withdrawals.
Exposure to this threat depends on whether the verification key has been revealed. A key
hash alone does not provide the verification key needed for this attack, but a
transaction witness reveals it when the transaction is broadcast. Verification keys
may also be disclosed off-chain. A first spend could be raced
by a forged transaction if the attacker can recover the signing key before the transaction
confirmation. For script credentials, exposure depends on the script’s authorisation logic, particularly whether it relies on quantum-vulnerable signatures.

## 3.2 Candidates, benchmarks and assessment

We first discuss schemes standardised by NIST or selected for standardisation,
which are our main recommendations for payment and stake credentials.
We then examine several optimised hash-based variants that reduce signature size through smaller signing budgets, target-sum encoding and forced pruning. Finally, we assess
the suitability of all the schemes for these applications.

### 3.2.1 Standardised signature schemes

The table below compares lattice-based and hash-based schemes by security level, verification key and signature sizes, signing and verification times, and signing-state requirements. Ed25519
provides the current Cardano baseline [[Shelley]]. The combined column sums the verification key and signature sizes, which together account for most of a Cardano key witness.
For more benchmark details and timings, see our [native-signatures](../../../experiments/native-signatures/README.md) and [pq-sphincs](../../../experiments/pq-sphincs/README.md) experiments.

| Scheme and parameters                   | Family               | Signing state | NIST security category | Verification key (Byte) | Signature (Byte) | Combined (Byte) | Sign (ms) | Verify (ms) |
| :-------------------------------------- | :------------------- | :------------ | ---------------------: | ----------------------: | ---------------: | --------------: | --------: | ----------: |
| Ed25519 (baseline)                      | Elliptic-curve       | Stateless     |                    N/A |                      32 |               64 |              96 |    0.0141 |      0.0323 |
| ML-DSA-44                               | Lattice (module-LWE) | Stateless     |                      2 |                   1,312 |            2,420 |           3,732 |    0.1797 |      0.0618 |
| ML-DSA-87                               | Lattice (module-LWE) | Stateless     |                      5 |                   2,592 |            4,627 |           7,219 |    0.3598 |      0.1664 |
| Falcon-512 (padded)                     | Lattice (NTRU)       | Stateless     |                      1 |                     897 |              666 |           1,563 |    0.1328 |      0.0234 |
| Falcon-1024 (padded)                    | Lattice (NTRU)       | Stateless     |                      5 |                   1,793 |            1,280 |           3,073 |    0.2678 |      0.0467 |
| SLH-DSA-SHA2-128s                       | Hash                 | Stateless     |                      1 |                      32 |            7,856 |           7,888 |     184.9 |       0.191 |
| LMS (SHA-256, height 10, LM-OTS N32/W4) | Hash                 | Stateful      |                      5 |                      56 |            2,508 |           2,564 |    0.0334 |      0.0315 |
| XMSS-SHA2_10_256                        | Hash                 | Stateful      |                      5 |                      68 |            2,500 |           2,568 |    0.1053 |      0.1217 |

Table: Standardised and standardisation-track signature schemes for payment and stake credentials. LMS and XMSS are included only for comparison.

NIST security categories range from 1 to 5, with higher categories requiring more computational effort to break a scheme.
For example, category 1 uses exhaustive key search against AES-128 as its benchmark, while category 5 uses AES-256.
ML-DSA and SLH-DSA are standardised in FIPS 204 and FIPS 205, respectively.
LMS and XMSS are specified in RFC 8554 and RFC 8391, with selected parameter
sets approved by NIST SP 800-208. Falcon was selected for standardisation
as FN-DSA, whose standard was not final at the time of writing
[[FNDSAPlan]; [IR8547]]. Security categories follow NIST IR 8547, Table 3; Falcon’s categories are its submitted security targets [[IR8547]; [FalconSpec]].

For comparison, we measured Squirrels-V [[Squirrels]], an unstructured-lattice signature scheme targeting NIST category 5. Its verification key is 2,786,580 bytes, and signature size is around 1,883 bytes on average. In our [Squirrels-V benchmark](../../../experiments/native-signatures/README.md#squirrels-v-results), signing took 8.336 ms, and verification took 0.328 ms (including public-key decoding).

### 3.2.2 Optimised stateless hash-based variants and benchmarks

The standardised SLH-DSA defines a signing budget of $2^{64}$ signatures, far beyond practical transaction-signing needs. At one signature per second, it would take about 585 billion years to exhaust that budget. Choosing parameters for a smaller signing budget can reduce signature size. For native credentials, we compare B-10 and B-7 at $2^{20}$ signing requests per key, E-2 and E-6 at $2^{30}$, and H-1 and I-2 at $2^{40}$. The table also gives native timings for H-5 and I-12, the two $2^{40}$ variants we tested in Plutus (Section 4.1.1). These variants from _Smaller SPHINCS+_ [[FD24]] target 128-bit security within their respective budgets.
Recent research on target-sum grinding [[SPHINCS+C]] and forced pruning [[PORS+FP]] further reduces signature size by introducing
counter grinding, i.e., the signer retries with different counter values until the hash output meets the required conditions.

Our [pq-sphincs](../../../experiments/pq-sphincs/README.md) prototype
compares the SLH-DSA baseline with reduced budget parameter sets from
[[FD24]], and with SPHINCS+C and PORS+FP variants.
These research variants are neither standardised nor on a standardisation track.

| Configuration                | Signing budget | Signature (Byte) | Combined (Byte) | Sign (ms) | Verify (ms) |
| :--------------------------- | -------------: | ---------------: | --------------: | --------: | ----------: |
| SLH-DSA-SHA2-128s (baseline) |       $2^{64}$ |            7,856 |           7,888 |     184.9 |       0.191 |
| SLH-DSA B-10                 |       $2^{20}$ |            4,368 |           4,400 |      45.3 |       0.082 |
| SLH-DSA B-7                  |       $2^{20}$ |            4,336 |           4,368 |      71.1 |       0.056 |
| SLH-DSA E-2                  |       $2^{30}$ |            4,960 |           4,992 |      76.2 |       0.140 |
| SLH-DSA E-6                  |       $2^{30}$ |            5,232 |           5,264 |      68.0 |       0.107 |
| SLH-DSA H-1                  |       $2^{40}$ |            5,840 |           5,872 |      82.1 |       0.564 |
| SLH-DSA H-5                  |       $2^{40}$ |            6,160 |           6,192 |      85.5 |       0.169 |
| SLH-DSA I-2                  |       $2^{40}$ |            4,592 |           4,624 |     781.0 |       0.629 |
| SLH-DSA I-12                 |       $2^{40}$ |            5,136 |           5,168 |     722.2 |       0.134 |
| SPHINCS+C                    |       $2^{20}$ |            3,340 |           3,372 |     505.5 |       0.056 |
| PORS+FP                      |       $2^{20}$ |            3,116 |           3,148 |     645.3 |       0.063 |

Table: Stateless hash-based variants from research papers.

The [parameter list](../../../experiments/pq-sphincs/PARAMETERS.md) gives the full settings for each variant.
The SLH-DSA variants in the table preserve the SLH-DSA mechanisms while changing
parameters for lower signing budgets. B-10 uses a total tree height of 24
split into three layers, and B-7 uses height 18 in two layers. E-2 and E-6
both use height 32 in four layers. H-1 uses height
42 in seven layers and H-5 uses height 40 in five. I-2 uses height 45 in
five layers and I-12 uses height 44 in four. The Winternitz parameter
determines how many values each hash chain can encode. It is 32 for E-2,
64 for H-1, 128 for I-2 and 16 for the other [[FD24]] variants in the table.
SPHINCS+C and PORS+FP use height 24 in two layers and a Winternitz
parameter of 16. These two compressed variants reduce signature size at the cost of increasing signing
time, which varies with the number of grinding attempts.

### 3.2.3 Suitability for payment and stake credentials

Among the stateless signatures, ML-DSA has a smaller witness than the SLH-DSA. ML-DSA-44 increases the combined payload to about 39 times the Ed25519
baseline, while SLH-DSA-SHA2-128s increases it to about 82 times. These ratios
apply to the key and signature size, not the entire transaction. Larger
witnesses increase transaction fees under byte-based pricing and reduce
how many transactions fit within a fixed block-size limit. Falcon-512 gives the smallest payload of 1,563 bytes, but the sampling and implementation risks described in
Section 2.1 make secure wallet signing more challenging.
At category 5, the combined verification key and signature occupy 3,073 bytes
for padded Falcon-1024 and 7,219 bytes for ML-DSA-87.

SLH-DSA variants B-10 and E-2, with reduced budgets of $2^{20}$ and
$2^{30}$ signing requests respectively, give ~40% smaller signatures than
SLH-DSA-SHA2-128s. At a budget of $2^{40}$, I-2 saves 1,248 bytes per
witness compared with H-1, but signing takes 781 ms with I-2 and 82 ms
with H-1. At one signing request per second per key, a $2^{20}$ budget
lasts about 12 days, a $2^{30}$ budget about 34 years, and a $2^{40}$
budget about 35,000 years. These reduced-budget parameter sets are not standardised, making support in hardware wallets and HSMs less likely. As discussed in Section 2.2, the signer must track the total number of signing requests and stay within the budget to maintain the target security level.

We do not recommend LMS or XMSS for general-purpose transaction signing.
Their statefulness creates high operational risks: restoring an outdated
backup or signing concurrently from multiple devices can reuse a one-time
key and cause signature forgery. Although the height-10 configurations
for XMSS and LMS support 1,024 signatures, every signature requires persistent
state to prevent index reuse. Neither seed recovery nor ledger transaction history provides a complete record of used signing indices. Their small signatures and low computation costs
do not outweigh these risks for ordinary wallets.

Payment and stake credentials share the same authorisation infrastructure.
Parameter choices should reflect the expected signing workload, witness
costs and wallet recovery requirements.
For hash-based signatures, particularly reduced-budget variants, a wallet must count all the signing requests toward the budget even when the resulting transactions are never confirmed in the ledger.

# 4. Plutus signature verification

[Plutus](https://plutus.cardano.intersectmbo.org/docs/) scripts can protect
funds by requiring a post-quantum signature to authorise spending.
Verification of several hash-based schemes fits within Plutus's per-transaction CPU and
memory execution limits without requiring new builtins. Such a _Plutus vault_ can protect funds against
quantum attacks without waiting for native key credentials to migrate to
post-quantum signatures. Holders can keep funds in the vault through the
post-quantum transition and move them to native post-quantum credentials once available,
or spend earlier when needed.
Meanwhile, vault funds can remain delegated through a separate key or script stake credential, without running the spending validator or moving the funds. A Plutus staking script can also require post-quantum signatures to protect delegation and reward withdrawals.

This approach is best suited to long-term cold storage and infrequent
spending. As shown in Section 4.1 below, signature verification in Plutus consumes a substantial share of the
transaction’s CPU and memory budgets, leaving less capacity for other script
operations. Signatures, verification keys and script data also increase
transaction size. Both execution costs and transaction size contribute to fees and limit how many vault spends can fit
in a block.

## 4.1 Candidates and benchmark results

We implemented hash-based and lattice-based signature verification using
existing Plutus V3 builtins and evaluated their execution costs. The
benchmarks provide CPU and memory execution units under the Plutus cost
model, rather than the native timings in Section 3. Percentages below are
calculated using the mainnet transaction limits of 17,500,000 memory units
and 10,000,000,000 CPU steps. The transaction size limit is 16,384 bytes (16
KiB).

### 4.1.1 Hash-based signatures

Hash-based signatures can be verified using existing hash and bytestring
operations from Plutus V3. We prototyped SLH-DSA-SHA2-128s and several
reduced-budget and compressed variants, alongside
LM-OTS, WOTS+, LMS and XMSS to compare their signature sizes and
verification costs in our [hash-sigs-plutus](../../../experiments/hash-sigs-plutus/README.md) experiment.

The SLH-DSA, LMS and XMSS specifications include SHA-256-based variants that can use the existing Plutus SHA-256 builtin. FIPS 205 and RFC 8391 also
define SHAKE-based variants, but none of these standards defines
Blake2-based variants [[FIPS205]; [RFC8391]; [RFC8554]].

| Scheme and parameters                   | Signing state | Signing budget | Signature data (Byte) | Hash calls | Measured memory (%) | Measured CPU (%) | Worst memory (%) | Worst CPU (%) |
| :-------------------------------------- | :------------ | -------------: | --------------------: | ---------: | ------------------: | ---------------: | ---------------: | ------------: |
| SLH-DSA-SHA2-128s                       | Stateless     |       $2^{64}$ |                 7,856 |      2,070 |                  47 |               36 |              ~66 |           ~53 |
| SLH-DSA B-10                            | Stateless     |       $2^{20}$ |                 4,368 |      1,043 |                  25 |               19 |              ~35 |           ~27 |
| SLH-DSA E-2                             | Stateless     |       $2^{30}$ |                 4,960 |      2,157 |                  40 |               32 |              ~56 |           ~46 |
| SLH-DSA E-6                             | Stateless     |       $2^{30}$ |                 5,232 |      1,348 |                  31 |               24 |              ~44 |           ~34 |
| SLH-DSA H-5                             | Stateless     |       $2^{40}$ |                 6,160 |      1,507 |                  36 |               27 |              ~54 |           ~42 |
| SLH-DSA I-12                            | Stateless     |       $2^{40}$ |                 5,136 |      1,267 |                  30 |               23 |              ~39 |           ~32 |
| SPHINCS+C                               | Stateless     |       $2^{20}$ |                 3,340 |        630 |                  17 |               13 |             18\* |          14\* |
| PORS+FP                                 | Stateless     |       $2^{20}$ |                 3,116 |        622 |                  25 |               17 |             28\* |          20\* |
| LM-OTS (N32/W4)                         | One-time      |              1 |                 2,176 |        497 |                  15 |               16 |              ~25 |           ~29 |
| WOTS+ (SHA-256, $w=16$)                 | One-time      |              1 |                 2,144 |      1,576 |                  24 |               27 |               40 |            46 |
| LMS (SHA-256, height 10, LM-OTS N32/W4) | Stateful      |       $2^{10}$ |                 2,500 |        598 |                  17 |               19 |              ~26 |           ~29 |
| XMSS-SHA2_10_256                        | Stateful      |       $2^{10}$ |                 2,496 |      1,790 |                  28 |               31 |              ~45 |           ~52 |

Table: Hash-based signature verification costs in Plutus.
Memory and CPU usages are represented as percentages of the transaction limits. Values marked ~ are conservative estimates from chain-length bounds and measured costs.
These ceilings are not expected to be reachable in practice. \* denotes the
maximum observed across tested signatures.

All listed verifiers fit within the transaction execution limits on the tested signatures.
SLH-DSA-SHA2-128s supports stateless signing with a large signing budget,
while the reduced-budget variants give smaller signatures and lower
verification costs. As discussed in Section 2.2, the signer must count all signing requests and stay within the budget to maintain the target security level. SPHINCS+C and PORS+FP reduce signature size further
through grinding and pruning at signing time, but they are experimental
constructions.

The one-time schemes LM-OTS and WOTS+ have lower verification costs, but
signing more than one message with the same key risks forgery. LMS and XMSS
extend the number of uses through a Merkle tree but are still subject to the
state-management risks described in Section 3.2.3. We therefore do not recommend
one-time or stateful schemes for general-purpose wallets. Stateless schemes
have signing budgets but do not require persistent state to prevent
one-time-key reuse, reducing the associated risk of forgery from
state-management failures.

### 4.1.2 Lattice-based signatures

The Falcon and ML-DSA specifications use SHAKE to produce variable-length
hash output [[FalconSpec]; [FIPS204]]. Plutus does not have a SHAKE builtin,
so our prototypes substitute a Blake2b-256-based counter construction that
generates successive output blocks by hashing an input with a counter.
Therefore, our prototypes do not verify standard Falcon or ML-DSA signatures.

| Verifier configuration                           | Memory (% limit) | CPU (% limit) |
| :----------------------------------------------- | ---------------: | ------------: |
| Modified Falcon-512                              |            94-95 |            88 |
| Modified ML-DSA-44, matrix generated on-chain    |              251 |           244 |
| Modified ML-DSA-44, matrix precomputed off-chain |              158 |           138 |

Table: Lattice-based signature verification costs in Plutus.

The Falcon verifier has been heavily optimised, yet still consumes almost
the entire transaction execution budget, leaving little room for the
surrounding vault logic. Both ML-DSA configurations exceed the execution
limits. The precomputed variant requires 32,768 bytes of trusted matrix data
that would need to be published across multiple transactions and
authenticated when accessed through reference inputs. Further optimisation
may reduce ML-DSA's CPU and memory costs.

## 4.2 Builtin support

Builtin support can take two forms: component builtins that accelerate
individual operations within a Plutus verifier, and full
signature-verification builtins that perform the entire verification in
native node code. Component builtins can be reused by future schemes that
rely on the same operations, without waiting for a dedicated verification
builtin for each scheme.

A SHAKE builtin would allow the lattice verifiers to use the hash
constructions defined by the Falcon and ML-DSA specifications [[FalconSpec];
[FIPS204]]. The main benefit of a SHAKE builtin is enabling
standards-conformant verification, but SHAKE support alone would not remove
the cost of processing polynomial coefficients and other verification logic.
Builtins for these operations could reduce the costs within the signature
verification logic in Plutus. Candidate operations for builtins include
decoding packed coefficients and processing coefficient arrays, which
account for much of the execution budget. Polynomial multiplication is
already relatively cheap in our [Falcon](../../../experiments/falcon-plutus/README.md) and [ML-DSA](../../../experiments/mldsa-plutus/README.md) prototypes.

Additional builtin support, through component or full signature-verification
builtins, is most needed for lattice-based schemes, whose measured script
costs are near or above the transaction execution limits. Performing
expensive operations or the complete verifier in native node code could
reduce these costs and leave more budget for application logic. A shared, reviewed verification builtin would reduce the
risk of bugs in separate application implementations. It could also improve
throughput when execution budgets limit the number of transactions per
block. However, signature sizes stay the same, so transaction and block-size
limits continue to constrain throughput.

# 5. Praos: cold keys and operational certificates

In Ouroboros Praos, a stake pool signs block headers with a _hot key_ and uses a _cold key_ to authorise that hot key through an _operational certificate_. The certificate has a maximum lifetime of ~90 days. The cold key is isolated on an air-gapped machine and creates a new certificate before the old one expires. The certificate includes the hot (KES) verification key, a sequence number
and its starting signing period, together with the cold-key signature.
Each block header carries the certificate and the cold verification key,
allowing nodes to check the authorisation of the block-signing key
[[Shelley]].
The cold key signs infrequently, but the same certificate is repeatedly included in every block signed by its authorised hot key. Signing time is therefore less constraining, while the cold verification key and
certificate signature contribute to every block header's size.

## 5.1 Quantum threats

The cold verification key is an Ed25519 public key included in block headers. A CRQC could use Shor’s algorithm to recover the corresponding signing key [[NIST-PQC]].
The attacker could then issue
operational certificates authorising hot keys under their control,
compromising the pool’s control over which hot keys can sign its block headers.
Keeping the cold signing key offline does not prevent this attack because its verification key is revealed in the pool registration transaction’s key witness and subsequently included in the pool’s block headers.

## 5.2 Candidates, benchmarks and assessment

Stake pool cold keys are critical to block production on Cardano. Each pool’s long-lived cold key is the root of trust for its block-signing keys. The cold key signs an operational certificate about every three months and its signing speed is less important. We consider
SLH-DSA-SHA2-128s, ML-DSA-44 and ML-DSA-87 as standardised, stateless
options for the cold key. Standardisation makes support in hardware wallets and HSMs more likely. SLH-DSA-SHA2-128s is the most conservative choice because its security relies only on cryptographic hash functions. ML-DSA relies on the hardness of structured-lattice problems, and future attacks could reduce its security margin as mentioned in Section 2.1. Following CIRG’s advice to choose the highest security level for lattice-based schemes [[CIRG26]], ML-DSA-87 (category 5) is a safer choice than ML-DSA-44 (category 2).

The table below reuses the native signature measurements from Section 3 on the
i7-1260P laptop. The selected parameter
sets target NIST security categories 1, 2 and 5, respectively
[[FIPS204]; [FIPS205]; [IR8547]].

| Scheme and parameters | Verification key (Byte) | Signature (Byte) | Combined (Byte) | Sign (ms) | Verify (ms) |
| :-------------------- | ----------------------: | ---------------: | --------------: | --------: | ----------: |
| Ed25519 (baseline)    |                      32 |               64 |              96 |    0.0141 |      0.0323 |
| SLH-DSA-SHA2-128s     |                      32 |            7,856 |           7,888 |     184.9 |       0.191 |
| ML-DSA-44             |                   1,312 |            2,420 |           3,732 |    0.1797 |      0.0618 |
| ML-DSA-87             |                   2,592 |            4,627 |           7,219 |    0.3598 |      0.1664 |

Table: Cold-key signature candidates.

The cold key's signing budget must cover the pool's entire
operational lifetime, including certificate issuance and pool-management
transactions. We therefore retain the standardised SLH-DSA parameter set with its highest ($2^{64}$) signing budget.

The combined column sums the cold verification key and the signature on the operational certificate, both of which are included in every block header under the current header structure. Together they occupy 3,732 bytes per header for ML-DSA-44, 7,219 bytes for ML-DSA-87 and 7,888 bytes for SLH-DSA-SHA2-128s.
In the next section, we discuss how changing where operational certificates are stored could reduce this overhead on block headers.

## 5.3 Operational certificate placement

The current block header repeats the operational certificate in
every block [[Shelley]]. This is not a problem with classic schemes because they add very little overhead, e.g., 64-byte signature for Ed25519. However, post-quantum signatures are much larger, as shown in Section 5.2, making the repetition costly and restricting the scheme choices through header-size and network propagation requirements.

A potential optimisation is to include the operational certificate in the header only
when it is first used on chain. Subsequent headers identify the
previously verified certificate, allowing nodes to reuse its hot
verification key without repeated transmission and verification.
Validators need to retain the certificates established by earlier
headers on the chain being validated. A reference is valid only
if the certificate had appeared in an ancestor header. If its earlier
inclusion were on a discarded fork, the pool would need to include the
certificate again. Certificate state must therefore follow
chain rollbacks, and a node synchronising from a snapshot needs the
corresponding certificate state.
This optimisation reduces average header size, although a header
introducing a certificate still carries its full signature. Header
size limits and propagation requirements must take into account
these larger headers.

Another option is to register operational certificates through
transactions and record them in ledger state. Headers then
identify a registered certificate by its hash or sequence number with the pool ID. This moves
the operational certificates completely out of headers.
The problem is that nodes validate headers ahead of block bodies, so
a header cannot depend on a newly registered certificate in a body that
the node has not yet received or processed. Following the current
[header-forecasting rules](https://ouroboros-consensus.cardano.intersectmbo.org/docs/references/glossary/#forecasting), certificate activation must be delayed by at
least the forecast window,
currently 36 hours on mainnet, after its registration is included on-chain.
This delay is manageable for planned hot-key
rotation, but slows emergency replacement after a hot-key compromise.
An option is to include the new certificate in the header only for emergency recovery, at the cost of a larger
maximum header size.

# 6. Praos: block signing with KES

Ouroboros Praos uses a _key-evolving signature_ (KES) scheme for its
hot block-signing key. Blockchain time is divided into KES
periods. At each period boundary, the signing key evolves and obsolete
secret data is erased, while the verification key stays the same.
This provides _forward security_: compromising the current signing key
does not allow an attacker to forge signatures for earlier periods
[[Praos]].

Cardano's current construction, `Sum6KES`, combines Ed25519 verification keys for
64 periods in a binary Merkle tree. The Merkle root serves as the hot verification
key authorised by the operational certificate. A block signature contains
the current period's Ed25519 signature and a Merkle path proof linking its verification key to the root.

## 6.1 Quantum threats and requirements

In the current `Sum6KES` construction, each signature reveals the Ed25519
verification keys for two consecutive periods corresponding to sibling leaves in the KES Merkle tree. For example,
a signature in period 0 exposes the verification keys for periods 0 and 1
([Cardano implementation](https://github.com/IntersectMBO/cardano-base/blob/master/cardano-crypto-class/src/Cardano/Crypto/KES/Sum.hs)).
A CRQC could use Shor's algorithm to recover either signing key and forge
block-header signatures for its corresponding period.
Historical signatures
also expose earlier periods' verification keys, so erasing the signing
keys does not prevent quantum attacks.

The post-quantum signature candidates must support signing multiple block headers within a KES
period. As of 5 November 2026, [Koios](https://www.koios.rest/) shows a total of ~21.54 billion ADA in active stake for epoch 665. The largest listed pool held ~126.75 million ADA in
the same epoch, representing approximately 0.5884% of active stake.
Under mainnet's slot and KES parameters, this gives an
expected workload of ~39 signing requests per 36-hour KES
period, assuming one signature per leader opportunity.
This is an estimated average, not an upper bound. Using the same stake fraction, a binomial model gives at least a 99.99% probability of no more than 64 leader opportunities in a single KES period.

Every block carries a KES signature, so signature size affects header
transmission and storage. Signing and verification affect how long it takes to produce and validate a block. Key evolution updates the signing key for the new period, and any delay could cause a pool to miss a block-production opportunity.

Forward security requires erasing past periods’ signing keys and any secret seeds that can regenerate them, from both memory and persistent storage, including backups. This is the same for both classical and post-quantum KES designs.

## 6.2 Candidate constructions

The Malkin-Micciancio-Miner (MMM) sum composition can turn any signature scheme into a key-evolving scheme [[MMM]]. This allows us to replace the per-period Ed25519 scheme with a post-quantum scheme while keeping the same KES structure. The composition
combines signing keys for multiple periods under one verification key and evolves the
secret state by deriving future keys and erasing obsolete secrets.

We apply two optimisations to the KES constructions.
First, we hash each period's verification key to a 32-byte commitment, so each signature carries one full verification key instead of two. For a signature scheme with verification key $pk$ and signature $sig$, we define the wrapped scheme as $pk' = H(pk)$ and $sig' = (sig, pk)$.
The Merkle authentication paths
carry only the sibling hash at each level. The verifier reconstructs
the root from the period's verification key and the sibling hashes.
We call this construction `HashedCompactSum6`. The modification is simple but still needs security analysis.
Second, caching the KES Merkle tree reduces key-evolution work by avoiding subtree regeneration. The cache does not need to be written to disk and can be rebuilt from the KES state after a restart.

We consider three signing schemes: standardised ML-DSA-44, reduced-budget SLH-DSA tailored to KES signing workloads, and experimental slot-indexed XMSS that assigns a one-time key to each slot within a KES period.

### 6.2.1 ML-DSA-44

ML-DSA-44 [[FIPS204]] is a standardised, stateless signature scheme for signing
multiple headers within a period.
The ML-DSA specification defines deterministic key generation from a 32-byte seed, where the same
seed and parameter set produce the same signing and verification keys
[[FIPS204], Algorithm 6]. This allows the KES construction to regenerate
future period keys from retained seeds instead of storing every expanded
signing key. The KES construction maintains secret state and
erases obsolete keys between periods. ML-DSA-44 has a 1,312-byte verification key which makes direct inclusion of both child keys in the KES authentication path
costly. Our `HashedCompactSum6` optimisation described above
reduces this overhead.

### 6.2.2 Reduced-budget SLH-DSA

Standardised SLH-DSA defines a signing budget of $2^{64}$ requests, with
7,856-byte signatures for SLH-DSA-SHA2-128s [[FIPS205]]. A KES period key has a low expected
number of signing requests (Section 6.1) and a short lifetime. This allows us to use custom SLH-DSA parameters for a reduced signing budget, resulting in smaller signatures. We evaluate
the cc-9, bb-6, bb-18 and aa-1 parameter sets from [[FD24]],
each with a budget of $2^{10}$ signing requests. These variants retain
the SLH-DSA construction but are not standardised parameter sets.

The budget of 1,024 signing requests per period provides substantial
headroom over the estimated average of 39.1 (Section 6.1) for the largest pool.
Signing within a period remains stateless: multiple different headers,
including headers for the same slot, can be signed without tracking which
internal one-time keys have been used. The signer must count every signing
request, including headers that never appear on-chain, and must not exceed
the budget to preserve the target security level.

### 6.2.3 Slot-indexed XMSS

XMSS combines multiple one-time keys under one verification key, which allows signing up to a fixed number of messages. Standard XMSS relies on a persistent counter to allocate these one-time keys. Losing or rolling back the counter causes key reuse, which can lead to signature forgery. Using standard XMSS directly as the signing scheme for a KES period is risky. Chain history cannot reliably reconstruct the counter state because some signed headers might be discarded and never appear on-chain.
We therefore explore a slot-indexed XMSS construction, which maps each slot directly to a one-time key. After a crash or restart, the Cardano slot number is likely to have moved forward because each slot lasts only one second on the current Cardano mainnet. Signing for a later slot uses a fresh one-time key even if the last state update was lost. This reduces the risk of key reuse after recovery from a crash. The construction remains stateful because the signer must record and check the last-signed slot to prevent signing different headers for the same slot. Sharing the same XMSS key across concurrent signers, reusing an obsolete key or restoring an earlier signing state must be prohibited.

Slot-indexed XMSS assigns a one-time key to each slot within the
KES period. The verifier derives the leaf index from the header's slot.
This adapts the synchronised XMSS approach of [[DKKW25]] to Cardano slots. We consider two constructions:

- **Single tree:** a height-17 tree provides $2^{17}$ one-time keys, enough
  for the 129,600 slots in a KES period.
- **Two layers:** a height-10 top tree authenticates height-7 lower trees, and each lower tree covers 128 slots. A lower tree is generated only when the pool
  first signs a header in its slot window.

The single tree gives smaller signatures and faster verification, but
requires computing all its leaves during initial key generation. The two-layer construction reduces this initial work by generating lower trees on demand. Its signature is larger and takes longer to verify because it includes an additional signature authenticating the lower tree's root.

Both constructions use checksum-free Winternitz encoding from SPHINCS+C, searching for a randomiser that gives message digits a fixed sum [[DKKW25]]. We use LeanXMSS’s 16-byte hash outputs and instantiate the hash with truncated SHA-256 [[LeanXMSS]]. Our
deterministic randomiser makes repeated signing of the same header
produce the same signature. These are experimental variants which are not standardised.

Our cached slot-XMSS uses a single-tree for each KES period. It retains the public upper subtrees for future periods and rebuilds lower subtrees when needed for signing. This trades additional signing time for shorter key-evolution time.

## 6.3 Benchmarks and assessment

Our [pq-kes](../../../experiments/pq-kes/README.md) experiment evaluates and compares the full KES signatures, including the period signature, verification key and the Merkle authentication path.
The Ed25519 baseline
uses `Sum6`, while the post-quantum candidates use `HashedCompactSum6`, all over
64 periods. The SLH-DSA rows use a signing budget
of $2^{10}$ requests per period key.

| Period signing scheme                     | KES signature (Byte) |      Sign (ms) | Verify (µs) |
| :---------------------------------------- | -------------------: | -------------: | ----------: |
| Ed25519 / Sum6 (baseline)                 |                  448 |         0.0116 |        24.6 |
| ML-DSA-44                                 |                3,924 |         0.2794 |        86.4 |
| SLH-DSA cc-9                              |                3,296 |           75.2 |        41.1 |
| SLH-DSA bb-6                              |                3,584 |           46.0 |        39.5 |
| SLH-DSA bb-18                             |                3,856 |           33.6 |        64.9 |
| SLH-DSA aa-1                              |                4,272 |            5.5 |        74.2 |
| Slot-XMSS, single tree (height 17)        |                1,192 |            5.4 |         8.0 |
| Cached slot-XMSS, single tree (height 17) |                1,192 | 5.31 / 11.15\* |        8.68 |
| Slot-XMSS, two layers (10 + 7)            |                1,888 |    5.5 / ~12\* |        14.2 |

Table: KES signature sizes and signing and verification times.

\* The first signing time applies when the required lower subtree is already available; the second includes time for building the lower subtree. A pool that signs infrequently will usually sign in a different subtree each time, making 11.15 ms for cached single-tree slot-XMSS and ~12 ms for the two-layer construction more representative.

ML-DSA-44 signs faster than the hash-based candidates. Hashing its
verification keys and compacting the authentication path reduce its KES
signature from 5,364 bytes (using `Sum6`) to 3,924 bytes. Reduced-budget
SLH-DSA parameter sets aa-1, bb-6 and cc-9 provide different tradeoffs between signature size and computation costs. The bb-6 signing time of 46 ms is about 5% of a one-second slot, and it verifies in 39.5 µs. In comparison, cc-9 gives smaller signatures but takes longer
to sign, while aa-1 gives faster signing at the cost of larger signatures.

Key generation builds the KES structure for all 64 periods, while key
evolution advances the signing state to the next period and erases obsolete
secrets. The following table compares key-evolution costs with and without caches for the KES Merkle tree.
The uncached column measures the worst-case transition time for regenerating verification keys for 32 periods when evolving
from period 31 to 32.
Cached slot-XMSS additionally retains future periods' public upper trees
of height 9. Timings are measured with one thread unless marked otherwise.

| Period signing scheme                     |      Key generation | Evolution, uncached | Evolution, cached |
| :---------------------------------------- | ------------------: | ------------------: | ----------------: |
| Ed25519 / Sum6 (baseline)                 |            0.755 ms |            0.390 ms |           11.0 µs |
| ML-DSA-44                                 |              7.2 ms |              3.7 ms |          111.7 µs |
| SLH-DSA cc-9                              |              12.8 s |               6.4 s |          199.4 ms |
| SLH-DSA bb-6                              |               1.6 s |            805.0 ms |           24.9 ms |
| SLH-DSA bb-18                             |            799.8 ms |            402.5 ms |           12.5 ms |
| SLH-DSA aa-1                              |            198.8 ms |            111.2 ms |            3.3 ms |
| Slot-XMSS, single tree (height 17)        | 29.21 s (8 threads) | 14.70 s (8 threads) |             2.5 s |
| Cached slot-XMSS, single tree (height 17) | 28.66 s (8 threads) | 14.23 s (8 threads) |       4.00 µs\*\* |
| Slot-XMSS, two layers (10 + 7)            |              1.38 s |            640.1 ms |           20.3 ms |

Table: KES key-generation and key-evolution times with and without caching.

\*\* Cached slot-XMSS additionally retains about 1.05 MB of nodes from height-9 upper trees and rebuilds height-8 lower subtrees during signing if not available, trading memory and additional signing time for shorter key-evolution time.

ML-DSA-44 has millisecond key-generation and evolution costs even without
caching. For the hash-based candidates, caching avoids substantial work
at period boundaries. The single-tree slot-XMSS construction gives the
smallest signatures (1,192 bytes) and fastest verification,
but initial key generation still computes all 64 × 2^17^ = 8,388,608 leaves.
Retaining public upper trees reduces evolution time from 2.5 s
to 4 µs for cached slot-XMSS, while moving lower-subtree reconstruction to signing. The
two-layer construction reduces initial key-generation work, at the cost
of larger signature size.

These results support ML-DSA-44, reduced-budget SLH-DSA bb-6 and cached
slot-XMSS for further evaluation. Cached slot-XMSS gives smaller
signatures and lower verification costs, but
requires further security analysis of the concrete construction and
reliable protection against signing different headers for the same slot. In addition, its tree size depends on the number of slots per KES period (`slotsPerKESPeriod`), so changes to that parameter may require adjusting the tree height.

# 7. Praos: verifiable random functions

A _verifiable random function_ (VRF) maps an input to a pseudorandom output
using a secret key and produces a publicly verifiable proof [[RFC9381]]. Post-quantum VRF construction remains an open problem and is outside the scope of this report. Below we describe quantum threats to Cardano's current VRF.

In Cardano's Praos protocol, a pool evaluates the
VRF on the epoch nonce (a public seed for leader election) and slot
number, then compares the output against a stake-dependent threshold to
determine its eligibility to produce a block [[Praos]]. The epoch nonce is
derived using VRF outputs and a block hash from earlier epochs, and is
publicly available about two days before the new epoch begins. The pool keeps its eligibility private until
it publishes a block with a VRF proof.
In a _grinding attack_, an adversary chooses which of its blocks to publish
or withhold to influence the value of the epoch nonce and favour its future leader
schedule. Forking can expand these choices by replacing honest blocks with
an adversarial chain. The adversary compares the resulting nonces and
selects a schedule that supports its attacks, such as censorship or
double-spending. These strategies are analysed in
[CPS-0021](https://github.com/cardano-foundation/CIPs/blob/master/CPS-0021/CPD/README.md#2-the-grinding-attack-algorithm).

Cardano's current VRF,
[ECVRF-ED25519-SHA512-Elligator2](https://github.com/IntersectMBO/cardano-base/tree/master/cardano-crypto-praos),
is vulnerable to Shor's algorithm. A CRQC could recover a pool's VRF secret
key from its verification key published in block headers. With the
recovered key, an adversary can calculate the pool's upcoming leader slots
and, for instance, launch targeted denial-of-service (DoS) attacks during those slots,
disrupting block production or propagation and slowing chain growth.
VRF key recovery also strengthens grinding by revealing the affected honest
pools' leader schedules under candidate nonces. The adversary can select
nonces that concentrate its own leader slots where honest competition is
weakest, helping it build competing chains or censor transactions.

# 8. Leios votes and certificates

In the Linear Leios design, Praos blocks serve as _ranking
blocks_ (RBs), while transaction payloads are carried in _endorser blocks_
(EBs). An RB announces an EB by including the EB’s hash in its header. A committee of stake pools retrieves the EB and validates
its transactions before voting. Each vote signs the announcing RB's header
hash. Once votes reach the required stake quorum, a certificate for the EB is formed by aggregating the signatures and recording the signers [[CIP-0164]]. Leios uses Boneh-Lynn-Shacham (BLS) signatures over BLS12-381 to combine
independent votes into a compact aggregate signature. The resulting certificate is about 200 bytes, including the aggregate signature and signer information. The certificate is
carried in the body of the direct successor RB. Nodes rely on the certificate to apply the certified transactions without verifying transaction signatures or executing scripts.

## 8.1 Quantum threats and requirements

BLS voting verification keys are registered on-chain and publicly
available. [[CIP-0164]] proposes including each voting key in the stake pool registration certificate. A CRQC could use Shor's algorithm to recover the corresponding
signing keys and forge votes and certificate. An adversary
controlling an announcing RB producer can announce an EB containing
invalid transactions and forge its certificate. The adversary does not
need to control the successor RB producer. In the
[Leios prototype](https://github.com/IntersectMBO/ouroboros-consensus/blob/2e44d98a843168ba3b189e305820b79943ac7d1e/ouroboros-consensus-diffusion/src/ouroboros-consensus-diffusion/Ouroboros/Consensus/NodeKernel/Forge.hs#L314-L384), an honest
successor producer checks the announcement, elapsed time, downloaded
transaction data and certificate, without validating the transactions. It can therefore include the forged certificate when the minimum certification gap has elapsed and the EB’s transaction data has been downloaded. Once the successor RB is included on-chain, nodes apply the certified transactions without
signature checks or script execution. A forged certificate can therefore enable
unauthorised spending even when the transaction signature schemes remain secure. In ordinary Praos, nodes independently validate transactions and reject blocks containing invalid transactions. Leios relies on the committee certificate for those checks, so certificate forgery can break the transaction validity guarantee that Praos provides.

Post-quantum signature aggregation must meet the following operational requirements for Leios:

- **Non-interactive aggregation.** Pools submit votes independently. A node must
  be able to aggregate them without further interaction with the signers.
- **Vote costs.** Individual signatures must be small enough to propagate and fast enough to generate and verify so that votes can be collected within the voting window.
- **Certificate size.** The aggregate must fit
  within the RB body-size limit, leaving enough room for metadata such as the signer bitmap and encoding overhead.
- **Aggregation and verification time.** CIP-0164's simulation-backed example parameters give a minimum announcement-to-inclusion interval of 14 seconds [[CIP-0164]]. The interval covers EB distribution, validation and vote collection,
  leaving only part of the interval for signature aggregation. Certificate verification
  shares the receiving node's time budget with fetching the RB and EB
  and applying the transactions.

NIST's call for multi-party threshold schemes invites proposals for signature aggregation schemes with sublinear aggregate size [[IR8214C], sec. 11.1].
Submissions for post-quantum signature aggregation to the call are worth following for potential Leios candidates.

## 8.2 Candidate constructions

[[CIP-0164]] proposes rotating BLS voting keys about as often as KES keys.
For this reason, we assume a voting key lasts 96 days (64 KES periods)
and each pool casts
at most one vote per slot. With 129,600 slots per period, that gives at
most 64 × 129,600 = 8,294,400 votes per key.

The trivial approach to form a Leios certificate is to include all individual signatures in the certificate and verify them one by one. Both size and verification time grow linearly with the number
of signers. For example, 1,000 ML-DSA-44 signatures require 1,000 × 2,420 bytes = 2.42 MB, which is significantly larger than the current RB body-size limit of 88 KiB.

### 8.2.1 Hash-based signatures with leanVM

leanVM [[LeanVM]] is a STARK-based prover designed to aggregate hash-based signatures for a post-quantum Ethereum consensus layer.
An aggregator proves that a batch of signatures
verifies and generates a compact proof.
leanVM also supports recursive aggregation, combining proofs for smaller batches into a single proof.
The current implementation supports aggregation of two signature schemes, leanXMSS and leanSPHINCS:

- **leanXMSS** is a synchronised XMSS variant where all signers use the same signing index for a given time step. Each index selects a one-time key that signs at most one message. It uses target-sum Winternitz
  encoding and 16-byte hashes, giving a signature size of 1,208 bytes. The XMSS tree needs to provide enough indices for its lifetime, and the signer must not sign different messages at the same index, including after restarts or across concurrent signers.
- **leanSPHINCS** is a stateless SPHINCS+ variant that uses target-sum
  Winternitz encoding and compressed FORS to reduce signature size to 4,924 bytes, with a lifetime budget of $2^{24}$ signing requests. It avoids
  leanXMSS's one-message-per-step restriction, but all signing requests
  count towards the budget, even if the signatures are discarded.

For Leios, the leanXMSS signing index can map to the announcing RB's slot.
Each pool must sign at most one message per slot under a given key, since
signing different messages at the same index can enable forgery. leanXMSS implementation
uses a height-32 tree with $2^{32}$ leaves, but we only need to activate the 8.29 million signing indices to cover
the voting-key lifetime. For leanSPHINCS, this is simpler because the 8.29 million requests are covered by the $2^{24}$ budget. leanSPHINCS is stateless, so it does not require tracking signing indices, at the cost of larger signatures.

leanVM's proof system claims 128-bit classical and 64-bit quantum
soundness. Its soundness analysis uses proven bounds in the Johnson list-decoding regime.
The security proofs for the signature schemes leanXMSS and leanSPHINCS cover only classical adversaries. Quantum security of the complete aggregation
scheme has not been established [[LeanVM]].

### 8.2.2 Falcon aggregation with LaBRADOR and Aerie

Falcon signature aggregation using LaBRADOR [[AABKT24]] or Aerie [[Aerie]] generates a compact
proof that a batch of signatures is valid for the given verification keys and
messages. Verifiers check this proof instead of checking every signature
individually. Both approaches use lattice-based proof systems, while their Falcon signing is subject to Falcon's sampling, timing and fault
risks described in Section 2.1.

Falcon signatures include a 40-byte salt that randomises the message's
hash target. A fresh salt prevents generating different signatures
for the same hash target under the same key, which is required by Falcon's
security argument (Section 2.1). With individual salts, each signer chooses its own random salt and
the aggregate has to keep all the salts. With a common salt, all signers use
the same salt and the aggregate only keeps one salt. For 1,000 signatures,
the common-salt mode saves 40 × (1,000 − 1) = 39,960 bytes for the final aggregate. When signing with the common salt, the signer must deterministically generate the same signature for the same vote, key and salt. Otherwise, publishing different signatures
for the same hash target breaks Falcon's security argument (Section 2.1).

Leios signature aggregation could use common-salt mode to reduce aggregate size. The common salt could be derived from the announcing RB’s slot, allowing all voters to use the same salt without coordination.

#### LaBRADOR

LaBRADOR is a general-purpose lattice-based proof system with compact
proofs and linear-time verification. Aardal et al. [[AABKT24]] use it to
aggregate Falcon-512 signatures. Our [experiment](../../../experiments/lazer-falcon-aggregation/README.md) evaluates the Falcon aggregation implementation from
IBM's [LaZer library](https://github.com/lazer-crypto/lazer). It uses LaBRADOR to prove Falcon's verification equation
and enforce its combined norm bound, which limits the size of the
signature components. We add the common-salt mode to the aggregation demo to reduce the final aggregate size. The security of this
modification remains unestablished.

LaZer's build requires
AVX-512, restricting which processors can run its prover and verifier.
The Akita audit found a mismatch between IBM's LaBRADOR
implementation and its published security proof. No attack is known,
but the implementation's 128-bit security claim remains unestablished [[Akita]].

Future work could explore folding multiple signature-verification
instances into one accumulated relation and proving it using a compatible
proof system, such as LaBRADOR.

#### Aerie

Aerie is a signature aggregation protocol specifically designed for Falcon. It uses sum-check to reduce
many verification equations to a few polynomial evaluation checks,
together with Akita, a lattice-based scheme for committing to polynomials
and proving their evaluations. This significantly reduces verification time compared
with LaZer. Aerie also checks Falcon's signature encoding constraints,
which LaZer's implementation omits [[Aerie]]. Aerie's implementation supports parallel proving and does not require AVX-512.

Aerie implements both individual-salt and common-salt modes.
The common-salt mode has a conditional security proof that assumes
its fixed-target Falcon signing is unforgeable. The paper does not reduce
this additional assumption to standard lattice assumptions. Aerie's security
proofs cover classical adversaries in the random-oracle model, where
hashes are treated as ideal functions queried classically. They do not
establish security against quantum queries [[Aerie]].

### 8.2.3 Synchronised lattice multisignatures

Non-interactive signature
aggregation schemes in a synchronised model are proposed in [[Squirrel]; [Chipmunk]; [Lemur]; [BCD2026]]. Signers use a shared time step, and only signatures from the same step can be
aggregated. An aggregate combines signatures from a subset of signers
and is verified against their public keys.

The basic idea is that each signer has a one-time or few-time secret for each step, authenticated under one
public key. A signature combines a linear function of that step's secret
with a proof that it belongs to the signer at the specified step.
The linear structure allows signatures to be combined through weighted
sums. The schemes differ in how they authenticate the step secrets:

- **Squirrel, Chipmunk and Lemur** use a Merkle tree over a
  polynomial ring, with a lattice-based hash function. A height-$h$ tree
  authenticates $2^h$ one-time public keys. Each step's secret must be
  used to sign at most one message. Its authentication paths
  dominate aggregate size and grow with the number of supported steps.
  These schemes require all signatures in an aggregate to be for the
  same message and step.
- **BCD2026** replaces the tree with a lattice vector commitment, which
  commits to a sequence of keys and proves which key occupies a given
  position. Its authentication proof size is independent of the number
  of steps, but it requires a one-time trusted setup. It can aggregate
  signatures on different messages within the same step. It also supports
  few-time signing where each signer can sign up to $w$ messages per step, with
  $w$ chosen at key generation. The configurations compared here use
  $w = 1$ [[BCD2026]].

The security analyses of [[Squirrel]; [Chipmunk]; [Lemur]; [BCD2026]] cover classical adversaries in the
random-oracle model. The proofs for Squirrel and Chipmunk use rewinding to
rerun an adversary with different oracle responses. Lemur and
BCD2026 avoid rewinding, but none of these analyses establishes security
against quantum random-oracle queries.

For Leios, each time step can map to the announcing RB's slot. All voters
for that announcement sign the same RB header hash. When using one-time secrets, each pool must prevent signing different messages for the same slot, including after restarts or across concurrent signers. The total number of step secrets must cover the voting
lifetime.

## 8.3 Benchmarks and assessment

We compare aggregation of 1,000 signatures, which is close to the 900-member committee recommended in
[[CIP-0164]] for Leios.

### 8.3.1 Aggregation costs

Our [leanVM](../../../experiments/leanvm-xmss-aggregation/README.md),
[LaZer](../../../experiments/lazer-falcon-aggregation/README.md) and
[Aerie](../../../experiments/aerie-falcon-aggregation/README.md) benchmarks
use an AWS r7i.8xlarge instance with 32 vCPUs and 256 GiB of memory.
Lemur's figures are taken from its paper [[Lemur]]. Peak RAM is the maximum memory usage recorded across the benchmark processes.

| Aggregation scheme      | Signing configuration | Signers | Benchmark platform    | Proof or aggregate | Aggregate / prove (ms) | Verify (ms) |     Peak RAM |
| :---------------------- | :-------------------- | ------: | :-------------------- | -----------------: | ---------------------: | ----------: | -----------: |
| leanVM with leanXMSS    | Max $2^{32}$ indices  |   1,000 | AWS r7i.8xlarge       |          145.3 KiB |     1,800 (32 threads) |         5.6 |      6.8 GiB |
| leanVM with leanSPHINCS | $2^{24}$ budget       |   1,000 | AWS r7i.8xlarge       |          157.6 KiB |     6,550 (32 threads) |         5.2 |     24.1 GiB |
| LaZer with Falcon-512   | Individual salts      |   1,000 | AWS r7i.8xlarge       |         152.06 KiB |                  6,510 |       2,900 |  2,542.6 MiB |
| LaZer with Falcon-512   | Common salt           |   1,000 | AWS r7i.8xlarge       |         113.04 KiB |                  6,510 |       2,900 |  2,542.5 MiB |
| Aerie with Falcon-512   | Individual salts      |   1,000 | AWS r7i.8xlarge       |         100.88 KiB |     279.7 (16 threads) |         9.4 |    221.4 MiB |
| Aerie with Falcon-512   | Common salt           |   1,000 | AWS r7i.8xlarge       |          61.88 KiB |     277.9 (16 threads) |         9.4 |    214.6 MiB |
| Lemur [[Lemur]]         | $2^{20}$ steps        |   1,024 | AMD Ryzen AI 9 HX 370 |          185.5 KiB |     1,160 (24 threads) |          15 | Not reported |

Table: Measured and published signature aggregation costs for about 1,000 signers.

leanXMSS and leanSPHINCS first generate two leaf proofs, each covering 500 signatures, and then a final root proof that verifies both leaf proofs. The proving times sum the generation times of all three proofs, each generated using 32 threads. Verification checks the final proof. The leanXMSS configuration
uses Reed-Solomon rates of 1/4 for the leaf proofs and 1/16 for the root.
The leanSPHINCS configuration uses 1/2 and 1/16, respectively. These rates
control the trade-off between proof size and proving cost.

LaZer requires AVX-512 and uses a single thread for proving. Its
verification time includes hashing, public-statement construction and
proof checking. Sizes are estimates of the proof plus salts.

Aerie supports parallel proof generation. Our benchmark uses 16 proving threads, and increasing beyond 16 threads gives little further improvement. The proving
time includes input verification, proof generation and encoding,
while verification includes decoding and public-input processing.

Lemur's configuration targets
128-bit security with $2^{20}$ steps. Its aggregate size is estimated assuming Rice compression, a lossless encoding that uses fewer bits for small coefficients.
Other multisignature schemes give larger
aggregates at 1,024 signers. Squirrel reports 635 KB at a 112-bit security
target with $2^{24}$ steps, and estimated aggregation and verification
times of 1.4 s and 22 ms, respectively,
with parallelisation enabled on an AMD Ryzen 9 5900X [[Squirrel]]. The Lemur paper re-estimates Chipmunk's aggregate size at 237 KB for 128-bit security with $2^{20}$ steps [[Lemur]]. BCD2026 estimates 326-351 KB across two constructions targeting
100-bit security with $2^{24}$ steps. Both use one-message-per-step
parameters and require a one-time trusted setup [[BCD2026]].
The $2^{20}$-step configurations are not enough to
cover the 8.29 million slots in the assumed 96-day voting-key lifetime.

### 8.3.2 Assessment for Leios

Aerie's Falcon aggregation and leanXMSS aggregation with leanVM are leading
lattice-based and hash-based approaches to post-quantum signature aggregation,
respectively.

Aerie's common-salt aggregate of 61.88 KiB is the only one that fits within the existing 88 KiB RB body-size limit, leaving about 26 KiB
for certificate metadata and other RB contents. The individual-salt aggregate is 100.88 KiB, exceeding the limit. Aerie's short proving time
and compact aggregates make it a candidate for further evaluation. However,
it is still a new lattice-based construction, with the fixed-target signing
assumption and gaps in quantum security described in Section 8.2.2.
LaZer's common-salt aggregate exceeds the RB size limit, and its
2.90 s verification time could delay block validation and propagation.

leanVM provides a hash-based aggregation with final-proof verification in ~5 ms. The leanXMSS proof at 1,000 signers is 145.3 KiB, requiring a larger RB
body-size limit and a block-propagation assessment. Each signer must sign at most one distinct message per slot under a given key, including across restarts or concurrent signers. leanSPHINCS
avoids signing-index management at the cost of larger individual votes
and longer proving time. Its 6.55 s proving time delays certificate generation, and the EB may miss its opportunity for inclusion if the certificate is not ready when the successor RB is produced. The 157.6 KiB proof also exceeds the RB body-size limit.

# 9. Conclusions

The choice of post-quantum scheme and parameters depends on each Cardano component’s functional and operational requirements. We analyse post-quantum schemes by assessing their key and signature sizes and computational costs, while considering Cardano components' signing frequency, key lifetime and state-management requirements.

For payment and stake credentials, the main options are the standardised, stateless schemes ML-DSA-44, ML-DSA-87 and SLH-DSA-SHA2-128s. ML-DSA-87 targets NIST category 5 and has a larger
witness than ML-DSA-44, which targets category 2.
Falcon provides the smallest witnesses, but secure wallet implementations
must address its sampling, timing and fault risks. The reduced-budget SLH-DSA variants
B-10, E-2, H-1 and I-2 have smaller signatures than SLH-DSA-SHA2-128s, although
their parameter sets are defined in [[FD24]] and are not standardised. We do not recommend the stateful LMS or XMSS for general-purpose wallets because restoring outdated backups or signing concurrently on different devices can cause one-time-key reuse.

Plutus vaults can protect funds before native post-quantum
credentials are available. Several hash-based verifiers fit within the
current transaction execution limits without new builtins. Their signature sizes
and execution costs make them best suited to cold storage and infrequent
spending. Lattice-based verifiers need additional builtins to reduce transaction costs and leave enough budget for application logic.
A SHAKE builtin would support standards-conformant ML-DSA and Falcon verification.

For Praos cold keys, SLH-DSA-SHA2-128s is the conservative choice.
Supporting ML-DSA-44 and ML-DSA-87 would give Cardano a lattice-based
fallback. The cost of each choice depends on whether operational certificates
continue to appear in every header. Referencing certificates from earlier headers reduces repeated transmission but requires certificate state to follow chain rollbacks. Registering certificates through transactions moves them out of headers, but introduces an activation delay that complicates emergency hot-key replacement.

For Praos KES signatures,
we recommend reduced-budget SLH-DSA variant bb-6, cached
slot-XMSS and ML-DSA-44, using our HashedCompactSum6
construction to reduce signature size and caching to speed up key evolution. Cached
slot-XMSS gives the smallest signatures and fastest verification, but requires
further security analysis and reliable protection against signing different headers
for the same slot. As in Cardano's current KES construction, forward security requires erasing obsolete secrets from memory and persistent storage, including recoverable copies in backups.

For Leios, Aerie’s Falcon aggregation and leanXMSS aggregation with leanVM are leading lattice-based and hash-based approaches to post-quantum signature aggregation, respectively.
Aerie's common-salt aggregate fits within the current RB body-size limit,
but it is a new lattice-based construction that relies on a non-standard signing
assumption. leanXMSS with leanVM needs a larger body-size limit and
enforcement of its one-message-per-slot restriction. Quantum security of
the complete aggregation constructions remains to be established for both Aerie and leanVM. Given current aggregate sizes and computational costs, Leios’s post-quantum migration may require further advances in signature aggregation. The security of Leios certificates is crucial for Cardano transaction validity because forged certificates can
cause nodes to apply invalid transactions.

# References

- **[[AABKT24]]** Marius A. Aardal, Diego F. Aranha, Katharina Boudgoust, Sebastian
  Kolby and Akira Takahashi. _Aggregating Falcon Signatures with LaBRADOR_. Cryptology
  ePrint Archive, Paper 2024/311, 2024.

- **[[Aerie]]** Aerie contributors. _Aerie: Project Documentation and Falcon Protocol
  Specification_. 2026. Commit 49b6c212c209286c536196f53618823ffdf0e899.

- **[[Akita]]** Quang Dao, Omid Bodaghi, Amirhossein Khajehpour, Giuseppe Vitto,
  Mohammadtaghi Badakhshan, Markos Georghiades, Fengrun Liu, Jiapeng Zhang and
  Justin Thaler. _Akita: A High-Performance Lattice-Based Polynomial Commitment
  Scheme_. Cryptology ePrint Archive, Paper 2026/1983, 2026.

- **[[AnthropicLattices26]]** Anthropic. _Four papers on lattices: a Lean 4
  formalization_. November 2026.

- **[[BCD2026]]** Dan Boneh, Binyi Chen and Trisha Datta. _Lattice-Based Synchronous
  Signatures: Efficiently Aggregatable and Thresholdizable_. Cryptology ePrint
  Archive, Paper 2026/2121, 2026.

- **[[BEARZ]]** Sarah McCarthy, James Howe, Neil Smyth, Seamus Brannigan and
  Máire O'Neill. _BEARZ Attack FALCON: Implementation Attacks with Countermeasures
  on the FALCON Signature Scheme_. SECRYPT 2019. Cryptology ePrint Archive,
  Paper 2019/478.

- **[[Chipmunk]]** Nils Fleischhacker, Gottfried Herold, Mark Simkin and Zhenfei
  Zhang. _Chipmunk: Better Synchronized Multi-Signatures from Lattices_. Cryptology
  ePrint Archive, Paper 2023/1820, 2023.

- **[[CIP-0164]]** William Wolff, Brian W. Bush, Sebastian Nagel, Nicolas Frisby, Giorgos
  Panagiotakos, Andre Knispel, Yves Hauser, Simon Gellis and Paul Clark. _CIP-0164:
  Ouroboros Linear Leios - Greater Transaction Throughput_. 2025. Proposed Cardano
  Improvement Proposal; accessed 26 October 2026.

- **[[CIRG26]]** Cryptography Incident Review Group. _Initial Assessment of
  Anthropic’s Findings on Lattice Cryptography_. 30 November 2026.

- **[[DKKW25]]** Justin Drake, Dmitry Khovratovich, Mikhail Kudinov and Benedikt
  Wagner. _Hash-Based Multi-Signatures for Post-Quantum Ethereum_. IACR
  Communications in Cryptology, 2025. Cryptology ePrint Archive, Paper 2025/055.

- **[[FalconFixed]]** Daniel De Almeida Braga, Pierre-Alain Fouque, Bachir Lachguel
  and Thomas Prest. _Toward a Secure Fixed-Point Implementation of the Falcon
  Signature Scheme_. Cryptology ePrint Archive, Paper 2026/1531, 2026.

- **[[FalconSpec]]** Pierre-Alain Fouque, Jeffrey Hoffstein, Paul Kirchner, Vadim
  Lyubashevsky, Thomas Pornin, Thomas Prest, Thomas Ricosset, Gregor Seiler, William
  Whyte and Zhenfei Zhang. _Falcon: Fast-Fourier Lattice-based Compact Signatures over
  NTRU_. 2020. Specification v1.2, 1 October 2020.

- **[[FD24]]** Scott Fluhrer and Quynh Dang. _Smaller SPHINCS+_. Cryptology ePrint
  Archive, Paper 2024/018, 2024. Revision of 16 January 2025.

- **[[FIPS204]]** NIST. _Module-Lattice-Based Digital Signature Standard_. National
  Institute of Standards and Technology, FIPS 204, 2024. DOI:
  [10.6028/NIST.FIPS.204](https://doi.org/10.6028/NIST.FIPS.204).

- **[[FIPS205]]** NIST. _Stateless Hash-Based Digital Signature Standard_. National
  Institute of Standards and Technology, FIPS 205, 2024. DOI:
  [10.6028/NIST.FIPS.205](https://doi.org/10.6028/NIST.FIPS.205).

- **[[FNDSAPlan]]** Ray A. Perlner. _New Plan for FN-DSA_. NIST PQC Forum, 28 September 2026.

- **[[HJO26]]** Jianhua Hou, Haodong Jiang and Tabitha Ogilvie. _Careful with
  the Ring! Concrete Hardness Gaps Between LWE and MLWE_. CRYPTO 2026,
  pp. 462-497. Full version (a): Tabitha Ogilvie, _On the Concrete Hardness
  Gap Between MLWE and LWE_, Cryptology ePrint Archive, Paper 2026/279,
  revision of 4 October 2026.

- **[[IR8214C]]** Luís T. A. N. Brandão and René Peralta. _NIST First Call for
  Multi-Party Threshold Schemes_. NIST IR 8214C, January 2026.

- **[[IR8547]]** Dustin Moody, Ray Perlner, Andrew Regenscheid, Angela Robinson and
  David Cooper. _Transition to Post-Quantum Cryptography Standards_. National Institute
  of Standards and Technology, NIST IR 8547, October 2026. Final; published 27 October 2026. DOI: [10.6028/NIST.IR.8547](https://doi.org/10.6028/NIST.IR.8547).

- **[[LeanVM]]** leanEthereum. _leanVM: Project Documentation_. 2026. Commit
  b95e8945d4f946b127f2624a50b8f90d7e6adf50.

- **[[LeanXMSS]]** leanEthereum. _leanXMSS for Ethereum PQ-Consensus, specification
  draft_.

- **[[Lemur]]** Yini Lin, Muhammed F. Esgin, Amin Sakzad, Ron Steinfeld and
  Markku-Juhani O. Saarinen. _Lemur: Scalable Post-Quantum Synchronized
  Multi-Signatures_. Cryptology ePrint Archive, Paper 2026/1161, 2026.

- **[[MMM]]** Tal Malkin, Daniele Micciancio and Sara Miner. _Composition and
  Efficiency Tradeoffs for Forward-Secure Digital Signatures_. Cryptology
  ePrint Archive, Paper 2001/034, 2001.

- **[[NIST-Additional]]** National Institute of Standards and Technology. _Nine
  Candidates Advance to the Third Round of the Additional Digital Signatures for the PQC
  Standardization Process_. May 2026.

- **[[NIST-PQC]]** NIST. _Post-Quantum Cryptography: Frequently Asked Questions_.
  Accessed 2026-10-26.

- **[[PORS+FP]]** Mehdi Abri and Jonathan Katz. _Shorter Hash-Based Signatures Using
  Forced Pruning_. Cryptology ePrint Archive, Paper 2025/2069, 2025. Revision of 17 June 2026.

- **[[Praos]]** Bernardo David, Peter Gaži, Aggelos Kiayias and Alexander Russell.
  _Ouroboros Praos: An Adaptively-Secure, Semi-Synchronous Proof-of-Stake Protocol_.
  Cryptology ePrint Archive, Paper 2017/573, 2017. Revision of 27 April 2023.

- **[[RFC10073]]** M. Ounsworth, J. Gray, M. Pala, J. Klaußner and S. Fluhrer.
  _Composite Module-Lattice-Based Digital Signature Algorithm (ML-DSA) for Use
  in X.509 Public Key Infrastructure_. Internet Engineering Task Force,
  RFC 10073, November 2026.

- **[[RFC8391]]** A. Huelsing, D. Butin, S. Gazdag, J. Rijneveld and A. Mohaisen. _XMSS:
  eXtended Merkle Signature Scheme_. Internet Research Task Force, RFC 8391, 2018. DOI:
  [10.17487/RFC8391](https://doi.org/10.17487/RFC8391).

- **[[RFC8554]]** D. McGrew, M. Curcio and S. Fluhrer. _Leighton-Micali Hash-Based
  Signatures_. Internet Research Task Force, RFC 8554, 2019. DOI:
  [10.17487/RFC8554](https://doi.org/10.17487/RFC8554).

- **[[RFC9381]]** S. Goldberg, L. Reyzin, D. Papadopoulos and J. Včelák. _Verifiable
  Random Functions (VRFs)_. Internet Research Task Force, RFC 9381, 2023. DOI:
  [10.17487/RFC9381](https://doi.org/10.17487/RFC9381).

- **[[RFC9955]]** N. Bindel, B. Hale, D. Connolly and F. Driscoll. _Hybrid
  Signature Spectrums_. Internet Engineering Task Force, RFC 9955, July 2026.
  DOI: [10.17487/RFC9955](https://doi.org/10.17487/RFC9955).

- **[[Shelley]]** Philipp Kant, Lars Brünjes and Duncan Coutts. _Design Specification
  for Delegation and Incentives in Cardano_. IOHK, SL-D1, version 1.21, 2020. Accessed
  2026-10-26.

- **[[Silithium]]** J. Devevey, M. Roméas and M. Guerreau. _Silithium - A Compact,
  Efficient and Non-separable Hybrid Signature_. Internet-Draft,
  draft-devevey-cfrg-silithium-00, 6 July 2026. Work in progress.

- **[[Smart26]]** ChatGPT, with prompting from Nigel Paul Smart. _Conditional
  Subexponential Attacks on Structured Learning with Errors_. Preprint,
  21 November 2026.

- **[[SP800208]]** David Cooper, Daniel Apon, Quynh Dang, Michael Davidson, Morris
  Dworkin and Carl Miller. _Recommendation for Stateful Hash-Based Signature Schemes_.
  National Institute of Standards and Technology, NIST SP 800-208, 2020. DOI:
  [10.6028/NIST.SP.800-208](https://doi.org/10.6028/NIST.SP.800-208).

- **[[SPHINCS+C]]** Mikhail Kudinov, Andreas Hülsing, Eyal Ronen and Eylon Yogev.
  _SPHINCS+C: Compressing SPHINCS+ With (Almost) No Cost_. Cryptology ePrint Archive,
  Paper 2022/778, 2022.

- **[[Squirrel]]** Nils Fleischhacker, Mark Simkin and Zhenfei Zhang. _Squirrel:
  Efficient Synchronized Multi-Signatures from Lattices_. Cryptology ePrint
  Archive, Paper 2022/694, 2022.

- **[[Squirrels]]** Thomas Espitau, Guilhem Niot, Chao Sun and Mehdi Tibouchi.
  _Squirrels: Square Unstructured Integer Euclidean Lattice Signature_.
  Submission to the NIST call for additional post-quantum signature schemes.

[AABKT24]: https://eprint.iacr.org/2024/311
[Aerie]: https://github.com/a16z/aerie/blob/49b6c212c209286c536196f53618823ffdf0e899/specs/falcon.md
[Akita]: https://eprint.iacr.org/2026/1983
[AnthropicLattices26]: https://github.com/anthropics/formal-math/tree/main/lattices#the-papers
[BCD2026]: https://eprint.iacr.org/2026/2121
[BEARZ]: https://eprint.iacr.org/2019/478
[Chipmunk]: https://eprint.iacr.org/2023/1820
[CIP-0164]: https://cips.cardano.org/cip/CIP-0164
[CIRG26]: https://cirg.org/statements/1/
[DKKW25]: https://eprint.iacr.org/2025/055
[FalconFixed]: https://eprint.iacr.org/2026/1531
[FalconSpec]: https://falcon-sign.info/falcon.pdf
[FD24]: https://eprint.iacr.org/2024/018
[FIPS204]: https://csrc.nist.gov/pubs/fips/204/final
[FIPS205]: https://csrc.nist.gov/pubs/fips/205/final
[FNDSAPlan]: https://groups.google.com/a/list.nist.gov/g/pqc-forum/c/7z-y5qp-W2Y/m/a11CmUsuBQAJ
[HJO26]: https://eprint.iacr.org/2026/279
[IR8214C]: https://csrc.nist.gov/pubs/ir/8214/c/final
[IR8547]: https://csrc.nist.gov/pubs/ir/8547/final
[LeanVM]: https://github.com/leanEthereum/leanVM/blob/b95e8945d4f946b127f2624a50b8f90d7e6adf50/README.md
[LeanXMSS]: https://github.com/leanEthereum/leanVM/tree/main/doc/lean_xmss
[Lemur]: https://eprint.iacr.org/2026/1161
[MMM]: https://eprint.iacr.org/2001/034
[NIST-Additional]: https://csrc.nist.gov/news/2026/nist-advances-9-candidates-to-the-3rd-round-of-pqc
[NIST-PQC]: https://csrc.nist.gov/projects/post-quantum-cryptography/faqs
[PORS+FP]: https://eprint.iacr.org/2025/2069
[Praos]: https://eprint.iacr.org/2017/573
[RFC10073]: https://www.rfc-editor.org/rfc/rfc10073.html
[RFC8391]: https://www.rfc-editor.org/rfc/rfc8391.html
[RFC8554]: https://www.rfc-editor.org/rfc/rfc8554.html
[RFC9381]: https://www.rfc-editor.org/rfc/rfc9381.html
[RFC9955]: https://www.rfc-editor.org/rfc/rfc9955.html
[Shelley]: https://github.com/IntersectMBO/cardano-ledger/blob/ae2c8912b204d11e102faeb617b6faa6a8c9f934/eras/shelley/design-spec/shelley-delegation.tex
[Silithium]: https://www.ietf.org/archive/id/draft-devevey-cfrg-silithium-00.html
[Smart26]: https://nigelsmart.github.io/Sub-Exp-LWE/main.pdf
[SP800208]: https://csrc.nist.gov/pubs/sp/800/208/final
[SPHINCS+C]: https://eprint.iacr.org/2022/778
[Squirrel]: https://eprint.iacr.org/2022/694
[Squirrels]: https://www.squirrels-pqc.org/
