# Repaired v4 with transaction traffic

Times are milliseconds from block generation; block sizes are medians.
Analyzed with `analyze.py --until 1800`. Each timing is the median of
per-block statistics across receivers. The body-labelled runs use an
870 B header; their body-size setting is ignored with transactions enabled.

| run | blocks | header B | median block B | header p50 | header p95 | block p50 | block p95 | block p95 stake-wtd | block max |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| h870 | 90 | 870 | 90870 | 43 | 156 | 372 | 589 | 566 | 1119 |
| h4106 | 90 | 4106 | 94106 | 59 | 174 | 382 | 607 | 581 | 1117 |
| h10000 | 90 | 10000 | 100000 | 86 | 204 | 402 | 632 | 614 | 1190 |
| b10000 | 90 | 870 | 90870 | 43 | 156 | 372 | 589 | 566 | 1119 |
| b30000 | 90 | 870 | 90870 | 43 | 156 | 372 | 589 | 566 | 1119 |
| b50000 | 90 | 870 | 90870 | 43 | 156 | 372 | 589 | 566 | 1119 |
| b90870 | 90 | 870 | 90870 | 43 | 156 | 372 | 589 | 566 | 1119 |

## Comparison with the previous 90 kB mock-body run

Both runs use the same repaired v4 topology and an 870 B header. The
[previous `b90000` run](mainnet-2685-fixed-tcp.md) sends a fixed 90,000 B
mock body with no transaction traffic between blocks. The new `h870` run
propagates transactions and includes them in blocks; its median body size
is 90,000 B. Each result summarizes 90 blocks. Times are milliseconds.

| Workload | Header p50 / p95 | Full-block p50 / p95 | Full-block p95, stake-weighted |
|---|---:|---:|---:|
| Previous: fixed 90 kB mock body, no transaction traffic | 42.9 / 155.6 | 465.0 / 837.6 | 799.4 |
| New: transactions, median 90 kB body | 42.9 / 155.6 | 371.9 / 589.3 | 566.5 |

Header arrival is unchanged at the reported precision. Full-block arrival
is about 20% faster at p50 and 30% faster at p95 with transaction traffic.
Traffic between blocks likely keeps TCP windows open, reducing the wait
for acknowledgements when a block is sent. Body sizes vary in the new run,
and transaction processing also differs, so this comparison does not
isolate the TCP effect.
