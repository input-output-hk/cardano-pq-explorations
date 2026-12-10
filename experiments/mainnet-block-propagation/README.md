# mainnet-block-propagation

How does block size affect how fast a Cardano block reaches the network?
Measured on mainnet, as the empirical counterpart of the header-size
analysis in [PQ-HEADER-DIFFUSION.md](../deltaq-header/PQ-HEADER-DIFFUSION.md).

## What was done

Source: [PoolTool](https://pooltool.io) block files
(`data.pooltool.io/blockdata/{height/1000}/C_{hash}.json`), which record
per reporting relay the milliseconds from slot start until that relay
adopted the block, about 180 reporters per block. Body size and metadata
come from [Koios](https://api.koios.rest) `/blocks`. 

`fetch.py` samples in two stages. It first lists every block in a
height range from Koios with its body size, sorts them into eight size
bins (empty, up to 2, 5, 10, 20, 40, 64 and 90 kB), and draws the same
number of blocks at random from each bin. 

`analyze.py` computes each block's own arrival quantiles across its
reporters, then bin medians and a linear fit against size. Blocks with
fewer than 20 reporters are dropped. 

`body_size_deltaq.py` sweeps body
size through the ΔQ model in [deltaq-header](../deltaq-header/) for
comparison. Plain Python, no dependencies.

No data is committed. Fetching needs PoolTool and Koios, which the
research sandbox blocks, so run `fetch.py` from an ordinary machine.

## Results

Times are milliseconds from slot start. "blocks analysed" is how many
sampled blocks landed in the bin after dropping blocks with no PoolTool
file or fewer than 20 reporters. "p50" and "p95" are the median across
those blocks of each block's own quantile over its reporters.

### **Large sample**
Every block from height 13,498,301 to 13,898,300 was
listed (400,000 blocks, epochs 634 to 653, 90 days to 2026-09-04), sorted
into the eight size bins, and 750 blocks were drawn at random from each
bin; 6,000 blocks, 5,259 usable after the filters.

| body size | blocks analysed | p50 | p95 | reporters within 1 s | blocks whose p95 exceeds 1 s | pooled p99 |
|---|---|---|---|---|---|---|
| empty | 629 | 158 | 461 | 99.0% | 3% | 996 |
| up to 2 kB | 639 | 152 | 458 | 99.2% | 2% | 1,019 (5 B to 20 kB) |
| 2 to 5 kB | 659 | 168 | 470 | 99.2% | 1% | |
| 5 to 10 kB | 661 | 190 | 493 | 98.8% | 2% | |
| 10 to 20 kB | 670 | 240 | 612 | 98.5% | 5% | |
| 20 to 40 kB | 663 | 273 | 693 | 97.3% | 8% | 1,215 |
| 40 to 64 kB | 671 | 349 | 890 | 90.1% | 34% | 1,802 |
| 64 to 90 kB | 667 | 383 | 943 | 87.0% | 44% | 2,519 |

### **Small sample**
Same procedure over 20,000 listed blocks from epochs 653 to
654, 40 drawn per bin; 304 blocks, 287 usable.

| body size | blocks analysed | p50 | p95 | reporters within 1 s |
|---|---|---|---|---|
| empty | 36 | 124 | 444 | 99.0% |
| up to 2 kB | 35 | 127 | 447 | 100.0% |
| 2 to 5 kB | 39 | 154 | 485 | 99.7% |
| 5 to 10 kB | 36 | 180 | 486 | 96.6% |
| 10 to 20 kB | 35 | 257 | 631 | 99.3% |
| 20 to 40 kB | 36 | 310 | 645 | 98.3% |
| 40 to 64 kB | 36 | 388 | 858 | 90.5% |
| 64 to 90 kB | 34 | 400 | 1,006 | 89.0% |

### **Cost per kB**
The average extra delay per kB of body:

| arrival time measured at | extra delay per kB of body |
|---|---|
| 50% of reporters (p50) | 3.8 ± 0.1 ms |
| 95% of reporters (p95) | 7.3 ± 0.2 ms |

**Checks on the cost per kB**:
- **Holds in every epoch.** The same fit done on each of the 20 epochs
  alone gives a p95 cost between 6.1 and 10.6 ms/kB every time.
- **Mostly bytes, not transactions.** Bigger blocks also carry more
  transactions, so the delay could come from processing them rather than
  from moving bytes. Comparing blocks of the same size with different
  transaction counts, an extra transaction adds 2.1 ± 0.4 ms at p95 across
  all blocks, and within the 40 to 90 kB blocks the effect is too small to
  measure (0.7 to 0.9 ± 1 ms). A 90 kB block arrives about 480 ms after an
  empty one at p95 and holds 18 transactions at the median, 58 at the 90th
  percentile; at 2.1 ms each that is 40 to 120 ms, so transactions explain
  at most a quarter of the extra delay and bytes the rest.
- **Far from the budget.** Of all 930,000 arrival records, 99.7% are
  within 3 s and 99.9% within 5 s. Praos requires blocks to reach the
  network within 5 s.

### **Is the cost per kB constant?**
The same fit on three size ranges. The ranges are split at 14.4 kB and
32 kB, where the ΔQ model predicts a jump in delay because a body that
size no longer fits into one TCP burst (14.4 kB on a fresh connection,
32 kB on a recently used one). No jump appears; the cost per kB falls as
blocks get bigger.

| body size range | blocks analysed | extra delay per kB, p50 | extra delay per kB, p95 |
|---|---|---|---|
| 5 B to 14.4 kB | 2,333 | 5.6 ms/kB | 10.5 ms/kB |
| 14.4 to 32 kB | 835 | 2.6 ms/kB | 4.1 ms/kB |
| 32 to 90 kB | 1,462 | 2.1 ms/kB | 3.7 ms/kB |

### **Do script-heavy blocks propagate slower?**
Plutus transactions are large, 2 to 16 kB, while simple payments are 300
to 500 B. So a block made of few large transactions is likely
script-heavy and a block of many small ones is likely plain payments.
Within each size bin, blocks are split into these two groups at the
median bytes per transaction and compared. The script-heavy group is no
slower in any bin.

| body size | blocks analysed | few large txs: p50 | p95 | average tx size | many small txs: p50 | p95 | average tx size |
|---|---|---|---|---|---|---|---|
| 5 B to 10 kB | 1,959 | 181 | 480 | 1,297 B | 163 | 466 | 519 B |
| 10 to 20 kB | 670 | 226 | 612 | 2,649 B | 248 | 612 | 927 B |
| 20 to 40 kB | 663 | 270 | 675 | 2,590 B | 278 | 714 | 1,135 B |
| 40 to 64 kB | 671 | 329 | 881 | 3,445 B | 355 | 896 | 1,317 B |
| 64 to 90 kB | 667 | 346 | 912 | 8,077 B | 420 | 990 | 2,000 B |

### **Does the ΔQ model match the data?**
No. `body_size_deltaq.py` runs the ΔQ model of
[deltaq-header](../deltaq-header/) with the body size as the variable
instead of the header size. The model predicts that delay is flat until
the body no longer fits into one TCP burst, then jumps by about 0.65 s at
p95 (one extra round trip on every hop), with the jump at 32 kB on a warm
connection or 14.4 kB on a cold one. The measured curve has no jump and
is 4 to 5 times faster overall.

| body size | measured p95 (bin median) | model p95, warm (jump at 32 kB) | model p95, cold (jump at 14.4 kB) |
|---|---|---|---|
| empty | 461 ms | 2,269 ms | 2,269 ms |
| 13 kB | 612 ms (10 to 20 kB bin) | 2,269 ms | 2,312 ms |
| 34 kB | 693 ms (20 to 40 kB bin) | 2,911 ms | 3,669 ms |
| 90 kB | 943 ms (64 to 90 kB bin) | 2,911 ms | 5,252 ms |

The statistical data therefore does not confirm the ΔQ analysis. Its
absolute levels are far too pessimistic, and its central prediction for
size, a cliff at the TCP window, does not occur: the cost of extra bytes
is gradual and falls per kB as blocks grow. The same holds for the
header-size cliff at 14.4 kB in
[PQ-HEADER-DIFFUSION.md](../deltaq-header/PQ-HEADER-DIFFUSION.md), which
rests on the same model; treat it as a pessimistic bound and cost header
bytes at the measured 7 ms/kB instead.

## Reproducing

Large sample: 6000 sampled in total (750 blocks per bin) from 400,000 blocks from epochs 634 to 653 ending 2026-09-04:

```
python fetch.py --blocks 400000 --max-height 13898300 --per-bin 750 --seed 3 --out out20
python analyze.py --blocks out20/blocks.csv --tips out20/tips.tsv | tee out20/results.md
```

Small sample: 304 sampled in total (40 blocks per bin) from 20,000 blocks from epochs 653 to 654 ending 2026-09-10:

```
python fetch.py --blocks 20000 --max-height 13918272 --per-bin 40 --seed 1 --out out
python analyze.py --blocks out/blocks.csv --tips out/tips.tsv | tee out/results.md
```

`analyze.py` prints every table in the Results section except the
piecewise slopes and the script-heavy split, which came from a one-off
script over its `--per-block-out` file. The empty-block baseline of the
Leios team reproduces from their committed sample:

```
curl -LO https://raw.githubusercontent.com/input-output-hk/ouroboros-leios/main/analysis/delta-header/timings.tsv.gz
python analyze.py --leios-tsv timings.tsv.gz
python body_size_deltaq.py          # the ΔQ model figures, no data needed
```

Koios listing is deterministic for a fixed height range, and the random
draw per bin is seeded, so `blocks.csv` reproduces exactly. PoolTool files
are immutable once complete, so the reporter records reproduce too, apart
from blocks whose file has since appeared or gained late reporters.

## Conclusions

- Each kB of block body adds about 4 ms at the median relay and 7 ms at
  the 95th percentile. A full 90 kB block arrives about 0.5 s after an
  empty one at p95.
- Blocks over 40 kB miss the 1 s mark in a third to a half of cases;
  blocks under 20 kB as rarely as empty ones. Nothing comes near the 5 s
  Praos budget.
- The cost is bytes on the wire, not transaction processing. Script-heavy
  blocks are no slower than payment blocks of the same size.
- The cost per kB falls as blocks grow; there is no jump at the TCP window
  sizes. The ΔQ model is not confirmed: it is 4 to 5 times too slow and
  its cliff does not occur. Cost PQ header bytes at about 7 ms/kB, not by
  the 14.4 kB cliff in PQ-HEADER-DIFFUSION.md.

Caveats: adoption time, not header arrival; reporters are self-selected
relays, not stake-weighted; one 90-day period; header and body bytes are
assumed to cost the same on the wire.
