# Chain growth under post-quantum primitives

How much faster the Cardano chain grows once its signatures are
post-quantum, measured on mainnet data from 2020 to September 2026.
This is the summary of three measurements. Details, per-epoch tables
and scripts are in
[PQ-HEADER-GROWTH.md](header-growth/PQ-HEADER-GROWTH.md), [PQ-OPCERT-ROTATIONS.md](opcert-rotations/PQ-OPCERT-ROTATIONS.md)
and [PQ-TX-WITNESS-GROWTH.md](transaction-witnesses/PQ-TX-WITNESS-GROWTH.md).

## Why

Post-quantum signatures are 20 to 40 times larger than the 64 B Ed25519
signatures Cardano uses today. Signatures sit in two places on the chain.
Every block header carries the producing pool's KES signature (key
evolving signature, the hot key that signs blocks), a VRF proof
(verifiable random function, the proof that the pool won the slot) and
an operational certificate (op cert, the cold key's signature binding
the hot key to the pool). Every transaction carries one witness per
signing key, a public key plus a signature. Making these post-quantum
makes every block and every transaction larger, so the chain grows
faster: more disk per node, longer initial sync, more bandwidth per
block, and transactions that may no longer fit today's size limits.

Before choosing schemes we wanted the actual numbers: how large each
component is today, how much traffic mainnet carries, and what happens
to chain growth and to the size limits when each component is inflated
to post-quantum size. The header scenarios are listed in
[PQ-HEADER-GROWTH.md](header-growth/PQ-HEADER-GROWTH.md), using measured
KES sizes from [pq-kes](../pq-kes/). The header and transaction results
are discussed in the [D2.2 assessment](../../reports/source/d2.2-cardano-assessement/report.md).

## How the chain grows today

Blocks arrive every 20 s on average, a rate fixed by the protocol, so
mainnet produces 1.58 M blocks a year whether or not there is traffic.
Each block is a fixed-size header, about 870 B today, and a body of
transactions. Header growth is therefore block rate times header size,
independent of traffic; body growth follows traffic.

