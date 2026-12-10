# Measurements with mainnet block-production parameters

These runs use one-second slots and an active-slot coefficient of 0.05,
giving an expected block interval of twenty seconds. All six scenarios
use the same twelve-node topology, with 50 ms one-way delay and
50 Mbit/s bandwidth limits. The two transaction workloads offer
3.4 payments per second.

Only the block-production parameters match mainnet. These remain local
experiments with 1,200-slot epochs, security parameter 10, an experimental
header format and a 20,000-byte header allowance. The block-body limit
is 90,112 bytes.

Each scenario contains 100 measured blocks, and all twelve nodes agreed
on the final chain tip in every run. The per-run manifests record actual
genesis parameters, resolved source revisions, binary hashes and workload
counts. Timing summaries report missing observations separately. The
observed block intervals vary because slot leadership is random.

The [machine-readable summary](summary.json) contains the combined
results. See the [experiment report](../../README.md#results) for the
tables, interpretation and reproduction instructions.
