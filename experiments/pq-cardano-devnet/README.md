# PQ Cardano devnet

This experiment measures how post-quantum (PQ) signatures change the time
it takes a block to reach other Cardano nodes and how many transactions
fit within the existing block-body limit. It compares the current
Ed25519 baseline with the same node code using ML-DSA-44 signatures, with
and without transactions. All runs use the same topology and network
settings.

The nodes run locally, but their traffic goes through **separate virtual
network interfaces with configured delays and bandwidth limits**. The
measurements are from real nodes exchanging and validating blocks, not a
simulation of the Cardano protocol.

The accompanying [KES benchmarks](kes-benchmarks/) measure signature and
key evolution costs in `cardano-base`, including additional PQ candidates.

## Cold-key rotation

The [cold-key rotation experiment](cold-key-rotation/) uses this devnet's
shared harness to test permanent pool identities with Ed25519 and ML-DSA-44
cold authorities. Its driver, build setup and signing helpers live in that
subfolder. Component tests live in the ledger, protocol
and consensus packages; the experiment runner invokes their Cabal suites. From the research repository
root, run:

```sh
make -C experiments/pq-cardano-devnet/cold-key-rotation test
```

This scenario uses loopback networking and accelerated epochs for functional
checks. The propagation measurements below use separate configurations.

## Node modifications

The modified nodes can use ML-DSA-44 for block signatures, cold-key
signatures and transaction witnesses, selected at build time.

**Operational Certificate Optimization.**
Headers include the cold public key and operational certificate (OpCert) signature
only when introducing or replacing a certificate. Later headers reuse the
authenticated record stored by the node, while still carrying the hot
public key and block signature.

**VRF Stub.**
The verifiable random function (VRF) stub adds padding to the existing
proof to model a larger proof's network cost. It keeps the existing VRF
algorithm and does not model PQ verification cost.

## Devnet configurations

The devnet is a local network of twelve Cardano nodes: three block
producers and nine relays. We run this network under six scenarios with
different cryptographic settings and transaction workloads, listed below.

All twelve nodes ran on one machine with an Intel Core i7-12700H CPU,
inside a Docker container. The environment exposed
12 logical CPUs and approximately 27 GB of RAM, shared by all nodes.

| Run | Header signature (KES) | Cold OpCert signature | Transactions | VRF proof padding |
|---|---|---|---|---:|
| A | Ed25519   | Ed25519 | None | 0 |
| A1 | Ed25519  | Ed25519 | Ed25519 witnesses | 0 |
| B | ML-DSA-44 | Ed25519 | None | 0 |
| C | ML-DSA-44 | ML-DSA-44 | None | 0 |
| D | ML-DSA-44 | ML-DSA-44 | None | 6,000 bytes |
| E | ML-DSA-44 | ML-DSA-44 | Same payment workload as A1; ML-DSA-44 witnesses | 0 |

A key evolving signature (KES) signs each block header. A pool's cold key
signs the certificate authorising that KES key. A transaction witness
contains the payment public key and signature. The verifiable random
function (VRF) determines whether a pool can produce a block in a slot.
Scenario D just adds bytes to the existing VRF proof;
it does not implement a PQ VRF or model its computation cost.

All six runs use the **current experimental header format**, including A.
Every header contains the KES public key, certificate counter and start
period. The pool's cold-key signature proves that the pool authorised
this KES key. The same certificate is used for many blocks, so repeating
its signature and cold public key in every header wastes space and
bandwidth. With ML-DSA-44, those two fields alone total 3,732 bytes.

The cold signature and cold verification key (VK) are included only in
the first header using a newly signed OpCert. Subsequent headers using
the same OpCert leave both fields out. Nodes verify the new certificate
and remember its fields, then check later headers against that saved
certificate. This record is preserved in state
snapshots and restored through replay after a restart. Every block still
carries its own KES signature, which can be checked using the public key
in the header.

