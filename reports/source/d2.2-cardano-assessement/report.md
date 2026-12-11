---
title: Assessing the performance impact of post-quantum cryptography on Cardano
organization: IOG ARC
subtitle: Integration and performance evaluation · Technical report
lang: en-GB
---

# Abstract {.unnumbered}

Preparing Cardano for post-quantum (PQ) cryptography requires understanding
how larger cryptographic data and different computation costs affect the
protocol. This report summarizes different experiments on how PQ
primitives could affect Cardano's core components. The aim is to identify migration bottlenecks early, guide further research and inform Cardano's post-quantum roadmap.

The experiments examine storage growth, transaction capacity, cryptographic operation costs and block diffusion. One of the central concerns is whether blocks carrying larger PQ signatures and proofs can still propagate within the protocol's time budget. Across the different measurements, the estimated additional delay to reach most nodes ranged from about 6.6 to 15.1 ms per kB of block data. The experiments suggest that PQ key-evolving signatures (KES) and cold-key signatures could be accommodated with relatively little additional delay, while a PQ verifiable random function (VRF) for leader selection remains an open question.

Transaction signatures pose a greater challenge: for the recent historical
transaction mix, PQ witnesses of 2–3.5 kB would leave roughly 20–30% of the
original transaction capacity under existing block limits. For the 3.5 kB
case, preserving the original capacity would require block bodies of roughly 460 kB, increasing storage
requirements and block diffusion times. 

These findings are preliminary and require further testing under mainnet conditions. The evaluation
covers basic Praos, with protocol extensions such as Leios left for separate studies.

# Introduction {#introduction}

Cardano uses public-key cryptography to authorize transactions and secure
block production. The elliptic curve schemes used for these purposes rely
on mathematical problems that a sufficiently powerful quantum computer
could solve using Shor's algorithm, allowing an attacker to recover
private keys from public keys, putting both user funds and consensus at
risk. CPS-0030 describes these exposures and the need to prepare a
transition to post-quantum (PQ) cryptography [@cps-0030]. Such a transition
requires changes across the protocol and its implementations, with time
for testing and coordination across the ecosystem.

The performance costs of those changes need to be understood early.
Post-quantum signature schemes generally require more bytes for a public
key and signature than the schemes Cardano uses today. These bytes must
be carried in transactions or block headers, transmitted between nodes
and stored as part of the chain. Larger transactions leave room for fewer
transactions in a block, while larger blocks take more time to transmit.
Changes in verification cost also affect the work nodes must perform.
Early measurements can reveal the bottlenecks that shape migration
choices, research priorities and realistic timelines.

The cost of an individual cryptographic primitive is only part of this assessment, since its effect on Cardano depends on where and how frequently it is used. For example, a block signature appears once per block, while 
transaction signatures accumulate with the transactions included in it. 
These differences make it necessary to evaluate candidate
replacements in the context of the protocol.

This report brings together experiments assessing how post-quantum primitives could affect Cardano's storage growth, transaction throughput and block diffusion time. We combine mainnet observations with controlled experiments to understand these effects under different conditions.
Historical mainnet block and transaction data help us understand transaction structure and estimate how larger signatures would affect storage growth and transaction capacity [@chain-growth]. Mainnet block diffusion timings show how propagation varies with block size, helping us assess the potential effect of larger blocks [@mainnet-propagation].
Controlled network simulations allow us to vary header and body sizes across different topologies and measure the effect on diffusion time [@praos-simulation]. Finally, a test network of modified Cardano nodes lets us evaluate PQ signatures and their performance impact in the actual node software [@pq-devnet]. 
Together, these experiments cover storage and capacity as well as the time taken for blocks to reach and
be accepted by other nodes.

At this stage, the main goal is to understand which parts of Cardano are most affected
and the scale of the difficulties involved. Benchmarks of additional PQ primitives can follow as the design develops.
The findings provide an engineering basis for Cardano's migration strategy
and future Cardano Improvement Proposals.

The report concentrates on the core consensus and ledger components
involved in Praos block production and transaction authorization. The
broader Cardano infrastructure, including supporting services and
application-specific cryptography, is outside the present evaluation.

## Summary of findings {#combined-findings}

The experiments point to larger transaction signatures and public keys as the main performance constraint among the PQ replacements examined in our explorations. Verification can remain comparable
to Cardano's current Ed25519 scheme, while larger signatures increase storage requirements and
reduce the number of transactions that fit in a block under the existing size limits.

