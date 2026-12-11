# How often pools change their operational certificate

Every block header carries the pool's operational certificate. With a
post-quantum cold key the certificate grows from about 100 B to several
kB, so whether it can travel only in the block that introduces a new
KES key, instead of in every header, decides a large part of the header
budget. The saving depends on how often pools actually change their
certificate. This report measures that on every mainnet block from
2025-01-01 to 2026-09-16: how often pools rotate their KES keys, what
share of headers would carry a certificate if it were included only on
change, and how pools handle their keys in practice. Written 2026-09-17.

## Background

A pool's operational certificate (op cert) binds a KES hot key to the
pool's cold key. It holds the hot key, a counter, a start KES period and
the cold key's signature, and it rides in every block header today,
about 105 B with Ed25519. With a post-quantum cold key the signature
alone grows to 2.4 kB (ML-DSA-44) or 7.9 kB (SLH-DSA-128s), so repeating
the certificate in every header would add more bytes than the PQ KES
signature itself. Carrying it only in the block that introduces it, as
examined in the [D2.2 assessment](../../../reports/source/d2.2-cardano-assessement/report.md),
is the largest header saving available, and its value depends on how often the
certificate actually changes. A certificate is valid for 62 KES periods of
36 hours, 93 days, after its start period, so a pool must present a new
certificate at least that often. The counter is only loosely checked:
a header is accepted if its counter equals the last one the pool used
on chain or exceeds it by one. Nothing compares the hot key with the
previous one.

Three ways a certificate can change follow from this:

- **rotation**: new hot key, counter plus one, the standard procedure;
- **hidden rotation**: new hot key, counter unchanged;
- **re-issue**: same hot key, new start period, with or without a
  counter bump. The chain allows it because the 93-day limit binds the
  certificate, not the key.

For the header question all three count, since the certificate bytes
differ. For forward security only the first two are real key changes.

## Data and method

The block listing from `fetch_blocks.py` (2,656,156 blocks, epochs 531
to 655) gives each block's pool and op cert counter. `aggregate.py`
walks each pool's blocks in chain order and records every counter
change as a rotation, with the interval since the pool's previous one.

The hot key is not in the listing. `check_opcert.py` fetches it from
Koios `/block_info` (the `op_cert` field, which db-sync fills with the
raw KES verification key) for 30 evenly spaced blocks of every pool,
for every block of the 59 pools the sample flagged, and for every block
of randomly chosen unflagged pools as a check on the sample, and
classifies each transition between consecutive samples as rotation,
hidden rotation, re-issue or no change. `key_age.py` reads the cached
keys with the block listing and derives everything below about key
spans, blocks under an old key, re-issues, and the flagged and random
pool lists. Run from the chain-growth folder, in this order:

```
python opcert-rotations/fetch_blocks.py --to-height 13948913   # Koios: data/blocks.csv
python opcert-rotations/aggregate.py                            # out/epochs.csv, rotations.csv, pools.csv, summary.md
python opcert-rotations/check_opcert.py                         # Koios: out/opcert_check.md
python opcert-rotations/key_age.py                              # data/flagged_pools.txt, data/random_pools.txt
python opcert-rotations/check_opcert.py --full-pools data/flagged_pools.txt
python opcert-rotations/check_opcert.py --full-pools data/random_pools.txt --out out/random_check
python opcert-rotations/key_age.py                              # out/key_age.md, key_age_pools.csv, with every fetched key
```

## Results

### Counter changes

| | value |
|---|---|
| counter changes | 9,915 |
| per day | 15.9 |
| per pool per year | 3.6 |
| median interval between a pool's changes | 84 days |
| intervals under 60 days | 15% |
| intervals of 85 to 93 days | 33% |
| share of headers following a change (epochs 540 to 654) | 0.376% |

Most pools change certificates shortly before the 93-day deadline; the
busiest rotate a little earlier (median 79 days for pools with over
5,000 blocks in the window). The share is taken from epoch 540 on, once
every regularly producing pool has appeared: for a pool's first block
in the data the previous certificate is unknown, and over the whole
window that uncertainty spans 0.373% to 0.433%. Per epoch the share
ranges from 0.22% to 0.86% (`out/epochs.csv`). Events
are in `out/rotations.csv`, per-pool figures in
`out/pools.csv`.

### Hidden rotations