Configuration is in [experiments.json](experiments.json) and
[variants/](variants/). Cold signatures and transaction witnesses share
one algorithm setting in this implementation. Header and ingress allowances
are 20,000 bytes in every run; the block-body limit is 90,112 bytes.
These common limits keep size-limit failures out of the intended diffusion comparison.

### Transaction workload

A1 and E use the same payment structure: one input, 32 outputs of 2 ADA,
one change output, one signature and a 1 ADA fee. Transactions are funded
and signed before the workload starts, keeping generation work outside
the diffusion measurement.

The runner schedules **3.4 transactions per second** to one producer
in both runs. E uses larger ML-DSA witnesses, so each payment occupies
more block space. Up to four submissions
run concurrently; further payments queue locally if the node cannot keep up.

## Network topology and delay configuration

The topology has three block producers, each connected to three relays.
Each relay connects to its producer and all other relays. There are twelve
nodes in total.

With shaping enabled, the harness creates a Linux network namespace for
each node, a virtual Ethernet interface pair connecting it to a shared
bridge, and an interface for delaying incoming packets. Linux `tc`
applies **50 ms of delay to incoming traffic** and limits each node's
upload and download to **50 Mbps**, shared across its peers. Each direction
crosses the delay once, giving approximately **100 ms round-trip time**
between directly connected nodes. No artificial delay is compiled into the node.

A block normally passes from a producer to its relays, then to other
relays, then to the other producers. These are the one-, two- and
three-hop groups in the analysis. The groups describe the configured
topology; the analyser does not trace packet routes.

All nodes share one machine and clock. Slots last one second and the
active-slot coefficient is 0.05, giving about one block every twenty seconds
across the network, matching mainnet's block-production parameters.
Production is random, so the observed average interval varies between runs.
This setup controls network
latency and bandwidth, but it does not model independent machines,
Internet jitter, packet loss or geographic routes.

## Results

Measured in the development container, with databases on
local storage, each node configured to use one core (`-N1`), 50 ms one-way
latency and 50 Mbit/s limit. Each row contains 100 forged blocks
and 1,100 possible block/receiver observations. All twelve nodes agreed on
the final chain tip in every run.

| Run | Block bytes, median | Header p50 / p95 (ms) | Adoption p50 / p95 (ms) |
|---|---:|---:|---: |
| [A](results/100-blocks-mainnet-interval/A.txt) | 795 | 209.7 / 373.8 | 320.2 / 482.9 |
| [A1](results/100-blocks-mainnet-interval/A1.txt) | 89,113 | 439.7 / 851.8 | 806.4 / 1180.3 |
| [B](results/100-blocks-mainnet-interval/B.txt) | 4,271 | 216.4 / 380.8 | 326.7 / 488.7 |
| [C](results/100-blocks-mainnet-interval/C.txt) | 4,271 | 216.3 / 381.3 | 326.3 / 489.7 |
| [D](results/100-blocks-mainnet-interval/D.txt) | 10,272 | 230.7 / 407.4 | 343.6 / 516.4 |
| [E](results/100-blocks-mainnet-interval/E.txt) | 89,581 | 441.0 / 845.2 | 785.4 / 1164.2 |

**Header** measures the time from forging a block until another node
receives its header. **Adoption** measures the time from that same forge
event until the node validates and selects the block as its chain tip.
For each column, p50 is the median recorded time and p95 is the time
within which 95% of recorded observations fall.

**Header arrival times also depend on block bodies.** E's header p50 was
441.0 ms versus 230.7 ms for D, even though D has the larger header.
Relays receive the corresponding block before announcing its header
downstream, so larger bodies can delay header arrivals across multiple
hops. Shared bandwidth and CPU can add contention. These runs do not
separate the contributions of forwarding dependencies and contention.

**With PQ KES, median adoption was about 6 ms higher than baseline.** B and
C have the same steady-state size because the cold verification key and
certificate signature are omitted after certificate introduction. Adding 6,000 bytes of VRF proof padding
in D put median adoption about 23 ms above A and 17 ms above C.