The effect varies substantially across the different block components. Recall that a block's header
carries the evidence needed to authenticate its producer, while its body
contains the transactions. The header uses a key-evolving signature (KES)
to sign the block, an operational certificate (OpCert) signed by the pool's
cold key to authorize that signing key, and a verifiable random function
(VRF) proof to establish eligibility to produce the block. The table below
summarizes what the measurements imply for each replacement. [Section
2](#components) explains these components and their constraints in more detail.

<!-- table: tbl-combined-components -->

| **Component** | **Main performance implication** | **Conditions and open questions** |
|:--|:--|:--|
| KES signature | Adds a few kB to every block, with relatively little additional diffusion delay for the tested replacements. | Larger headers require a higher size limit. |
| Cold-key signature and public key | Avoiding OpCert repetition in every header can remove most of the storage and transmission overhead. | Requires changes to OpCert handling. New OpCerts still need to be carried in full in the headers that introduce them. |
| VRF | Larger proofs could account for much of the header's storage and diffusion cost. | Only size effects were explored. No specific PQ VRF construction was evaluated. |
| Transaction witnesses | Put the greatest pressure on the system and substantially increase storage demand. | The effect depends on witness size, signatures per transaction and the remaining transaction data. |

Table: Performance implications by cryptographic component, based on the storage projections, simulations and devnet [@chain-growth; @praos-simulation; @pq-devnet].

For the transaction structure observed in the recent mainnet sample,
PQ transaction witnesses of 2–3.5 kB would reduce basic Praos transaction capacity by
roughly three to five times under the existing block body limit. 
The reduction depends mainly on the witness size of the
chosen PQ scheme. With 3.5 kB witnesses, only about 20% of the original
capacity would remain [@tx-witness-growth].

Recovering that capacity through larger blocks would increase storage requirements and block diffusion times. 
For the recent transaction mix, preserving the
original capacity with 3.5 kB witnesses would require bodies of roughly
460 kB [@tx-witness-growth]. The network diffusion experiments showed about 6–15 ms of added delay per kB for block bodies up to 90 kB, with historical mainnet observations giving an estimate of 7.3 ms per kB [@mainnet-propagation; @praos-simulation; @pq-devnet]. This agreement helps
establish the scale of the cost, although the experiments use different methods and network conditions, as described in [Sections 5](#block-diffusion) and [6](#pq-devnet). Additional simulations and devnet runs with larger block bodies (up to 460 kB) showed that
the added delay per kB decreased as bodies grew. Detailed results are
available in the experiment reports [@praos-simulation; @pq-devnet].

The results suggest there may be room to increase block size, although further testing is needed to assess whether larger bodies would consistently meet Cardano's five-second propagation target under the current Praos parameters (see [Section 2.3](#component-constraints)).

Larger block bodies can also slow header propagation. In the
`cardano-node` implementation, a relay waits for the
full block before forwarding its header, so larger bodies can delay header propagation as well as block adoption
[@consensus-block-relaying; @pq-devnet]. Evaluating a PQ header with empty
bodies therefore gives only part of the picture. As long as header forwarding depends on receiving the full block, larger bodies may have a greater effect on propagation than modest increases in header size.

These findings help distinguish the remaining research priorities. The
measured KES replacements and operational certificate reuse provide a basis for
further consensus integration, while the PQ VRF remains an unresolved
part of its performance assessment. For transaction authorization,
selecting a PQ scheme with smaller public keys and signatures plays a
substantial role in limiting the loss of transaction capacity. 

Upgrading transaction signatures has different performance costs from upgrading the cryptography used by block producers.
Decisions about when to require that migration also depend on security
and ecosystem readiness, which these benchmarks do not assess.

Note that this evaluation covers only the basic Praos protocol. Protocol extensions
such as Leios, and how they could affect the costs of a PQ transition,
remain to be explored in separate studies.

# Cardano components and constraints {#components}

We begin by briefly reviewing how Cardano operates. More details can be
found in *Mastering Cardano* [@mastering-cardano].

A block consists of a header and a body. The header contains the evidence
needed to authenticate its producer and establish eligibility to produce
the block. The body carries the transactions. This division places
cryptographic data in two different budgets: the overhead attached to
every block and the space consumed by its transactions.

## Consensus and block headers {#consensus-components}

In Ouroboros Praos [@ouroboros-praos], a block header carries three main
cryptographic components: a key-evolving signature (KES), an operational
certificate (OpCert) signed by the pool's cold key, and a verifiable random
function (VRF) proof. They authenticate the header, authorize the KES
signing key and establish the producer's eligibility to create the block,
respectively.

![Cryptographic components of a Praos block.](figures/block-structure.svg){#fig-block-structure width=80%}

The block producer signs the header using the KES scheme. Its secret signing
key evolves through successive periods, with
old key material erased. This provides forward security: compromising
the current key should not allow an attacker to forge signatures for
earlier periods. A PQ replacement therefore needs to preserve key
evolution as well as resist quantum attacks [@cps-0030]. Its signature
is carried in every block, and receiving nodes must verify it as part
of checking the header. Key generation and evolution also impose costs
on the block producer.

An operational certificate links the pool's block-signing key to its
long-term registered identity. The pool's cold key signs this certificate, while
the hash of its public key defines the pool identifier. A certificate
authorizes a KES key for up to 93 days, or roughly three months
[@cip-0009], so pools must replace it before that period expires. During its use, the same
certificate is included in every block header, together with the cold
public key needed to verify it. This repetition matters
for PQ migration: a larger cold-key signature would substantially increase
the certificate's size, adding bytes to every header even though the
certificate itself changes infrequently.

Finally, each stake pool uses the VRF to determine whether it is eligible to
produce a block in a given
slot. The pool performs this check privately and, when it produces a block,
includes a proof in the header so that other nodes can verify its
eligibility. VRF outputs also contribute to the randomness used for
future leader selection. A replacement must preserve these
capabilities while keeping proof size and verification time
within the network's propagation constraints.

## Ledger and transaction witnesses {#ledger-components}

The ledger checks that each transaction has the authorization required
for its actions. For an action authorized by a key, the transaction
includes a witness containing a public key and a signature. Depending
on the transaction, several signing keys may be required. On the other hand, a witness can
authorize multiple inputs controlled by the same key, so the number of
signatures does not simply follow the number of inputs.

An ordinary Ed25519 key witness contains a 32-byte public key and a
64-byte signature. Replacing it with a larger PQ witness increases the transaction size. 
The effect therefore depends on both the replacement size
and the transaction's structure. A transaction containing several
signatures faces a different size increase from one containing a single
signature alongside a large script.

Witnesses contribute to both the transaction-size limit and the space
available in the block body. Their signatures also require verification
by nodes processing the transactions. These constraints affect how many
transactions can be included and processed. 

## Size and propagation constraints {#component-constraints}

Cardano limits how much data a block can contain so that blocks can be diffused within the time required by the protocol. 
Under the current Praos parameters, slots last one second and blocks are produced roughly once
every 20 slots on average [@cip-0009]. Praos security assumes a bounded
delay in block propagation. The networking design specifies a minimum
threshold of reaching more than 95% of well-connected core nodes in at
most five seconds, even when blocks are full [@shelley-network-spec, sec. 8.1]. The average
20-second block interval does not give each block 20 seconds to propagate:
blocks can be produced in consecutive slots.

This propagation budget constrains the choice of block-size limits.
Larger blocks take longer to transmit, and nodes also need time to verify
them before building on them. Increases in block size must therefore be
assessed against the maximum propagation delay allowed by the protocol [@shelley-network-spec].

The current mainnet size limits provide separate budgets for the header and body,
as well as a limit on each individual transaction [@mainnet-size-limits]:

<!-- table: tbl-size-limits -->

| **Component** | **Maximum size** |
|:--|--:|
| Block header | 1,100 bytes |
| Individual transaction | 16,384 bytes |
| Block body | 90,112 bytes |

Table: Mainnet size limits.

These limits include the cryptographic data carried in each component. Larger header signatures and proofs may require a higher header limit, adding to the block’s propagation cost. Larger transaction witnesses leave room for fewer transactions in the block body and may cause individual transactions to exceed the transaction-size limit.

A post-quantum transition must work within these constraints. Keeping the
existing size limits leaves less room for transactions when signatures
and proofs grow. Raising the limits can recover that capacity, but only
if the larger blocks can still propagate in time. If they cannot,
accommodating them would require improvements to diffusion or changes to
basic Praos parameters, such as the block production rate. Measuring both
size growth and diffusion time helps establish how much room there is
for these changes.

# Overview of experiments {#evaluation}

The experiments examine how replacing cryptographic components affects
Cardano's storage requirements, transaction capacity and block diffusion.
We consider changes to headers and transaction witnesses separately:
larger headers add overhead to every block, while larger witnesses add
overhead to each transaction. The aim is to establish the scale of these effects and identify
where a transition would put the most pressure on the protocol.

For storage growth, we use the transaction structures and volumes observed
in historical mainnet data to estimate how much faster the blockchain
would grow with larger signatures and proofs. For transaction capacity,
we examine how many transactions would still fit within the
existing limits, and how much additional block space would be needed to
retain that capacity. For diffusion, we examine how
larger headers and bodies affect the time taken for blocks to reach
other nodes and, where measured, to be validated and adopted.

The report brings together four experiments, summarized below. [Section
4](#chain-growth) examines storage and capacity, [Section
5](#block-diffusion) brings together mainnet observations and network
simulations, and [Section 6](#pq-devnet) presents the devnet measurements.
Each section describes the methods, findings and limitations in detail.

<!-- table: tbl-experiments -->

| **Experiment** | **Method and focus** |
|:--|:--|
| Storage growth and transaction capacity [@chain-growth] | Use historical mainnet data to estimate storage growth and transaction capacity with larger cryptographic fields. |
| Mainnet block propagation [@mainnet-propagation] | Analyze historical block timings to examine how adoption time varies with block body size. |
| Network diffusion simulations [@praos-simulation] | Vary header and body sizes independently to measure diffusion time across different network topologies. |
| Post-quantum Cardano devnet [@pq-devnet] | Run modified Cardano nodes with PQ signatures to evaluate their integration and performance under controlled workloads. |

Table: Experiments included in the evaluation.

# Storage growth and transaction capacity {#chain-growth}

This experiment estimates how larger cryptographic fields would change
Cardano's storage growth and the number of transactions that fit within
its size limits. We first measure the structure and volume of historical
mainnet traffic, then replace selected fields with candidate PQ sizes
while keeping the remaining data unchanged [@chain-growth]. This lets us
examine the effect of each component without assuming a final choice of
cryptographic schemes.

Further details on the methods and results are available in the
[experiment documentation](https://github.com/input-output-hk/cardano-pq-explorations/tree/main/experiments/chain-growth) [@chain-growth].
The accompanying [interactive calculator](https://input-output-hk.github.io/cardano-pq-explorations/) [@growth-calculator]
allows readers to explore different PQ component sizes, Cardano size
limits and historical traffic scenarios.

## Historical traffic and baseline {#storage-baseline}

The analysis uses a listing of 2.66 million blocks from January 2025 to
September 2026, together with a sample of 1.18 million transactions from
96,200 blocks spanning July 2020 to September 2026. Blocks were sampled
across each epoch, including empty blocks, and weighted to account for
their sampling probabilities [@tx-witness-growth].

The table below compares traffic in the last 90 days of the block listing with a scenario in which every block body is
full [@chain-growth].

<!-- table: tbl-traffic-baseline -->

| **Measure** | **Observed traffic** | **Full-block scenario** |
|:--|--:|--:|
| Blocks per day | 4,250 | 4,320 |
| Mean block body size | 6.2 kB | 90.1 kB |
| Empty blocks | 14% | 0% |
| Transactions per day | 22,600 | ~334,000 |
| Annual body storage growth | 9.6 GB | 142 GB |
| Annual header storage growth | 1.4 GB | 1.4 GB |

Table: Observed traffic and the full-block scenario.

The full-block scenario uses the protocol's expected block rate and the
90,112-byte body limit. Its transaction count assumes the observed mean
transaction size. It illustrates the space
available under the current protocol limits, rather
than forecasting demand or measured throughput. Observed traffic used
only about 7% of that body space. The same limits are applied to earlier
traffic to compare its demands on a common basis.

The following table compares the full transaction sample from epochs
208 to 655 (July 2020 to September 2026) with its recent subset, epochs
634 to 655 (the 110 days ending on 16 September 2026)
[@tx-witness-growth]. Full-period transaction-type shares are calculated
from the survey data.

<!-- table: tbl-transaction-composition -->

| **Transaction characteristic** | **Full period** | **Recent sample** |
|:--|--:|--:|
| Mean transaction size | 1,798 bytes | 1,164 bytes |
| Mean signatures per transaction | 1.77 | 1.41 |
| Key witnesses' share of transaction bytes | 10.5% | 12.7% |
| Transactions without scripts | 70.5% | 66.1% |
| Transactions with native scripts only | 5.1% | 1.4% |
| Plutus transactions | 24.3% | 32.5% |

Table: Transaction composition across the full and recent samples.

The full-period figures provide historical context, while the recent
sample is the baseline for the PQ size projections below.

Both the signature count and byte share include legacy witnesses used to
spend from Byron addresses. Signatures verified inside Plutus scripts
were estimated separately at around 1% of the signature count and are excluded from the table and PQ size projections
[@tx-witness-growth].

The differences between transaction types matter when
projecting PQ costs. A larger witness adds the same number of bytes to a
small payment as to a transaction carrying substantial script data, but
increases the payment's size by a greater proportion.

## Header growth with PQ primitives {#storage-headers}

The header is the sum of four parts: the KES signature, the VRF data,
the operational certificate with its cold public key, and the remaining
header fields. The table below shows their approximate sizes and the
replacement sizes considered in the study [@chain-growth].

<!-- table: tbl-header-components -->

| **Component** | **Existing size** | **PQ size considered** |
|:--|--:|:--|
| KES signature | 448 bytes | ~2.8 kB for a hash-based candidate or 3.9 kB for a lattice-based candidate |
| VRF public key, output and proof | 176 bytes | 5–20 kB, explored as a range |
| Operational certificate and cold public key | ~145 bytes | ~3.7–7.9 kB for the cold public key and signature alone |
| Remaining header fields | ~120 bytes | Unchanged |

Table: Header components and candidate PQ sizes.

The KES sizes come from measured prototypes. No specific PQ VRF has been considered yet,
we explore a range of sizes to assess the impact of a future construction. The operational certificate cost depends on whether it is repeated in every header or carried only when it changes (this is discussed in the next
subsection).

The following projections show how these choices affect total header size
and annual storage growth [@header-growth]. These estimates exclude the PQ cold-key signature and public key, assuming they are carried only in the occasional headers that introduce or replace an operational certificate.

<!-- table: tbl-header-growth -->

| **Header configuration** | **Size** | **Increase** | **Share of a full body** | **Storage per year** |
|:--|--:|--:|--:|--:|
| Existing header | 870 bytes | 1.0× | 1.0% | 1.4 GB |
| Hash-based KES, existing VRF size | 3.2 kB | 3.7× | 3.5% | 5.0 GB |
| Lattice-based KES, existing VRF size | 4.4 kB | 5.0× | 4.8% | 6.9 GB |
| Hash-based KES, 10 kB VRF budget | 13.0 kB | 15× | 14.4% | 20.5 GB |
| Hash-based KES, 20 kB VRF budget | 23.0 kB | 26× | 25.5% | 36.3 GB |

Table: Header size and annual storage projections.

The body comparison uses the 90,112-byte limit. Headers have a separate
size limit, so these percentages describe their relative size rather than
space taken away from transactions. All the candidate headers exceed the
existing 1,100-byte header limit.

Each additional kB in a header adds about 1.6 GB per year at the expected
block rate, even when blocks contain no transactions. Replacing KES alone
raises annual header storage from about 1.4 GB to 5–7 GB in these examples.

The VRF size can have a larger effect. Each additional 5 kB adds roughly
8 GB per year. With a 10 kB VRF budget, headers alone would add about
20.5 GB annually, more than twice the body storage growth observed in the
recent traffic window.

## Avoiding repeated operational certificates {#storage-certificates}

An operational certificate authorizes a pool's KES key to sign block
headers. It is included in every header, even though the same certificate
is usually reused for many blocks. With the current Ed25519 scheme, this
repetition adds relatively few bytes. A larger PQ cold-key signature and
public key would make it substantially more costly.

The historical analysis found a median interval of 84 days between a
pool's observed certificate counter changes. Across all pools,
approximately 0.38% of headers followed a certificate change, or about
one in 260 [@opcert-rotations].

If a certificate and its cold public key were carried only when first
introduced or replaced, their contribution to storage would fall by more
than 99%. The table below compares annual storage costs at the observed
change rate, using the current scheme and two PQ examples: lattice-based
ML-DSA-44 and hash-based SLH-DSA-128s [@chain-growth].

<!-- table: tbl-certificate-storage -->

| **Cold-key scheme** | **Approximate size** | **In every header, per year** | **Only on change, per year** |
|:--|--:|--:|--:|
| Ed25519 | 140 bytes | 0.2 GB | 0.8 MB |
| ML-DSA-44 | 3.7 kB | 5.8 GB | 22 MB |
| SLH-DSA-128s | 7.9 kB | 12.3 GB | 47 MB |

Table: Annual storage costs of repeated and reused certificates.

The Ed25519 size includes the certificate and cold public key. The PQ
sizes approximate the cold public key and signature, which dominate the
certificate's size. Even with the larger hash-based example, carrying
them only on change keeps their annual storage cost below 50 MB.

This saving requires nodes to retain authenticated certificate information
for subsequent headers. The [devnet experiment](#pq-devnet) examines that integration.
The occasional header introducing a certificate would still carry its
full size. Its propagation and validation behaviour needs separate review, including whether an adversary could exploit the additional diffusion delay of blocks carrying these larger headers.

## Transaction size and capacity with PQ witnesses {#storage-witnesses}

For transactions, the study replaces each 96-byte public-key-and-signature
pair with a larger payload, retaining the transaction's other fields.
With a 3.5 kB replacement, each witness adds 3,404 bytes. The size is an
illustrative scenario, with other choices shown below
[@tx-witness-growth].

We applied the replacement to the recent transaction sample from
May–September 2026, which contained an average of 1.41 signature witnesses
per transaction. Under this replacement, its mean transaction size grows
from 1,164 to 5,947 bytes, about 5.1 times its original size. The annualized transaction data grows from 9.9 to 50.6 GB. About 2% of transactions exceed the individual size limit, and the transactions in 8% of sampled
blocks no longer fit together within the body limit.

With larger witnesses, the recent traffic would use about 36% of the available block body space, compared with 7% originally. Although there is enough space overall, some transactions would exceed the individual size limit, and temporary peaks in demand could leave transactions waiting for space in later blocks. Applying the
same replacement to the busier 2021–2022 and 2022–2024 periods gives byte
demand of about 2.2 and 1.4 times the available body space, respectively
[@tx-witness-growth]. 

Using the original and projected mean sizes, we then estimate the fraction
of transaction capacity retained in full blocks as:

$$
\text{Capacity retained} \approx
\frac{\text{Mean original transaction size}}
     {\text{Mean transaction size with PQ witnesses}}.
$$

This assumes the same transaction mix, block body limit and block
production rate. Note that this size-based estimate does not simulate how transactions would be packed into blocks, which could affect the capacity achieved in practice. With 3.5 kB witnesses, the estimate is
$1{,}164 / 5{,}947 \approx 20\%$. Keeping the same transaction count
per full block would require a body of roughly 460 kB. At full utilization and the same block production rate, annual storage growth from block bodies would rise from about 142 GB to 725 GB, excluding headers. Whether such blocks could meet
the propagation budget requires separate evaluation.

The following table shows capacity estimates for different witness sizes
using the same approach.

<!-- table: tbl-witness-capacity -->

| **Key and signature payload per witness** | **Capacity retained** | **Transactions exceeding 16,384 bytes** |
|:--|--:|--:|
| 1 kB | 48% | 0.6% |
| 2 kB | 30% | 1.1% |
| 3.5 kB | 20% | 1.9% |
| 5 kB | 15% | 3.5% |
| 8 kB | 9.5% | 16.5% |

Table: Transaction capacity with larger witnesses.

These estimates depend on the transaction mix. With 3.5 kB witnesses, transactions without scripts would retain only about 12% of their original capacity, compared with 35% for Plutus transactions. In the recent sample, transactions without scripts were smaller and carried more signatures on average, so larger witnesses increased their size proportionally more [@tx-witness-growth].

## Limitations {#storage-implications}

These projections focus on size increases, which appear to be a major constraint on transaction capacity. They preserve historical transaction structures and do not attempt to model the migration in full. Actual sustainable
throughput therefore requires measurements in node software, alongside
the diffusion measurements discussed in the following sections.

The accompanying interactive storage-growth calculator allows these
assumptions to be explored with different component sizes and historical
traffic scenarios [@growth-calculator]. It provides a way to compare
possible designs before selecting concrete implementations.

# Block diffusion {#block-diffusion}

Mainnet observations and controlled network simulations help estimate the diffusion cost of additional data and assess how larger headers could affect block propagation. We first
examine observed propagation times, then use simulations to vary header
and body sizes independently across different network configurations.

## Mainnet observations {#mainnet-propagation}

Larger PQ signatures would increase the amount of data transmitted between
nodes. To understand how this could affect propagation, we examine how
blocks of different sizes have propagated on mainnet. These observations help estimate how much each additional kB adds to block diffusion time under real network conditions, which are difficult to reproduce fully in simulations [@mainnet-propagation]. We can then extrapolate this relationship to assess how larger headers and blocks might propagate.

### Measurements and results {#mainnet-method}

The study combines block adoption timings from [PoolTool](https://pooltool.io)
with block body sizes from [Koios](https://api.koios.rest). Each timing records
the interval from the start of the block's slot until a reporting relay
adopted it. It therefore includes block production and validation as well
as transmission, and does not measure header arrival separately.

The main sample covers 400,000 blocks from epochs 634 to 653, spanning approximately 90 days (June–Sept 2026). Blocks were grouped into eight body-size
ranges, with 750 selected randomly from each range. There were about 180 reporters per
block [@mainnet-propagation]. Note that sampling equally across size ranges allows
large and small blocks to be compared, but does not reproduce their
relative frequency in mainnet traffic.

For each block, we calculate the time by which 50% and 95% of its reporting
relays had adopted it, denoted p50 and p95. The chart below shows the median
of these per-block values within each size range. 

![Mainnet adoption times by block body size, June–September 2026. Points show the median per-block p50 and p95. The sample contains 5,259 blocks [@mainnet-propagation].](figures/mainnet-adoption.svg){#fig-mainnet-adoption width=100%}

Blocks near the current body-size limit took about half a second longer
than empty blocks to reach 95% of their reporting relays. Although the
median p95 remained below one second in every size range, individual
blocks often took longer. In the 40–64 kB and 64–90 kB ranges, respectively,
34% and 44% of blocks had a p95 above one second.

Each additional kB of body size was associated with about 3.8 ms more delay at p50 and ~7.3 ms at p95. The same trend appeared across all 20 epochs examined, with p95 estimates ranging from 6.1 to 10.6 ms per kB
[@mainnet-propagation]. These estimates summarize the sampled blocks, though individual adoption times may vary substantially. Note also that the reporting relays may not represent the wider network.

### Implications and limitations {#mainnet-implications}

Across approximately 930,000 timing records in the main sample, 99.7% were
within three seconds of slot start and 99.9% within five seconds
[@mainnet-propagation]. These observations suggest that somewhat larger
blocks could still propagate within the five-second target under similar
network conditions. However, PoolTool
reporters are self-selected relays and the measurements are not
stake-weighted. Their coverage might differ from the well-connected core nodes
specified in the networking design [@shelley-network-spec (sec. 8.1)], so further investigation is needed to understand how these results reflect propagation across the wider network.

Although transmission accounts for much of the delay, these observations do not isolate its cost from transaction processing or other network effects. Nor do they establish that additional header bytes would have the same cost: headers are validated and propagated separately from bodies. 

The following simulations vary header and body sizes independently to
examine those effects. The devnet experiment then measures implemented
PQ signatures in node software, including their verification costs.

## Network simulations {#praos-simulations}

The simulations examine how much additional header and body data adds to
block diffusion time. They let us vary these sizes independently and
compare network configurations that would be difficult to control on
mainnet.

We use IOG's [Leios simulator](https://github.com/input-output-hk/leios-tools),
a tool for studying how blocks propagate through a network under different
protocol and network settings. It models nodes exchanging headers and
bodies over links with specified latency and bandwidth. This allows us to study networks of
thousands of nodes without running the actual node software. For these
experiments, Leios-related components are disabled, so the results represent only Praos block
diffusion [@praos-simulation].

### Network configurations and measurements {#simulation-method}

The main comparison uses three network configurations of 2,685 nodes, with 10 Mb/s links and four CPU
cores per node. They are based on the [network configurations provided in the
Leios framework](https://github.com/input-output-hk/ouroboros-leios/tree/2aa9f7edbc09601f74bb55fa610927266e75c972/data/simulation/pseudo-mainnet).
The table below summarizes their differences
[@praos-simulation].

<!-- table: tbl-simulation-networks -->

| **Characteristic** | **v2** | **v3** | **v4** |
|:--|:--|:--|:--|
| Total nodes | 2,685 | 2,685 | 2,685 |
| Producers | 773 | 591 | 2,685 |
| Separate relays | 1,912 | 2,094 | None |
| Producer connections | Through two relays | Through two relays | Direct pool connections |
| Mean directed connections per node | About 27 | About 21 | About 36 |
| Median one-way link delay | 30 ms | 36 ms | 46 ms |

Table: Network configurations used in the diffusion simulations [@praos-simulation].

The configurations differ in their connection patterns and link delays, giving different paths and propagation times between nodes. Comparing them helps us assess how the cost of larger headers and bodies varies with network conditions.

We vary headers from 870 bytes to 45 kB with empty bodies, then vary bodies
up to 90 kB with the header fixed at 870 bytes. Within each run, every
block has the same body size and contains no transactions, allowing us to
measure the effect of size separately from transaction traffic. Each configuration runs for 1,800
slots, producing between 78 and 100 blocks per size,
depending on the topology.

Times begin at block generation. Header arrival is measured when header
validation starts, while block arrival means receipt of the full block.
For each block, p50 and p95 are the times to reach 50% and 95% of nodes.
The results below report the median of these per-block values. Unlike the mainnet measurements, they exclude forging
time and do not measure adoption after validation. Processing costs are
modelled rather than measured.

### Effects of larger headers and bodies {#simulation-sizes}

Increasing the header from 870 to 4,106 bytes adds only 15–23 ms to p50
block arrival and 13–26 ms to p95 across the three networks. This suggests
that the header sizes needed for a PQ KES replacement could add little
diffusion delay under these conditions. Larger headers have a less uniform
cost, as shown below [@praos-simulation].

<!-- table: tbl-simulation-headers -->

| **Header size** | **v2 block p95** | **v3 block p95** | **v4 block p95** |
|:--|--:|--:|--:|
| 870 bytes | 1,007 ms | 1,718 ms | 244 ms |
| 4,106 bytes | 1,020 ms | 1,731 ms | 270 ms |
| 14 kB | 1,064 ms | 1,768 ms | 338 ms |
| 16 kB | 1,459 ms | 2,440 ms | 532 ms |
| 45 kB | 2,038 ms | 3,238 ms | 1,133 ms |

Table: Block arrival with larger headers and empty bodies [@praos-simulation].

The jump between 14 and 16 kB comes from the simulator's TCP window model. An idle link initially allows only
14.6 kB to be sent before waiting for an acknowledgement. Larger messages
cross this threshold and incur an extra wait. In supplementary runs on
the 100-node v3 network, disabling this model removes the sharp
jumps.

Larger bodies also increase block arrival time, while header arrival
remains unchanged in these runs. The chart below shows block arrival
across all tested body sizes, with the header fixed at 870 bytes.

![Block arrival with larger bodies in the three simulated networks. Points show the median per-block p95 [@praos-simulation].](figures/praos-body-diffusion.svg){#fig-praos-body-diffusion width=100%}

The table below shows the average added p95 delay per kB, calculated from
the difference between empty-body and 90 kB body arrival times.

<!-- table: tbl-simulation-body-cost -->

| **Network** | **Empty-body p95** | **90 kB body p95** | **Added delay per kB** |
|:--|--:|--:|--:|
| v2 | 1,007 ms | 1,850 ms | 9.4 ms |
| v3 | 1,718 ms | 3,079 ms | 15.1 ms |
| v4 | 244 ms | 838 ms | 6.6 ms |

Table: Average added p95 delay per kB of body data over 0–90 kB [@praos-simulation].

These averages are of a similar order to the
7.3 ms per kB observed at p95 on mainnet. The different timing definitions and network populations prevent a direct comparison of absolute arrival times. However, the results help establish the scale of the diffusion cost of additional data, which was the main goal of the experiment.

We also ran simulations with transaction traffic between blocks. These
showed lower diffusion times and smaller TCP-related jumps, likely because
ongoing traffic keeps TCP windows open. This changes the measured costs
but the added diffusion delay remains of the same order of magnitude. For conciseness, we omit the detailed comparisons here.

Additional simulations with larger block bodies (up to 450 kB) showed that delay does not grow linearly with body size: larger bodies still take longer to propagate, but each additional kB adds less delay. The detailed results
are available in the experiment report [@praos-simulation].

### Implications and limitations {#simulation-implications}

Headers of a few kB add relatively little delay in these simulations.
Larger headers can have a greater effect. Body-size increases
also have a measurable cost, with substantial differences between network
configurations. This makes topology and link activity relevant when
assessing how much larger PQ blocks could be.

The networks are synthetic configurations. The simulator omits packet loss and memory or disk
delays, and its header exchange differs from the node's ChainSync
protocol. These results help estimate the scale of size-related costs,
but do not establish a safe mainnet block-size limit. The following devnet experiment complements these
measurements by running PQ signatures in modified Cardano nodes.

# Post-quantum Cardano devnet {#pq-devnet}

The devnet experiment examines how PQ signatures behave in the actual
Cardano node software. We first measure individual cryptographic
operations, then run modified nodes that exchange and validate blocks
under controlled network conditions. This connects the costs of the
primitives with their effects on block diffusion and transaction
capacity. Full implementation details and reproduction instructions are
available in the experiment report [@pq-devnet].

## Cryptographic operation costs {#devnet-crypto-costs}

Before measuring block diffusion, we benchmarked PQ signature schemes in
our modified version of [`cardano-crypto-class`](https://github.com/dkaidalov/cardano-base/tree/pq-kes/cardano-crypto-class),
the cryptographic library within
[`cardano-base`](https://github.com/IntersectMBO/cardano-base).
These measurements show how the cost of signing and verification changes
when candidate schemes are integrated into Cardano's software. They also
cover key generation and evolution for KES [@cardano-crypto-benchmarks].

The library separates the underlying signature scheme from the KES
construction that evolves its keys. This allowed us to test several
schemes within the existing KES framework. The table below compares
the current Ed25519 KES with PQ alternatives, each supporting 64 periods.
The PQ variants use a compact construction that hashes public keys to
reduce signature size.

<!-- table: tbl-devnet-crypto-costs -->

| **Underlying scheme** | **KES signature** | **Signing** | **Verification** | **Key generation** |
|:--|--:|--:|--:|--:|
| Ed25519 (current KES) | 448 bytes | 15.1 µs | 42.7 µs | 1.35 ms |
| ML-DSA-44 | 3,924 bytes | 65.1 µs | 25.7 µs | 3.86 ms |
| Falcon-512 | 1,755 bytes | 176 µs | 38.3 µs | 355 ms |
| SLH-DSA bb-6 | 3,584 bytes | 48 ms | 59.3 µs | 1.1 s |

Table: KES sizes and operation costs with hardware-optimized implementations [@cardano-crypto-benchmarks].

The timings are mean operation times measured on an Intel Core i7-12700H,
using 32-byte messages. The PQ implementations use processor-specific
optimizations. We also tested implementations without hardware-specific optimizations. For example, ML-DSA-44 KES verification took 65.4 µs, compared with 25.7 µs above. The experiment report provides
the full results, including measurements of the signature schemes alone
[@cardano-crypto-benchmarks].

Larger signatures therefore do not necessarily mean slower verification.
In the optimized build, ML-DSA-44 KES verifies even faster than the current
Ed25519 KES, despite its larger signature.

At this stage, the goal is to understand the scale of verification costs and their potential effect on block diffusion, rather than to benchmark candidate primitives exhaustively. The results suggest that
verification may add little delay for candidates with costs comparable
to Ed25519. Further optimizations and alternative constructions will
be explored in separate studies.

## Prototype and experimental setup {#devnet-setup}

For the network experiment, we use [our fork](https://github.com/dkaidalov/cardano-node/tree/pq-kes) of `cardano-node`
and modified versions of its supporting libraries to integrate ML-DSA-44
for KES, cold signatures and transaction witnesses. Cardano's modular design allows us to readily replace these cryptographic schemes within the existing node software. Integration also required changes to header encoding and validation, operational certificate handling and storage, and header size limits [@pq-devnet].

The prototype implements the OpCert reuse discussed in
[Section 4.3](#storage-certificates). A header carries the cold public key and
signature only when introducing or replacing an operational
certificate. The node stores the authenticated certificate and reuses it
to validate later headers, saving 3,732 bytes of header space with ML-DSA-44 [@pq-devnet].

The devnet comprises twelve local Cardano nodes: three producers and
nine relays. Each producer connects to three relays, and all relays
connect to one another. The nodes run on one Intel Core i7-12700H machine,
with each node configured to use one core. Separate virtual network
interfaces impose 50 ms one-way delay and limit each node's upload and
download to 50 Mbit/s, shared across its peers. Slots last one second,
with the active-slot coefficient set to 0.05, giving an expected block
interval of twenty seconds, as on mainnet [@pq-devnet].

We run this devnet under six scenarios, varying the signature schemes
used in headers and transaction witnesses, the presence of transaction
traffic and the size of the VRF proof. The topology and network settings
remain the same. All runs use the experimental header format, including
the Ed25519 baseline, with header size and network receive limits set to
20,000 bytes and the body limit kept at 90,112 bytes. The table below
summarizes the differences between scenarios.

<!-- table: tbl-devnet-scenarios -->

| **Run** | **KES** | **Cold signature** | **Transaction witnesses** | **VRF padding** |
|:--|:--|:--|:--|--:|
| A | Ed25519 | Ed25519 | No transactions | None |
| A1 | Ed25519 | Ed25519 | Ed25519 | None |
| B | ML-DSA-44 | Ed25519 | No transactions | None |
| C | ML-DSA-44 | ML-DSA-44 | No transactions | None |
| D | ML-DSA-44 | ML-DSA-44 | No transactions | 6,000 bytes |
| E | ML-DSA-44 | ML-DSA-44 | ML-DSA-44 | None |

Table: Cryptographic settings and workloads in the devnet runs [@pq-devnet].

Run D pads the existing VRF proof with 6,000 extra bytes to mimic the size of a larger PQ proof and measure its effect on block diffusion. The VRF algorithm remains unchanged, so this tests only the effect of the additional data, not the computation required by a PQ VRF. Runs A1 and E submit the same types of payments at the same rate, using Ed25519 and ML-DSA-44 witnesses, respectively.

Each run collects 100 blocks after a warm-up period. Timings start when
the producer forges the block.
Header receipt records when another node receives the header. Adoption
records when it validates and selects the block as its chain tip. The p50 and p95 values summarize the recorded arrival times across all measured blocks and receiving nodes.

## Effects on block diffusion {#devnet-diffusion}

Replacing Ed25519 KES with ML-DSA-44 increases the empty block's median
size from 795 to 4,271 bytes, but adds only about 6 ms to median adoption
time. Replacing the cold signature as well gives similar results because
later blocks reuse the certificate. Adding 6,000 bytes of VRF padding
raises median adoption by about 17 ms relative to run C [@pq-devnet].

<!-- table: tbl-devnet-diffusion -->

| **Run** | **Header size** | **Median block size** | **Header p50 / p95** | **Adoption p50 / p95** |
|:--|--:|--:|--:|--:|
| A | ~780 bytes | 795 bytes | 210 / 374 ms | 320 / 483 ms |
| A1 | ~780 bytes | 89,113 bytes | 440 / 852 ms | 806 / 1,180 ms |
| B | ~4,260 bytes | 4,271 bytes | 216 / 381 ms | 327 / 489 ms |
| C | ~4,260 bytes | 4,271 bytes | 216 / 381 ms | 326 / 490 ms |
| D | ~10,260 bytes | 10,272 bytes | 231 / 407 ms | 344 / 516 ms |
| E | ~4,260 bytes | 89,581 bytes | 441 / 845 ms | 785 / 1,164 ms |

Table: Header receipt and block adoption times in the devnet [@pq-devnet].

These measurements exclude the initial blocks that introduce each
producer's certificate. Such blocks also carry the cold public key and
certificate signature. In run C, for example, the introduction block is
about 8 kB. The results therefore describe diffusion while reusing a certificate. We expect the additional data in certificate-introduction blocks to have only a modest effect.

With transactions, both runs produce nearly full blocks of similar size.
Median adoption is 806 ms for Ed25519 and 785 ms for PQ signatures. The
main difference is the number of payments those blocks can carry, as
discussed below. These measurements combine transmission and transaction
processing and do not isolate signature-verification cost.

Header propagation also depends on block body size. Before passing a header to other nodes, a relay must receive the corresponding block in full. It can forward the header while validating the body, but it must first finish downloading it. Larger bodies can therefore delay the header propagation at each relay along its path. This helps explain why run
E has slower header receipt than D despite its smaller header.
This behaviour is described in the consensus documentation [@consensus-block-relaying].

Comparing empty and transaction-bearing blocks gives an approximate p95
adoption cost of 7.9 ms per additional kB for both Ed25519 and PQ
signatures [@pq-devnet]. These estimates are of a similar order to the
mainnet and simulation results. They include transaction processing as well as transmission. Differences in measurement methods and network conditions prevent a direct comparison of absolute timings.

Additional devnet runs with larger block bodies (up to 460 kB) filled with PQ transactions also showed that each additional kB added less delay as bodies grew.
The detailed results are available in the experiment report [@pq-devnet].

## Transaction capacity in the devnet {#devnet-capacity}

Runs A1 and E schedule 3.4 transactions per second using the same payment
structure: one input, 32 payment outputs, one change output and one
signature. Changing the witnesses increases each transaction from about 1.4 kB to
5.0 kB [@pq-devnet].

<!-- table: tbl-devnet-capacity -->

| **Measurement** | **A1: Ed25519** | **E: ML-DSA-44** |
|:--|--:|--:|
| Transaction size | 1,382 bytes | 5,020 bytes |
| Mean body occupancy | 97.7% | 94.7% |
| Mean observed block interval | 19.7 s | 17.2 s |
| Scheduled rate | 3.4 tx/s | 3.4 tx/s |
| Transaction acceptance rate | 3.14 tx/s | 0.96 tx/s |

Table: Transaction size and workload handling with classical and PQ witnesses.

Both runs produce nearly full blocks, but the PQ run accepts about a
third as many payments per second. The observed block intervals
also differ because production is random, so these short runs have different average block intervals and do not establish expected long-term throughput limits. At an average block interval of twenty seconds, we estimate that full blocks could support about 3.2 tx/s for these classical payments and 0.85 tx/s for their PQ equivalents.

This supports the earlier capacity projections: larger witnesses can
constrain significantly transaction throughput even when individual signature
verification is inexpensive. The precise reduction depends on the
transaction structure. These payments have many outputs and one
signature, so their capacity loss may differ from that of the mainnet transaction mix.

## Implications and limitations {#devnet-implications}

The prototype demonstrates block production and transaction processing
with PQ signatures integrated into Cardano nodes. Under the measured
conditions, replacing header signatures adds little diffusion delay,
while larger transaction witnesses substantially reduce the number of
payments the network can serve. When both workloads nearly fill their
blocks, diffusion times are similar.

The devnet is small and all nodes share hardware. Its controlled links
do not reproduce Internet jitter, packet loss or the diversity of
mainnet routes and machines. The runs cover only one payment structure. 
These results give an initial indication of how performance could change, but further tests are needed with different workloads and network settings. PQ VRF computation and the diffusion
cost of OpCert rotations also remain outside these measurements.

# Conclusions {#conclusions}

The results suggest that replacing the signatures used by block producers
could have a limited effect on block diffusion, provided that operational
certificates are not repeated in every header. The tested KES replacements
add relatively little delay, and the devnet demonstrates that these
changes can be integrated into Cardano's node software. A suitable PQ VRF
remains an open question. Its proof size and computational cost are needed
before the performance impact of a full consensus upgrade can be assessed.

Transaction signatures put substantially more pressure on the system.
Larger witnesses reduce transaction capacity under the existing block
limits, even when verification remains fast. Increasing those limits to
recover capacity would require more storage and longer diffusion times.
Choosing a PQ scheme with smaller public keys and signatures can substantially reduce the cost of migrating user transactions.

These evaluations provide an initial basis for understanding migration
costs and directing further research. They identify witness size and
PQ VRF design as priorities, alongside testing larger blocks under more
representative network conditions and workloads. The measurements do not
yet establish safe mainnet parameters or a complete migration design.
They help identify the constraints that such a design will need to address
early, before choices about cryptographic schemes and migration timelines
are settled.

# References {.unnumbered}

::: {#refs}
:::
