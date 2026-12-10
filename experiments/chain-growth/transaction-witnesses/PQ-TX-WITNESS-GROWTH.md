# Transaction signatures today and under post-quantum witnesses

Every transaction carries one signature per signing key, and a
post-quantum signature is 20 to 40 times larger than today's. How much
transactions grow depends on how many signatures they carry and on how
large the rest of the transaction is, and nobody had measured that on
mainnet. This report reads 1,182,653 transactions from raw transaction
bytes, sampled from every epoch since Shelley, and asks four questions:
how many signatures mainnet transactions carry, what share of their
bytes those signatures are, how much of past traffic would still fit
under today's transaction and block limits if every signature were
post-quantum sized, and how many transactions a full block would then
carry.

## Background

A Cardano transaction is a CBOR array of a body, a witness set and
optional auxiliary data (metadata). The witness set holds the vkey
witnesses, one per signing key: a 32 B Ed25519 public key and a 64 B
signature, about 102 B with CBOR framing. It also holds bootstrap
witnesses (the same signature plus chain code and attributes, used to
spend Byron-era addresses), native and Plutus scripts, datums and
redeemers. No indexer exposes witnesses, so the split has to be read
from raw transaction bytes. The limits that matter are `maxTxSize`,
16,384 B, and `maxBlockBodySize`, 90,112 B, both unchanged since epoch 335.

A post-quantum witness replaces the 96 B of key and signature with
something far larger. The working assumption here is **3.5 kB**
per witness, between Falcon-512 (about 1.6 kB) and ML-DSA-44 (about
3.7 kB). Inflation is linear in that size, so any other scheme is one
substitution. A sensitivity table is given.

## Data and method