**Both transaction workloads nearly filled their blocks and had similar
diffusion times.** Median adoption was 806 ms for A1 and 785 ms for E,
with median block sizes close to 89 kB in both runs. Larger PQ witnesses
reduce the number of payments that fit in those blocks. This comparison
combines header size, transaction processing and block occupancy, so it
does not isolate signature-verification cost.

Comparing empty and transaction-bearing blocks gives an approximate p95
adoption cost of **7.9 ms per additional kB in both runs**, using differences
in median block size. This is broadly consistent with the
[historical mainnet estimate](../mainnet-block-propagation/README.md#cost-per-kb)
of **7.3 ms/kB at p95** (3.8 ms/kB at p50). The measurement methods and
network conditions differ, and these comparisons include transaction
processing as well as byte-transfer costs.

| Workload observation | A1: Ed25519 | E: ML-DSA-44 |
|---|---:|---:|
| Signed transaction bytes | 1,382–1,383 | 5,020–5,021 |
| Estimated mean body occupancy | 97.7% | 94.7% |
| Mean interval between sampled blocks | 19.7 s | 17.2 s |
| Workload duration | 2,014.5 s | 1,744.1 s |
| Scheduled rate | 3.4 tx/s | 3.4 tx/s |
| Acceptance rate during workload | 3.14 tx/s | 0.96 tx/s |
| Scheduled transactions | 6,850 | 5,931 |
| Accepted during workload | 6,323 | 1,667 |
| Accepted by submission API, including settling | 6,327 | 1,671 |
| Included by the final common-tip check | 6,259 | 1,671 |
| Still queued locally when the workload stopped | 523 | 4,256 |

At the same offered rate, both runs approached the body-size limit. The
classical run accepted **3.14 tx/s**, while the PQ run accepted **0.96 tx/s**,
about a third as many. Rates count successful submission API responses
before the workload stopped. 

The configured block interval is twenty seconds, but the sampled intervals
were 19.7 seconds for A1 and 17.2 seconds for E. These short runs therefore
do not provide a direct ratio of long-run throughput. With the same body
limit, a full block fits about 64 of these classical payments or 17 PQ
payments. At the nominal block rate, that corresponds to size-based
capacity estimates of about **3.2 tx/s and 0.85 tx/s**, respectively.

The diffusion measurements cover blocks produced after warm-up, so they exclude the first blocks that introduce each producer’s OpCert. Those blocks also carry the cold verification key and certificate signature, making them larger: approximately 0.9 KB for A, 4.4 KB for B, 8 KB for C, and 14 KB for D. These are whole-block sizes.

The [machine-readable summary](results/100-blocks-mainnet-interval/summary.json),
[per-run timing data and manifests](results/100-blocks-mainnet-interval/) support these tables.

### Reading the measurements

All timings start when the producer forges a block. At each of the other
eleven nodes, we record how long it takes to reach these steps:

- **Header:** the node receives the header.
- **Body:** the node finishes downloading the full block.
- **Adoption:** the node chooses the block as its chain tip.

These times include the journey through intermediate relays. They share
the same starting point, so they should not be added together. Block
construction and signing happen before the clock starts.

**A relay receives the full block before forwarding its header to other
nodes.** Headers and blocks use separate protocols (ChainSync and
BlockFetch), but their progress is linked. A larger body takes longer to
download at a relay, which can delay the header reaching the next node.
This helps explain why E's nearly full blocks have slower header arrivals
than D's empty blocks, even though D has larger headers.

Diffusion pipelining lets the relay forward an eligible header while it
validates the body, once the full block has arrived. If validation fails,
it retracts that announcement. The consensus
[block-processing sequence](https://github.com/IntersectMBO/ouroboros-consensus/blob/main/docs/website/contents/explanations/node_tasks.md#relaying-a-new-block)
describes this behaviour. These measurements do not separate download
waiting time from validation, CPU contention or other delays.

## Larger block bodies

Three supplementary runs test body limits of **180,000, 360,000 and
460,000 bytes**, using the same ML-DSA-44 binaries as run E. The topology,
link settings and block-production parameters remain unchanged. We raise
the offered rate to **10 payments per second** in all three runs to keep
blocks nearly full, retaining the same payment structure and witness sizes.
The [configurations](config/) specify each run.

Each run collects 100 blocks after warm-up. All twelve nodes agreed on
the final chain tip, with no recorded invalid-block or operational bearer
failures. There were no submission timeouts. Block bodies averaged
97.6–99.0% of their configured limits. All 100 blocks in the 180 and
360 kB runs, and 99 in the 460 kB run, used at least 90% of body space.

| Body limit | Median total block size | Mean body occupancy | Adoption p50 / p95 |
|---:|---:|---:|---:|
| 90,112 bytes (run E) | 89.6 kB | 94.7% | 785 / 1,164 ms |
| 180,000 bytes | 179.9 kB | 97.6% | 1,029 / 1,519 ms |
| 360,000 bytes | 360.6 kB | 99.0% | 1,382 / 1,993 ms |
| 460,000 bytes | 460.9 kB | 98.3% | 1,527 / 2,217 ms |

Total block sizes include the header, so they can exceed the body limit.
The 90 kB row is the earlier PQ transaction run, which offered 3.4 tx/s.
All three new runs use the same 10 tx/s rate. The mean observed block
intervals were 19.3, 18.6 and 19.6 seconds, respectively.

**Larger blocks take longer to adopt, but the added delay per kB falls.**
Relative to the empty PQ baseline (run C), the average added p95 delay
falls from 7.91 ms/kB at 90 kB to 3.78 ms/kB at 460 kB. The added cost
between successive sizes also decreases.

| Body limit | Added p95 delay per kB from empty PQ blocks | Added p95 delay per kB from the preceding size |
|---:|---:|---:|
| 90,112 bytes | 7.91 ms | n/a |
| 180,000 bytes | 5.86 ms | 3.93 ms |
| 360,000 bytes | 4.22 ms | 2.62 ms |
| 460,000 bytes | 3.78 ms | 2.23 ms |

These estimates divide the difference in p95 adoption time by the
corresponding difference in **observed median total block size**, using
1 kB = 1,000 bytes. The empty PQ baseline has a median size of 4,271 bytes
and p95 adoption of 489.7 ms. The last column applies the same calculation
between neighbouring rows. Each estimate summarizes a change between two
runs, including transaction processing and transmission.

The results support a decreasing cost per additional kB over this range
in the devnet. They also show why extending the 90 kB estimate linearly
can overstate the delay for larger blocks. These runs do not isolate the
cause of that decrease or establish a safe mainnet block-size limit.
The network is small, its links are controlled, and each size has one
100-block sample. The recorded adoption observations number 1,091,
1,064 and 1,068 out of 1,100 possible observations per run.

[Raw timings and manifests](results/large-blocks/), the
[machine-readable summary](results/large-blocks/summary.json) and
[comparison CSV](results/large-blocks/comparison.csv) contain the results.

### Reproduce the larger-block runs

Reuse the C binaries from the primary experiments, or build them with
`make build RUNS=C`. From this experiment directory, run:

```shell
for size in 180 360 460; do
  make experiments CONFIG="config/pq-body-${size}kb.json" \
    RUNS="E${size}" BLOCKS=100 RESULTS=results/my-large-blocks
done
python3 scripts/summarise_large_blocks.py results/my-large-blocks
```

Pass the same `BUILD_ROOT` and `NODE_DIR` overrides used for the primary
runs when needed. The summary script uses the saved C and E results in
`results/100-blocks-mainnet-interval/` as its baselines. Select another
baseline directory with `--baseline` when reproducing those as well.

## Reproduce the experiments

Install the [build prerequisites](BUILDING.md), then initialise the pinned
source forks:

```shell
git submodule update --init --recursive
cd experiments/pq-cardano-devnet
make build
# Collect 100 measured blocks per scenario (the default).
make experiments BLOCKS=100 RESULTS=results/my-run
make summarise RESULTS=results/my-run
```

`make build` prepares four separate Cabal projects and builds matching
node/CLI pairs. It does not replace the node checkout's
`cabal.project.local`. It uses the remote revisions pinned in that
checkout's `cabal.project`. Build prerequisites and system packages must
already be installed. Expect the first builds to take substantially longer
than a network run.

`make experiments` runs A, A1, B, C, D and E sequentially. It requires Linux
network namespaces, `ip`, `tc` and working `sudo` access. Stop any existing
devnet first. Do not run competing builds or other devnets during a
measurement. The runner stops each network before starting the next and
refuses to overwrite a run directory or result files.

Each run records the chain-tip slot after setup, skips the next 60 slots
relative to that tip, then collects specified number of blocks (100 by default).

The node is built for each scenario, which could take significant time. To reuse the build artifacts from previous runs use `BUILD_ROOT` parameter. For example, a 1,000-block run with existing builds:

```shell
make experiments BLOCKS=1000 BUILD_ROOT=/path/to/builds \
  RUN_ROOT=/path/to/new-runs RESULTS=results/1000-blocks
make summarise RESULTS=results/1000-blocks
```

A separate source checkout can be selected with `NODE_DIR=/path/to/cardano-node`
for both build and run commands. Keep reference checkouts and build artifacts
on local container storage when the workspace is a host bind mount.

Other useful overrides:

```shell
make build RUNS="A B" JOBS=6
make experiments RUNS="A B" RESULTS=results/comparison-2
# Use another disk for Cabal artifacts; use the same path for both commands.
make build BUILD_ROOT=/path/to/builds
make experiments BUILD_ROOT=/path/to/builds RESULTS=results/comparison-3
```

The result directory contains one JSON file of block/receiver timings,
one text summary and one manifest per run. Manifests record settings,
source revisions, binary hashes, actual genesis parameters and `tc` configuration, protocol
parameters and transaction counts. Timing files also identify the analyser
used by its source hash. `make summarise` writes `summary.json`
for the complete six-run matrix. It also reports the mean interval between
the first and last sampled blocks, including competing blocks forged in
the same slot. The configured twenty-second interval is an expectation,
not a fixed production schedule.

## Run a devnet manually

For an interactive PQ network, configure the node checkout explicitly:

```shell
cd external/cardano-node
cat ../../experiments/pq-cardano-devnet/variants/common.project.local \
    ../../experiments/pq-cardano-devnet/variants/C-pq-signatures.project.local \
    > cabal.project.local
cd ../../experiments/pq-cardano-devnet/dozen-devnet
make run
make status
make transactions TX_COUNT=10
# Allow about 15-20 minutes for a useful diffusion sample.
make stop
make analyse
```

This replaces any existing local Cabal settings. Use the A variant for
Ed25519. Start a fresh chain after changing cryptography. `make transactions`
is a small sequential payment check, separate from the paced experiment
workload. It waits for each payment to appear on all twelve nodes.

The manual Makefile uses `run-manual/` by default.
`make stop` preserves logs. `make clean` deletes the stopped run's keys,
database and logs. Use `WORKING_DIR=run-next` for a separate run and pass
the same setting to every command. `TC=0` disables network shaping for
functional checks; use it for both start and stop. Manual and automated
networks share namespace names and addresses, so run only one at a time.

The analyser can run after shutdown. Full-network start/stop markers let
it report shutdown-window bearer errors separately. Earlier errors and
size-limit failures remain in the normal counts.

## Implementation and checks

The source forks are submodules under [external/](../../external/):
`cardano-base` implements the crypto primitives; `cardano-ledger` selects
algorithms and defines the header; `kes-agent` matches those selections;
`ouroboros-consensus` authenticates certificates and validates headers;
`ouroboros-network` configures ingress capacity; and `cardano-node` pins
the package revisions and traces validation failures.

[Tests](tests/README.md) cover header authentication, tampering, certificate
rotation, expiry, state restoration and network restart. Run `make test`
from `tests/`.

The launch harness is based on
[ouroboros-leios's dozen-devnet](https://github.com/input-output-hk/ouroboros-leios/tree/main/demo/dozen-devnet).
It runs ordinary Cardano nodes directly; no Leios checkout is required.
