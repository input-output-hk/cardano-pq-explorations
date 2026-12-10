# PQ transactions with larger block bodies

These results were collected using the same
ML-DSA-44 node binaries as the primary PQ transaction run. Each scenario
contains 100 measured blocks, and all twelve nodes agreed on the final
chain tip. No invalid-block or operational bearer failures were recorded.

| Run | Configured body limit | Offered payment rate |
|---|---:|---:|
| E180 | 180,000 bytes | 10 tx/s |
| E360 | 360,000 bytes | 10 tx/s |
| E460 | 460,000 bytes | 10 tx/s |

The [experiment report](../../README.md#larger-block-bodies) describes
the method, findings and reproduction commands. The
[configurations](../../config/) retain the primary experiments' network
settings and transaction structure. All sizes use decimal kB.

Each run has a timing JSON file, a readable text summary and a manifest
recording the settings, binary hashes, source revisions, workload counts
and final chain tips. Missing timing observations are reported in the
summaries. Block construction and signing precede the timed interval.

[summary.json](summary.json) and [comparison.csv](comparison.csv) compare
these runs with the existing C (empty PQ) and E (90 kB PQ transactions)
results. The script
[summarise_large_blocks.py](../../scripts/summarise_large_blocks.py)
regenerates both files. It calculates added p95 delay per kB using the
difference in observed median total block size, both relative to C and
between successive transaction-bearing sizes.

The C and E baseline files remain in
[100-blocks-mainnet-interval](../100-blocks-mainnet-interval/). Run E used
3.4 tx/s, while all three larger-block runs used 10 tx/s. The new runs
therefore compare larger sizes at a common offered rate, with actual
body occupancy recorded for each run.