[`sample_blocks.py`](sample_blocks.py) draws 200 blocks per epoch
from 208 (Shelley) to 655, and 500 from epoch 634 on. Each epoch is split
into ten consecutive height ranges, with random draws without replacement
in each range. Empty blocks are included.
[`fetch_tx_cbor.py`](fetch_tx_cbor.py) pulls the raw CBOR from
[Koios](https://www.koios.rest/guide/introduction.html), checking block
identity, unique transactions and completeness before saving each epoch.
[`witness_anatomy.py`](witness_anatomy.py) splits each transaction with
a small CBOR decoder that keeps byte offsets, so every component is
measured as the bytes that went on chain. Result: 96,200 blocks,
including 9,418 empty blocks, and 1,182,653 transactions. Every block is
complete and within the body-byte framing tolerance of 16 B plus 4 B
per transaction.

[`survey.py`](survey.py) weights each block by N/n, where N is the
number of blocks in its height range and n is the number drawn.
Transaction means and byte shares are ratios of weighted totals, and
the 95% intervals quoted below are sampling intervals computed at block
level (variance N²(1−n/N)s²/n per range, Taylor linearization for
ratios). They cover sampling error only.

Each transaction then grows by its vkey and bootstrap witness count
times 3,404 B (3,500 minus 96): a transaction with one witness gains
3,404 B, one with three gains 10,212 B, a script-only transaction with
none stays as it is. Three questions are asked of the inflated sizes:
does the transaction still fit in 16,384 B, do the transactions of each
sampled block still fit together in 90,112 B, and how do the inflated
bytes of an epoch's traffic compare with the body bytes the epoch could
carry, 90,112 B times its blocks. The last is a byte-demand ratio: it
keeps oversize transactions in and does not model packing, so it is a
lower bound on the blocks a real network would need.

"Recent" below means epochs 634 to 655, the 110 days to 2026-09-16,
60,334 sampled transactions in 11,000 blocks.

Two checks on the design. `sampling_study.py` replays the sampling on
the 123 epochs (532 to 654) where the full block listing is a census:
at 100 blocks per epoch the error on an epoch's body bytes is 33% for
the earlier design (a random page of non-empty blocks) and 12.5% for
the stratified draw, falling to 8.7% at 200 blocks and 5.5% at 500,
with the 95% intervals covering the truth 94% of the time. A second,
independent draw of the recent window (seed 2, 500 blocks per epoch)
gives 5.08x byte growth against 5.11x for the main draw, and 2.16%
against 1.90% of transactions over the limit, so about 2% is the right
precision for that figure.

Reproduce from the chain-growth folder, using Python 3.11 and the
standard library; no Koios key is required. The sampler fetches epoch
counts if absent and uses seed 1 with fixed epoch bounds:

```sh
python3 transaction-witnesses/sample_blocks.py --first-epoch 208 --last-epoch 655 --per-epoch 200 --dense-from 634 --dense-per-epoch 500 --strata 10 --seed 1
python3 transaction-witnesses/fetch_tx_cbor.py
python3 transaction-witnesses/witness_anatomy.py
python3 transaction-witnesses/survey.py
python3 transaction-witnesses/report_tables.py
```

The frame and manifests go under `data/survey/`; weighted estimates,
intervals and report tables go under `out/survey/`. For the independent
recent-window draw:

```sh
python3 transaction-witnesses/sample_blocks.py --first-epoch 634 --last-epoch 655 --seed 2 --out data/survey-seed2/sample_blocks.csv
python3 transaction-witnesses/fetch_tx_cbor.py --frame data/survey-seed2/sample_blocks.csv --out data/survey-seed2/tx_cbor
python3 transaction-witnesses/witness_anatomy.py --cbor-dir data/survey-seed2/tx_cbor --frame data/survey-seed2/sample_blocks.csv --txs data/survey-seed2/txs.csv --out out/survey-seed2/anatomy
python3 transaction-witnesses/survey.py --frame data/survey-seed2/sample_blocks.csv --txs data/survey-seed2/txs.csv --out out/survey-seed2
```

For the census replay and validation of the primary frame:

```sh
python3 opcert-rotations/fetch_blocks.py --from-height 11292758 --to-height 13948913 --out data/census_blocks.csv
python3 transaction-witnesses/sampling_study.py --listing data/census_blocks.csv
python3 transaction-witnesses/sampling_study.py --listing data/census_blocks.csv --frame data/survey/sample_blocks.csv --replicates 0 --out out/survey/frame_validation.json
python3 -m unittest discover -s transaction-witnesses -p 'test_*.py'
```

Nothing under `data/` or `out/` is committed. The draw uses seed 1 and
fixed epoch bounds, so it reproduces with the same Python version;
manifests under `data/survey/` record the inputs and checksums.
`survey.py` supplies every figure below.

## What transactions are made of

### Signature counts and shares

|  | recent, epochs 634 to 655 | all, epochs 208 to 655 |
|---|---|---|
| mean transaction, B | 1,164 | 1,798 |
| vkey witnesses per transaction | 1.36 | 1.63 |
| bytes per vkey witness | about 102 B | about 102 B |
| vkey witnesses, share of transaction bytes | 12.0% | 9.2% |
| whole witness set | 37.5% | 54.4% |
| of which Plutus scripts | 16.4% | 38.7% |
| of which redeemers | 6.8% | 0.8% |
| of which datums | 1.3% | 3.8% |
| bootstrap witnesses | 0.7% | 1.3% |
| auxiliary data (metadata) | 4.3% | 6.5% |
| transactions with a bootstrap witness | 2.7% | 4.7% |
| transactions running a script | 33.9% | 29.5% |

Signatures are a smaller part of a transaction than the earlier
100-block sample in
[infrastructure.md](../../../docs/research_notes/benchmarks/infrastructure.md)
§1.8 suggested (19.7% vkey, 1.56 per transaction). That sample was 100
consecutive blocks of one afternoon. The largest part of the witness
set today is Plutus scripts carried inline, 16.4 of its 37.5 points.

How many signatures a transaction carries, recent epochs:

| vkey witnesses | 0 | 1 | 2 | 3 | 4 | 5 | 6 or more |
|---|---|---|---|---|---|---|---|
| share of transactions | 2.6% | 74.8% | 17.0% | 3.2% | 1.2% | 0.4% | 0.8% |

Three quarters of transactions carry one signature and 94% carry at
most two. The tail is long: over the whole sample 1% carry ten or
more, the maximum is 118. Transactions with no vkey witness spend Byron
addresses (bootstrap witness) or are script-only. Every sampled
transaction carries at least one signature of one kind or the other.

### By era

| era | epochs | dates | sampled txs | mean tx B | witness set | vkey | bootstrap | scripts, datums, redeemers | vkey/tx | script txs |
|---|---|---|---|---|---|---|---|---|---|---|
| Shelley | 208 to 235 | Jul 2020 to Dec 2020 | 7,311 | 541 | 50.4% | 19.3% | 30.7% | 0.0% | 1.03 | 0.0% |
| Allegra | 236 to 250 | Dec 2020 to Mar 2021 | 13,708 | 582 | 49.7% | 22.3% | 27.1% | 0.0% | 1.28 | 0.0% |
| Mary | 251 to 289 | Mar 2021 to Sep 2021 | 77,142 | 669 | 40.1% | 22.9% | 16.6% | 0.3% | 1.51 | 4.3% |
| Alonzo | 290 to 364 | Sep 2021 to Sep 2022 | 360,835 | 1,811 | 58.4% | 10.0% | 1.0% | 47.2% | 1.78 | 22.5% |
| Babbage | 365 to 506 | Sep 2022 to Sep 2024 | 424,916 | 2,354 | 57.5% | 7.2% | 0.5% | 49.6% | 1.68 | 38.4% |
| Conway | 507 to 655 | Sep 2024 to Sep 2026 | 298,741 | 1,319 | 40.7% | 11.0% | 0.8% | 28.7% | 1.41 | 34.4% |

Before Alonzo a transaction was a quarter signatures by bytes, and in
early Shelley a third of it was Byron bootstrap witnesses. Scripts then
took over the witness set, and reference scripts in Babbage and Conway
shrank transactions again. Per-epoch rows are in
`out/survey/estimates.csv`.

### Signatures hidden inside scripts

A Plutus script can verify a signature passed to it in a redeemer or
datum, and such a signature is just a byte string. As an estimate, kept
apart from the measurements above, `witness_anatomy.py` counts binary
byte strings of exactly 64 B in redeemers and datums, the size of every
signature Plutus can verify, excluding printable text (a 32 B hash
written in hex is also 64 characters, and a first pass showed that
pattern dominating). In Conway the count is 14 per 1,000 transactions in
redeemers and 3 in datums, against about 1,400 vkey witnesses per 1,000
transactions. Before Babbage it is zero. Even if every one is a real
signature, script-verified signatures are about 1% of the signature
count. The count misses signatures passed in through reference inputs,
so it is an estimate rather than a bound; they are not inflated in the
sections below.

## The same traffic with 3.5 kB witnesses

A mean transaction of 1,164 B with 1.41 witnesses (vkey and bootstrap)
becomes 5,947 B: **5.1 times** its size. In the tables, "tx bytes, PQ /
today" is that factor pooled over the row's transactions, their summed
inflated size over their summed size today. "Offered body bytes /
capacity" is the epoch's inflated transaction bytes over the body bytes
its blocks could carry, 90,112 B each. Above 1 the traffic could not
have been carried at any packing; below 1 it fits in bytes, though real
packing leaves gaps. The "today" column uses today's sizes and shows how
empty the chain runs. Per era and for the whole sample:

| rows | dates | sampled txs | tx bytes, PQ / today | txs over 16 kB | blocks over 90 kB | offered body bytes / capacity, today | same, PQ | tx GB per year today | PQ |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| recent, epochs 634 to 655 | May 2026 to Sep 2026 | 60,334 | 5.11x | 1.90% | 8.0% | 0.07 | 0.36 | 9.9 | 50.6 |
| all, epochs 208 to 655 | Jul 2020 to Sep 2026 | 1,182,653 | 4.35x | 3.90% | 36.3% | 0.25 | 1.10 | 35.3 | 153.5 |
| shelley | Jul 2020 to Dec 2020 | 7,311 | 14.20x | 6.26% | 0.7% | 0.01 | 0.11 | 1.1 | 15.6 |
| allegra | Dec 2020 to Mar 2021 | 13,708 | 14.33x | 6.04% | 11.9% | 0.03 | 0.42 | 4.1 | 59.4 |
| mary | Mar 2021 to Sep 2021 | 77,142 | 12.25x | 4.89% | 26.7% | 0.07 | 0.90 | 10.3 | 125.9 |
| alonzo | Sep 2021 to Sep 2022 | 360,835 | 4.56x | 4.61% | 69.6% | 0.48 | 2.20 | 65.9 | 300.5 |
| babbage | Sep 2022 to Sep 2024 | 424,916 | 3.52x | 4.10% | 49.8% | 0.39 | 1.38 | 54.1 | 190.6 |
| conway | Sep 2024 to Sep 2026 | 298,741 | 4.81x | 2.17% | 18.7% | 0.13 | 0.62 | 18.0 | 86.7 |

"tx GB per year" is transaction bytes only, weighted up to the epoch's
full traffic and annualized: 9.9 GB today and 50.6 GB with PQ witnesses
(95% interval 49.5 to 51.7 GB) for the recent window. Today's value
matches the 9.6 GB body growth
[opcert-rotations](../opcert-rotations/PQ-OPCERT-ROTATIONS.md) measured
over the last 90 days. Headers are a separate, fixed cost
([header-growth](../header-growth/PQ-HEADER-GROWTH.md)).

**Transaction limit.** 1.9% of recent transactions would exceed 16,384
B (95% interval 1.8 to 2.0%): every transaction with five or more
signatures, and those with four and a body over 2.8 kB. The inflated
median is 4.5 kB, the 90th percentile 9.3 kB, the 99th 19.8 kB, over
the limit. These transactions could not exist as they are. They would
have to be split, or the limit raised. 0.08% would exceed even the
90,112 B body limit.

**Block limit.** 8% of recent blocks hold
transactions that no longer fit together in 90,112 B. In Alonzo it is
70%. Since blocks are produced every 20 s regardless, the question is
whether the traffic fits in the bytes the chain produces.

**Capacity.** Recent traffic takes 7% of the body bytes mainnet
produces today and would take 36% with PQ witnesses: it fits, with
room. The traffic of 2021 to 2024 would not have: Alonzo traffic (2021
to 2022) needed 2.2 times the body bytes produced and Babbage (2022 to
2024) 1.4 times, with every
transaction kept in, including those over the transaction limit. A
return to that traffic under 3.5 kB witnesses needs larger blocks, more
of them, or fewer signature bytes.

**Bootstrap witnesses** (Byron-address spends) are inflated throughout,
like vkey witnesses. A small difference today, a large one before
Alonzo, when a third of transaction bytes were bootstrap witnesses.

**Other witness sizes**, recent epochs (634 to 655, May to Sep 2026):

| PQ witness | tx bytes, PQ / today | txs over 16 kB | blocks over 90 kB | offered body bytes / capacity |
|---|---|---|---|---|
| 1,000 B | 2.09x | 0.63% | 1.0% | 0.15 |
| 2,000 B | 3.30x | 1.07% | 2.9% | 0.23 |
| 3,500 B | 5.11x | 1.90% | 8.0% | 0.36 |
| 5,000 B | 6.92x | 3.52% | 14.1% | 0.49 |
| 8,000 B | 10.54x | 16.51% | 24.9% | 0.75 |

The last column is the "same, PQ" measure of the main table for each
witness size. Today's value is 0.07 for every row. Bytes and capacity
grow linearly with the witness size. The transaction-limit share does
not: at 8 kB any two-signature transaction over 576 B is past 16 kB, and
16.5% of traffic breaks. Per-epoch rows are in `out/survey/estimates.csv`.
kB means 1,000 B throughout.

## Transactions per full block

The previous section depends on how empty the chain happened to be.
This one asks a question that does not: if blocks were full, how many
transactions would fit in one after every signature is 3.5 kB, compared
with today? That share is the throughput the chain keeps at its current
block size and rate, counting bytes only; execution budgets and PQ
verification cost could bind before bytes do.

A full block holds block size divided by mean transaction size, so the
share kept is today's mean transaction size over the inflated one. Both
kinds of signature, vkey and Byron bootstrap, are inflated here.

| period | dates | sampled transactions | signatures per tx | throughput kept | block size to keep today's throughput | tx over 16 kB limit |
| --- | --- | --- | --- | --- | --- | --- |
| recent, epochs 634 to 655 | May 2026 to Sep 2026 | 60,334 | 1.41 | 19.6% | 460 kB | 1.90% |
| all, epochs 208 to 655 | Jul 2020 to Sep 2026 | 1,182,653 | 1.77 | 23.0% | 392 kB | 3.90% |
| shelley | Jul 2020 to Dec 2020 | 7,311 | 2.10 | 7.0% | 1,279 kB | 6.26% |
| allegra | Dec 2020 to Mar 2021 | 13,708 | 2.28 | 7.0% | 1,291 kB | 6.04% |
| mary | Mar 2021 to Sep 2021 | 77,142 | 2.21 | 8.2% | 1,104 kB | 4.89% |
| alonzo | Sep 2021 to Sep 2022 | 360,835 | 1.90 | 21.9% | 411 kB | 4.61% |
| babbage | Sep 2022 to Sep 2024 | 424,916 | 1.74 | 28.4% | 318 kB | 4.10% |
| conway | Sep 2024 to Sep 2026 | 298,741 | 1.48 | 20.8% | 434 kB | 2.17% |

Columns. "Signatures per tx" counts vkey and bootstrap witnesses, so it
is higher than the vkey-only figure of the anatomy section. "Throughput
kept" is the result: transactions per full block after inflation as a
share of today. "Block size to keep today's throughput" is 90 kB divided
by that share, the body size at which a full block would again hold as
many transactions as today. "Tx over 16 kB limit" are transactions that
grow past `maxTxSize`. No block size helps them, only raising that limit.

**A full block carries one fifth of today's transactions.** Keeping
today's count per block needs a 460 kB body, five times the current
limit, or five times the blocks. The early eras kept under 10% because
transactions were small and Byron bootstrap witnesses frequent. Babbage
kept the most because its transactions were the largest.

**By class**, recent epochs:

| class | share of transactions | mean tx size | signatures per tx | throughput kept | tx over 16 kB limit |
|---|---|---|---|---|---|
| plain, no scripts | 66.1% | 707 B | 1.50 | 12.1% | 1.9% |
| native scripts only | 1.4% | 2,041 B | 2.82 | 17.5% | 11.7% |
| Plutus | 32.5% | 2,057 B | 1.14 | 34.6% | 1.5% |

Plain transactions lose the most: a 707 B transaction with 1.5
signatures keeps 12% of its throughput. Plutus transactions keep 35%,
since scripts and datums already make them large and they carry fewer
signatures. Native-script transactions are few but carry 2.8 signatures
each, and 12% of them pass 16 kB. The classes go by witness contents: a
Plutus transaction carries a redeemer or an inline Plutus script, a
native one a native script and neither of those, a plain one none of
them. Signatures verified inside Plutus scripts are not inflated here,
so the Plutus row is an upper bound.

**Other witness sizes**, recent epochs:

| PQ witness | throughput kept | block size to keep today's throughput | tx over 16 kB limit |
|---|---|---|---|
| 1,000 B | 47.8% | 188 kB | 0.63% |
| 2,000 B | 30.3% | 297 kB | 1.07% |
| 3,500 B | 19.6% | 460 kB | 1.90% |
| 5,000 B | 14.5% | 624 kB | 3.52% |
| 8,000 B | 9.5% | 950 kB | 16.51% |

Throughput kept is 1 over the inflation factor of the previous section,
so a 1 kB witness halves it and an 8 kB witness divides it by ten.
Per-epoch and per-class rows are in `out/survey/estimates.csv`.

## Conclusions

- Signatures are 12% of transaction bytes today, 1.36 per transaction,
  102 B each. Plutus scripts are the largest part of the witness set.
- With a 3.5 kB PQ witness the transaction stream grows 5.1 times, from
  10 to 51 GB per year at recent traffic. Recent traffic takes a third
  of the body bytes the chain produces. The 2021 to 2024 peak (Alonzo
  and Babbage) would have needed 1.4 to 2.2 times the body bytes
  produced.
- `maxTxSize` binds before `maxBlockBodySize`: 1.9% of recent
  transactions, those with five or more signatures, no longer fit in
  16 kB at 3.5 kB per witness, and 16.5% at 8 kB.
- At full blocks, a 3.5 kB witness leaves one fifth of today's
  transactions per block (12% for plain transactions, 35% for Plutus
  transactions). Holding today's count needs a 460 kB body or five
  times the blocks.
- Signatures verified inside scripts are about 1% of the signature
  count by a generous estimate.

Caveats:

- The sample is 200 blocks per epoch, 500 recently, empty blocks
  included, so early Shelley epochs rest on a few hundred transactions
  and rare transaction types can be missed.
- The inflation keeps every transaction's structure and only swaps the
  witness. It ignores larger addresses or key hashes a PQ credential
  scheme might bring.
- The capacity ratios count bytes, not blocks: real packing leaves
  gaps and oversize transactions cannot span blocks, so they are lower
  bounds on the blocks a real network would need.
- Limits are today's values throughout, though the body limit was 65 to
  82 kB before epoch 335.