The 30-sample hot-key check found 77 key changes under an unchanged
counter in 55 pools, against 8,959 standard rotations. Fetching every
block of the 59 flagged pools (those 55 plus the pools that never
changed their counter while producing over 100 blocks) found 78, one
more than the sample had seen in those pools. The sample can miss a
hidden rotation in two ways: a change reverted within a sampling gap
(about 20 days) leaves no trace, and a hidden rotation followed by a
normal one within a gap shows as a single normal rotation. To see how
much escapes in pools the sample did not flag, every block of 30
randomly chosen unflagged pools with over 100 blocks (72,974 blocks)
was fetched as well. They hold 216 counter rotations, 6 re-issues and
no hidden rotation, and the sample had already seen all 6 re-issues, so
nothing escaped it there. One pool produced 7,242
blocks in 20 months without ever changing its counter. Observed
certificate changes: 9,915 by counter plus 78 hidden; the true count is
somewhat higher, but a few dozen more among 10,000 would not change any
figure below. Results in `out/opcert_check.md`,
`out/opcert_check_full.md` and `out/random_check/`.

A pool that rotates without bumping the counter gives up the only
revocation mechanism: the old certificate stays acceptable until it
expires, and anyone holding the old key can sign headers in the pool's
name for that remaining time.

### Re-issues for the same key

The same check found 684 counter changes that kept the hot key, 7% of
all counter changes. A further kind leaves no trace at all: same key,
same counter, new start period. It can still be inferred, because no
certificate serves beyond 93 days. Of 11,511 (pool, counter) runs, 67
last longer than that; 56 contain a hidden key change already counted,
and 11 runs in 9 pools keep one key throughout (8,533 blocks), implying
at least 20 silent re-issues. The longest is a pool that ran 613 days on
a single key and counter. Re-issues within 93 days are invisible to
this test; only the start period in the raw header would show them,
which needs raw chain files and was not pursued.

### Pools that keep the same key

Combining both kinds of re-issue: 117 of the 1,596 pools (7.3%) used
one hot key for longer than the 93-day certificate lifetime, mostly by
re-issuing a certificate for the existing key file with a bumped
counter every cycle. 664 of the 684 re-issues come from these pools;
105 of them kept a key over two lifetimes, and several large pools kept
one key for the whole 624-day window with 7 to 16 counter bumps.
Together they produced 10.9% of all blocks, and 8.3% of all blocks are
attributed to a key already older than 93 days. Nineteen of these pools
are in the largest size class (over 5,000 blocks in the window).

The 8.3% is mostly interpolated. For 13 of the 117 pools every block's
key is known and the count is direct (4,805 blocks). For the rest, a
block counts when it lies between two sampled blocks carrying the same
key and more than 93 days after that key was first seen; the key could
have changed and changed back between samples, though the random check
above found no such case, and for the one re-issuing pool it fetched in
full the interpolated count equalled the exact one. Key spans are
measured between sampled
blocks, so they are lower bounds, and so are both shares. Per-pool
spans and the basis of each count are in `out/key_age_pools.csv`.

Infrequent block production cannot produce this result. The compared
value is the KES verification key itself, so two blocks over 93 days
apart with the same value were signed with the same key material under
more than one certificate. Sparse production only hides key runs from
the sampler.

### Bytes saved by carrying the certificate only on change

Counting the observed changes, **0.38%** of headers would carry one,
about one in 260; the true rate is at most slightly higher. At 1.56 M
blocks per year:

| certificate | in every header | only on change (0.38%) |
|---|---|---|
| today, Ed25519, ~105 B | 0.16 GB | 0.6 MB |
| ML-DSA-44 signature, ~2.5 kB | 3.9 GB | 15 MB |
| SLH-DSA-128s signature, ~7.9 kB | 12.3 GB | 47 MB |

## Conclusions

- Pools change their certificate about every 84 days, most of them close
  to the 93-day limit. About 0.38% of headers follow a change, so a
  certificate carried only on change removes over 99% of its bytes: a
  2.5 kB PQ certificate would cost 15 MB per year instead of 3.9 GB.
- Not every certificate change is a key change. 0.8% of rotations bypass
  the counter, 7% of counter changes re-issue a certificate for the same
  key, and at least 20 re-issues changed neither key nor counter.
- 117 pools (7.3%), producing 10.9% of blocks, kept one KES key beyond
  the 93-day lifetime, and 8.3% of all blocks are attributed to such a
  key, mostly by interpolation between sampled blocks. KES forward
  security in practice is bounded by operator key
  hygiene rather than by the 93-day rule for about a tenth of blocks.
- Counter-based rotation counts are approximate; the hot key is the
  reliable signal, and the start period (raw headers only) would settle
  the rest.

Caveats: the interval is measured between the first blocks under each
certificate, so it overstates intervals for pools that produce few
blocks; the 30-sample check can miss a key change reverted within the
sampling gap (about 20 days) or merged with a normal rotation in the
same gap, though the full checks of the flagged pools and of 30 random
pools found one miss and none; re-issues within 93 days of each other are
not detectable without the start period.