Baseline at recent traffic (last 90 days to 2026-09-16), from a listing
of every mainnet block since 2025-01-01 (2.66 M blocks, via
[Koios](https://api.koios.rest)), next to the ceiling at today's
limits, every block filled to the 90,112 B body limit with transactions
of the recent mean size:

| | recent traffic | full 90 kB blocks |
|---|---|---|
| blocks per day | 4,250 | 4,320 (protocol rate) |
| header | ~870 B, 1.4 GB per year | same |
| body, mean | 6.2 kB, 9.6 GB per year | 90 kB, 142 GB per year |
| empty blocks | 14% | none |
| transactions per day | 22,600 (5.3 per block) | 334,000 (77 per block), 3.9 per second |
| mean transaction | 1,164 B, 1.36 signatures | 1,164 B, taken from recent traffic |

Recent traffic uses about 7% of that ceiling. The ceiling itself depends
on the transaction mix: larger transactions mean fewer per block, and
the historical mean is the only mix available, so the full-utilization
column is a reference point rather than a forecast. Traffic more than
halved over the 20-month window: early 2025 ran at 47,000 transactions
per day and 22 GB of bodies per year. "Today" below means the recent
window (the block listing's last 90 days, or epochs 634 to 655 for the
transaction sample); the 2021 to 2024 peak is given where it changes the
conclusion.

## Block headers

The header is the sum of four parts. The KES signature is the part we
choose, with sizes measured in [pq-kes](../pq-kes/). A KES signature is
larger than one plain signature of the underlying scheme: it carries the
period's plain signature plus the public key and the six hashes that
tie that period's key to the KES root (for ML-DSA-44, 2,420 B of
signature, a 1,312 B key and 192 B of hashes). No post-quantum VRF has
been chosen, so its key, output and proof budget is swept; the op cert
is treated in the next section.

| component | today | post-quantum candidate |
|---|---:|---|
| KES signature | 448 B | 2,756 B (LMS, hash-based) or 3,924 B (ML-DSA-44, lattice) |
| VRF key, output and proof | 176 B | unknown, swept 5 to 20 kB |
| op cert, with the cold key it verifies against | ~145 B | 3.7 kB (ML-DSA-44) or 7.9 kB (SLH-DSA-128s) in every header, or carried only on key change, see below |
| everything else | ~120 B | unchanged |

| header | size | vs today | share of a full 90 kB body | GB per year |
|---|---:|---:|---:|---:|
| today | 870 B | 1.0x | 1.0% | 1.4 |
| hash-based KES, VRF as today | 3,194 B | 3.7x | 3.5% | 5.0 |
| lattice KES, VRF as today | 4,362 B | 5.0x | 4.8% | 6.9 |
| hash-based KES, 10 kB VRF | 13,018 B | 15x | 14.4% | 20.5 |
| hash-based KES, 20 kB VRF | 23,018 B | 26x | 25.5% | 36.3 |

Each kB of header costs 1.6 GB a year, whatever the traffic, and header
bytes are the floor of chain growth: the chain grows by at least this
much even when blocks are empty. A post-quantum KES on its own takes the
header from 1.4 to 5 or 7 GB a year. Against an average body of 6.2 kB
the 3.2 kB hash-based header is a third of a typical block, where today's
header is an eighth. The VRF decides the rest: each additional 5 kB
adds 8 GB a year, and at 10 kB the header alone outweighs today's whole
body stream. Full grid in [PQ-HEADER-GROWTH.md](header-growth/PQ-HEADER-GROWTH.md).

## The operational certificate

The op cert holds the KES hot key, a counter, a start period and the
cold key's signature, about 105 B today, and the header also carries
the 32 B cold verification key that signature is checked against, since
the ledger stores only the pool's key hash. Together they are what a
post-quantum cold key inflates: key plus signature is 3.7 kB for
ML-DSA-44 (1,312 B and 2,420 B) and 7.9 kB for SLH-DSA-128s (32 B and
7,856 B). Repeating it in every header would be the largest single
header cost after the VRF proof.
The [D2.2 assessment](../../reports/source/d2.2-cardano-assessement/report.md)
examines carrying it only in the block that introduces a new hot key. The
saving depends on how often pools actually change certificates; a
certificate expires after 93 days,
so at least that often.

We counted certificate changes in every mainnet block from 2025-01-01
to 2026-09-16, using the counter in each header and, as a check, the
hot key itself. A typical pool changes its certificate every 84 days,
and a third of all changes happen in the last ten days before expiry.
About 0.38% of headers, one in 260, carry a new certificate.

| certificate with cold key | in every header | only on change |
|---|---:|---:|
| today, Ed25519, ~140 B | 0.2 GB per year | 0.8 MB per year |
| ML-DSA-44, ~3.7 kB | 5.8 GB per year | 22 MB per year |
| SLH-DSA-128s, ~7.9 kB | 12.3 GB per year | 47 MB per year |

Carrying the certificate only on change removes over 99% of its bytes,
about 15 B per header on average, so the op cert drops out of the header
budget whatever the cold-key scheme. The other headers then identify
the pool by a hash or counter reference instead of the full key. The
[devnet prototype](../pq-cardano-devnet/README.md) implements certificate reuse.

A side finding matters for KES design rather than for growth:
117 pools (7.3%), producing 10.9% of blocks, kept one KES key past the
93-day certificate lifetime by re-issuing certificates for the same key,
so about 8% of blocks were signed under a key older than the rule
implies (interpolated between sampled blocks).
Details in [PQ-OPCERT-ROTATIONS.md](opcert-rotations/PQ-OPCERT-ROTATIONS.md).

## Transactions

### What a transaction is made of

Witnesses were read from raw CBOR (the chain's binary encoding) for
1,182,653 transactions in 96,200 blocks: 200 random blocks per epoch
since Shelley (July 2020) and 500 per epoch since May 2026, spread over
ten height ranges per epoch, empty blocks included. Each block is
weighted by its sampling probability. Recent traffic, epochs 634 to 655:

| | recent traffic |
|---|---|
| mean transaction | 1,164 B |
| signatures per transaction | 1.36 (75% carry one, 94% at most two, 0.8% six or more) |
| bytes per signature witness | 102 B (32 B key, 64 B signature, framing) |
| signatures, share of transaction bytes | 12.0% |
| whole witness set, share of transaction bytes | 37.5%, of which Plutus scripts 16.4% |
| transactions running a script | 34% |
| transactions spending Byron addresses | 2.7% |
| signatures verified inside scripts | about 1% of the signature count (estimate) |

Signatures are a modest part of a transaction today, about an eighth of
its bytes; the largest part of the witness set is Plutus scripts.
Before smart contracts (2020 to 2021) signatures were a fifth to a
quarter of transaction bytes, and transactions were half the size.

### The same transactions with post-quantum witnesses

Working assumption: a post-quantum witness is **3.5 kB**, between
Falcon-512 (about 1.6 kB) and ML-DSA-44 (about 3.7 kB). Each sampled
transaction grows by its signature count (vkey and Byron bootstrap
witnesses) times 3.4 kB; nothing else changes. Inflation is linear in
the witness size, so other schemes are read from the sweep below.

At recent traffic a transaction grows **5.1 times**, from 1,164 to
5,947 B, and the transaction stream from 10 to 51 GB a year. Three
limits are then checked:

- **Transaction limit, 16 kB.** 1.9% of recent transactions, all of
  those with five or more signatures, exceed it and could not exist as
  they are. They would have to be split, or the limit raised.
- **Block limit, 90 kB.** 8% of recent blocks no longer fit as
  produced. Summed over an epoch, recent traffic would fill 36% of the
  body bytes mainnet produces, against 7% today, so it fits. The 2021
  to 2022 peak would not have: Alonzo traffic needed 2.2 times the body
  bytes produced, Babbage 1.4 times.
- **Throughput at full blocks.** A full 90 kB block carries **one
  fifth** of today's transactions (19.6%), counting bytes only. Holding
  today's transactions per block needs a 460 kB body, or five times the
  blocks.

The loss is uneven across transaction types. Plain transactions are small
and carry 1.5 signatures, so they lose the most; Plutus transactions are
already large and carry fewer signatures.

| class, recent traffic | share of transactions | mean size | signatures | throughput kept |
|---|---:|---:|---:|---:|
| plain, no scripts | 66.1% | 707 B | 1.50 | 12% |
| native scripts | 1.4% | 2,041 B | 2.82 | 18% |
| Plutus | 32.5% | 2,057 B | 1.14 | 35% |

Witness size is the lever. Bytes and throughput scale linearly with it;
the share of transactions that break the 16 kB limit does not.

| witness | transaction growth | throughput kept | block size for today's throughput | transactions over 16 kB |
|---|---:|---:|---:|---:|
| 1 kB | 2.1x | 48% | 188 kB | 0.6% |
| 2 kB | 3.3x | 30% | 297 kB | 1.1% |
| 3.5 kB | 5.1x | 20% | 460 kB | 1.9% |
| 5 kB | 6.9x | 15% | 624 kB | 3.5% |
| 8 kB | 10.5x | 10% | 950 kB | 16.5% |

Per era, per epoch and per class tables in
[PQ-TX-WITNESS-GROWTH.md](transaction-witnesses/PQ-TX-WITNESS-GROWTH.md).

## Putting it together

Chain growth per year at recent traffic, with a 3.5 kB transaction
witness and the op cert carried on change. Every candidate exceeds
today's 1,100 B header limit, so that limit would have to be raised too:

| | today | hash-based KES | lattice KES | hash-based KES, 10 kB VRF |
|---|---:|---:|---:|---:|
| headers | 1.4 GB | 5.0 GB | 6.9 GB | 20.5 GB |
| transactions | 10 GB | 51 GB | 51 GB | 51 GB |
| total | 11 GB | 56 GB | 58 GB | 71 GB |

Conclusions:

- The chain grows about five times faster, from 11 to 56 GB a year at
  recent traffic. The 2021 to 2024 peak traffic would have demanded 190
  to 300 GB a year, more than the 142 GB of bodies the chain can carry
  at today's block size. Transactions dominate as long as the VRF stays
  small.
- Headers are the floor. Each kB of header is 1.6 GB a year with or
  without traffic. A post-quantum KES makes the header 3.7 to 5 times
  larger; the VRF size is the open variable and outweighs the KES
  choice once it passes a few kB.
- Carrying the op cert only on change takes it out of the header
  budget. Pools change it every 84 days, 0.38% of headers follow a
  change, and a 3.7 kB certificate with its cold key costs 22 MB a year
  instead of 5.8 GB.
- The transaction limit binds before the block limit. At 3.5 kB per
  witness 1.9% of transactions break 16 kB; at 8 kB, 16.5% do. Recent
  traffic fits in today's blocks with room; peak traffic would not.
- Full blocks carry one fifth of today's transactions, one eighth
  for plain transactions. Keeping today's throughput takes a 460 kB body
  or five times the blocks. A 1 kB witness keeps half, an 8 kB witness a
  tenth.

Caveats: the inflation swaps only the witness and ignores larger
addresses or key hashes a post-quantum credential scheme might bring;
the transaction results rest on a sample, 200 to 500 blocks per epoch;
the capacity figures count bytes and ignore packing gaps, execution
budgets and verification cost, so they are generous to PQ; and the
baseline depends on the period taken as "today", since traffic halved
over the window.

## Detailed reports

Each section above summarizes one report in this folder. The reports
hold the full tables, per-epoch and per-era rows, caveats, and the
scripts and instructions to reproduce them from Koios.

- [PQ-HEADER-GROWTH.md](header-growth/PQ-HEADER-GROWTH.md): header size per candidate KES
  scheme and VRF size, and the resulting header bytes per year;
  the full grid behind the block header section.
- [PQ-OPCERT-ROTATIONS.md](opcert-rotations/PQ-OPCERT-ROTATIONS.md): the block listing since
  2025-01-01, chain growth per epoch, how often pools change their
  operational certificate, the hidden rotations and re-issues, and the
  pools that kept a KES key beyond its lifetime.
- [PQ-TX-WITNESS-GROWTH.md](transaction-witnesses/PQ-TX-WITNESS-GROWTH.md): what transactions
  are made of by era, the same transactions with post-quantum witnesses
  against the transaction and block limits, and throughput at full
  blocks by transaction class and witness size.
