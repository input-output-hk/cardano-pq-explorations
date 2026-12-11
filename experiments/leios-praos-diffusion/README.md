# Praos block diffusion in the Leios simulator

How much does each extra kB of header or body add to Praos block diffusion
time? These simulations sit between the
[mainnet analysis](../mainnet-block-propagation/README.md) and the
[dozen-devnet measurements](../pq-cardano-devnet/README.md#results): they
let us vary block sizes on larger networks under controlled conditions.
The results are discussed in the [D2.2 assessment](../../reports/source/d2.2-cardano-assessement/report.md).

## What it is

We use IOG's [Leios simulator](https://github.com/input-output-hk/leios-tools)
with Leios disabled, leaving only Praos block diffusion. Each simulated
node exchanges headers and bodies over links with a set latency and
bandwidth. CPU work is queued on each node. The simulator lets us change
header and body sizes independently without running real node software.

The main comparison uses three topologies with 2,685 nodes each, all with
10 Mb/s links and four CPU cores per node:

- [v2: producers and relays](topologies/topology-v2-scaled-2685-bw10.yaml):
  773 producers and 1,912 relays, expanded from the 750-node mini-mainnet.
- [v3: producers and relays with a slower tail](topologies/topology-v3-scaled-2685-bw10.yaml):
  591 producers and 2,094 relays, expanded from the 100-node micro-mainnet.
- [v4: direct pool connections](topologies/topology-v4-mainnet-fixed-bw10.yaml):
  one node per pool, with producer and relay functions combined. Its link
  latencies are repaired as described [below](#the-v4-topology-fix).

The original [750-node v2](topologies/topology-v2-bw10.yaml) and
[100-node v3](topologies/topology-v3-bw10.yaml) remain available for smaller
runs. The diffusion benchmarks for scaled topologies are consistent original smaller topologies with a minor delta, so below we provide results only for scaled versions. All runs use the sequential engine and seed 1. The main comparison
uses fixed-size mock bodies with transactions disabled; supplementary
runs explore TCP settings and transaction traffic.

## Results

Times are milliseconds from block generation. For each block we measure
arrival across nodes, then report the median of those per-block values.
`p50` is arrival at 50% of nodes; `p95` is arrival at 95%. `stake-wtd`
weights nodes by stake, and `block max` is the median of each block's
slowest arrival. Header arrival is the start of header validation; block
arrival is receipt of the full block.

The `h` rows vary the header with an empty body; the `b` rows vary the
body with an 870 B header. `block B` includes the header. Transaction
runs list representative block sizes because bodies vary.

The three tables below use 2,685 nodes, 1,800 slots and the same 15 sizes,
with the TCP window model enabled and no transactions. Idle links start
with a small sending allowance; crossing the initial 14.6 kB window
requires an acknowledgement and causes the jump between 14 and 16 kB.

### v2: producers behind relays

Each producer connects through two dedicated relays. The wider relay
network has about 27 directed connections per node, averaged across all
nodes. This preserves the producer-to-relay paths omitted by v4.
Each row summarizes 100 blocks. [Full results](results/v2-scaled-2685-tcp.csv).

| run | header B | block B | header p50 | header p95 | block p50 | block p95 | block p95 stake-wtd | block max |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| h870 | 870 | 870 | 111 | 629 | 154 | 1007 | 941 | 1773 |
| h2500 | 2500 | 2500 | 118 | 635 | 163 | 1014 | 949 | 1780 |
| h4106 | 4106 | 4106 | 124 | 640 | 174 | 1020 | 953 | 1789 |
| h10000 | 10000 | 10000 | 147 | 663 | 207 | 1047 | 988 | 1817 |
| h14000 | 14000 | 14000 | 160 | 678 | 223 | 1064 | 1010 | 1837 |
| h16000 | 16000 | 16000 | 217 | 1075 | 298 | 1459 | 1378 | 2535 |
| h30000 | 30000 | 30000 | 263 | 1120 | 384 | 1519 | 1446 | 2602 |
| h45000 | 45000 | 45000 | 339 | 1544 | 522 | 2038 | 1933 | 3413 |
| b2000 | 870 | 2870 | 111 | 629 | 157 | 1011 | 945 | 1775 |
| b5000 | 870 | 5870 | 111 | 629 | 164 | 1017 | 950 | 1777 |
| b10000 | 870 | 10870 | 111 | 629 | 178 | 1026 | 959 | 1781 |
| b20000 | 870 | 20870 | 111 | 629 | 250 | 1427 | 1312 | 2466 |
| b40000 | 870 | 40870 | 111 | 629 | 310 | 1444 | 1345 | 2483 |
| b64000 | 870 | 64870 | 111 | 629 | 410 | 1832 | 1705 | 3165 |
| b90000 | 870 | 90870 | 111 | 629 | 501 | 1850 | 1750 | 3186 |

### v3: relay network with a slower diffusion tail

This network also places producers behind two relays, but inherits a
different connection pattern and link-delay distribution from micro-mainnet.
It has fewer connections per node (about 21) and a much slower p95 tail.
The separate latency assumptions mean that connection count alone cannot
explain the difference from v2. Each row summarizes 78 blocks.
[Full results](results/v3-scaled-2685-tcp.csv).

| run | header B | block B | header p50 | header p95 | block p50 | block p95 | block p95 stake-wtd | block max |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| h870 | 870 | 870 | 119 | 1057 | 132 | 1718 | 1648 | 1791 |
| h2500 | 2500 | 2500 | 128 | 1067 | 139 | 1725 | 1657 | 1802 |
| h4106 | 4106 | 4106 | 136 | 1082 | 147 | 1731 | 1668 | 1812 |
| h10000 | 10000 | 10000 | 156 | 1103 | 174 | 1752 | 1700 | 1854 |
| h14000 | 14000 | 14000 | 170 | 1116 | 199 | 1768 | 1721 | 1878 |
| h16000 | 16000 | 16000 | 227 | 1790 | 263 | 2440 | 2372 | 2573 |
| h30000 | 30000 | 30000 | 269 | 1836 | 411 | 2495 | 2441 | 2821 |
| h45000 | 45000 | 45000 | 344 | 2537 | 560 | 3238 | 3223 | 5690 |
| b2000 | 870 | 2870 | 119 | 1057 | 135 | 1720 | 1652 | 1793 |
| b5000 | 870 | 5870 | 119 | 1057 | 139 | 1722 | 1658 | 1795 |
| b10000 | 870 | 10870 | 119 | 1057 | 145 | 1727 | 1666 | 1819 |
| b20000 | 870 | 20870 | 119 | 1057 | 201 | 2398 | 2316 | 2503 |
| b40000 | 870 | 40870 | 119 | 1057 | 254 | 2414 | 2350 | 2519 |
| b64000 | 870 | 64870 | 119 | 1057 | 419 | 3040 | 3012 | 3201 |
| b90000 | 870 | 90870 | 119 | 1057 | 508 | 3079 | 3056 | 3234 |

### v4: direct pool connections

Each pool is a single node, with no separate relays and about 36 directed
connections per node. This removes explicit producer-to-relay hops. The
repaired link delays also differ from v2/v3; v4 has the fastest diffusion
in these runs. Each row summarizes 90 blocks.
[Full results](results/mainnet-2685-fixed-tcp.csv).

| run | header B | block B | header p50 | header p95 | block p50 | block p95 | block p95 stake-wtd | block max |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| h870 | 870 | 870 | 43 | 156 | 62 | 244 | 242 | 536 |
| h2500 | 2500 | 2500 | 52 | 166 | 73 | 259 | 253 | 557 |
| h4106 | 4106 | 4106 | 59 | 174 | 85 | 270 | 263 | 599 |
| h10000 | 10000 | 10000 | 86 | 204 | 123 | 310 | 297 | 714 |
| h14000 | 14000 | 14000 | 104 | 224 | 150 | 338 | 322 | 744 |
| h16000 | 16000 | 16000 | 120 | 326 | 189 | 532 | 481 | 1163 |
| h30000 | 30000 | 30000 | 187 | 402 | 305 | 721 | 698 | 1364 |
| h45000 | 45000 | 45000 | 272 | 599 | 452 | 1133 | 1093 | 2229 |
| b2000 | 870 | 2870 | 43 | 156 | 60 | 244 | 242 | 539 |
| b5000 | 870 | 5870 | 43 | 156 | 75 | 246 | 245 | 522 |
| b10000 | 870 | 10870 | 43 | 156 | 98 | 254 | 250 | 551 |
| b20000 | 870 | 20870 | 43 | 156 | 152 | 370 | 349 | 892 |
| b40000 | 870 | 40870 | 43 | 156 | 252 | 469 | 442 | 942 |
| b64000 | 870 | 64870 | 43 | 156 | 374 | 716 | 676 | 1384 |
| b90000 | 870 | 90870 | 43 | 156 | 465 | 838 | 799 | 1529 |

## Supplementary results

### Larger bodies up to 450 kB

A follow-up sweep tested 90, 150, 300 and 450 kB bodies on all three
2,685-node topologies, retaining the 870 B header, TCP window model and
seed 1. Each run covered 1,800 slots with transactions disabled. The
repeated 90 kB baselines matched the earlier results exactly.
[Comparison data](results/large-body-followup-20261111.comparison.csv) and
the [run manifest](results/large-body-followup-20261111.manifest.json)
record the results and reproduction commands.

Arrival times are medians of per-block p95 values. The added costs below
are differences between these medians divided by the body-size increase,
using decimal kB.

| Topology | Arrival at 450 kB | Added cost, 0–90 kB | Added cost, 90–450 kB | Cost reduction |
|---|--:|--:|--:|--:|
| v2: producers and relays | 3.482 s | 9.36 ms/kB | 4.53 ms/kB | 52% |
| v3: slower relay network | 5.014 s | 15.12 ms/kB | 5.38 ms/kB | 64% |
| v4: direct pool connections | 2.289 s | 6.59 ms/kB | 4.03 ms/kB | 39% |

Total delay continues to rise, but its average increase per kB falls.
Over the final 300–450 kB interval, the added cost is 2.8–3.3 ms/kB across
the three topologies. The decline is uneven: v4's 90–150 kB interval is
slightly steeper than its initial 0–90 kB interval. The
[interval slopes](results/large-body-followup-20261111.slopes.csv) show
why extrapolating the initial slope overestimates the measured delays.

The 100-node control supports TCP startup costs as the main explanation:
disabling the window model leaves about 1 ms/kB across both ranges.
With TCP enabled, the slowdown persists across three seeds. As sending
windows expand, subsequent waiting steps are spread over larger byte
intervals.

These mock-body receipt measurements exclude actual PQ signature
verification and do not establish a safe mainnet block size. At 450 kB,
45 of v3's 78 sampled blocks have a per-block p95 above five seconds.
The [per-block audit](results/large-body-followup-20261111.audit.json)
also confirms that the slowdown remains when restricted to blocks
received by every other node.

### v4: direct pool connections with transaction traffic

These runs use the same 2,685-node v4 topology with the TCP window model
on. The [transaction configuration](config/txs-mainnet-load.yaml) generates
one 1,500 B transaction every 333 ms. Each row summarizes 90 blocks;
transaction bodies have a median size of 90 kB. The earlier fixed-body
run is included for comparison. Times are milliseconds.
[Full results](results/mainnet-2685-fixed-tcp-txs.md).

| Workload | Header B | Median block B | Header p50 | Header p95 | Block p50 | Block p95 |
|---|--:|--:|--:|--:|--:|--:|
| Fixed 90 kB mock body, no transactions | 870 | 90870 | 43 | 156 | 465 | 838 |
| Transactions | 870 | 90870 | 43 | 156 | 372 | 589 |
| Transactions | 4106 | 94106 | 59 | 174 | 382 | 607 |
| Transactions | 10000 | 100000 | 87 | 204 | 402 | 631 |

With an 870 B header, transaction traffic reduces block arrival time by
about 20% at p50 and 30% at p95 compared with the fixed 90 kB mock body.
Traffic between blocks likely keeps TCP windows open, allowing links to
send more data without waiting for acknowledgements. In the mock-body
run, idle links start each block with a small window. Transaction bodies
also vary in size and incur processing work, so this comparison does not
isolate the TCP effect.

### v3 Micro-mainnet: TCP window model on and off

These runs use the original 100-node v3 topology to isolate the effect
of the TCP window model: with it
off, links are limited only by latency and bandwidth, and the sharp jumps
disappear. Transactions are disabled in both runs. Each row summarizes
144 blocks per setting.

| run | header B | block B | block p50, on | block p95, on | block p50, off | block p95, off |
|---|--:|--:|--:|--:|--:|--:|
| h870 | 870 | 870 | 161 | 1698 | 161 | 1698 |
| h2500 | 2500 | 2500 | 166 | 1703 | 166 | 1703 |
| h4106 | 4106 | 4106 | 171 | 1708 | 171 | 1708 |
| h10000 | 10000 | 10000 | 190 | 1727 | 190 | 1727 |
| h14000 | 14000 | 14000 | 203 | 1740 | 203 | 1740 |
| h16000 | 16000 | 16000 | 286 | 2410 | 206 | 1746 |
| h30000 | 30000 | 30000 | 320 | 2454 | 256 | 1791 |
| h45000 | 45000 | 45000 | 432 | 3154 | 322 | 1837 |
| b2000 | 870 | 2870 | 164 | 1700 | 164 | 1700 |
| b5000 | 870 | 5870 | 165 | 1702 | 165 | 1702 |
| b10000 | 870 | 10870 | 170 | 1706 | 170 | 1706 |
| b20000 | 870 | 20870 | 237 | 2376 | 185 | 1714 |
| b40000 | 870 | 40870 | 271 | 2392 | 219 | 1730 |
| b64000 | 870 | 64870 | 353 | 3038 | 261 | 1752 |
| b90000 | 870 | 90870 | 393 | 3045 | 312 | 1792 |

### v3 Micro-mainnet: with transaction traffic

This uses the same 100-node topology with the TCP window model on.
The [transaction configuration](config/txs-mainnet-load.yaml) adds one
1,500 B transaction every 333 ms, about 4.5 kB/s. Traffic between blocks
keeps the links active, and bodies contain about 90 kB of transactions.
Only the header size varies. The jump between 14 and 16 kB is much smaller
than with idle links, though larger headers still show steps.

| run | header B | block B | header p50 | header p95 | block p50 | block p95 |
|---|--:|--:|--:|--:|--:|--:|
| h870 | 870 | 90870 | 98 | 1050 | 354 | 2136 |
| h4106 | 4106 | 94106 | 110 | 1056 | 357 | 2180 |
| h10000 | 10000 | 100000 | 125 | 1066 | 372 | 2188 |
| h14000 | 14000 | 104000 | 135 | 1072 | 384 | 2228 |
| h16000 | 16000 | 106000 | 140 | 1082 | 392 | 2295 |
| h30000 | 30000 | 120000 | 203 | 1540 | 440 | 2485 |
| h45000 | 45000 | 135000 | 243 | 1718 | 499 | 2670 |

Full tables and CSV summaries are in [results](results/).

## Conclusions

Growing the header from 870 B to 4,106 B adds about 15–23 ms to median
block arrival across the three 2,685-node topologies. The added p95 cost
is 13–26 ms. Headers of a few kB therefore add little diffusion time in
these mock-body runs.

Averaged over 0–90 kB, the added body cost at p95 is 9.4 ms/kB for v2,
15.1 ms/kB for v3 and 6.6 ms/kB for v4. Mainnet historic analysis gives 7.3 ms/kB, and
dozen-devnet about 6.6–8.0 ms/kB. The simulations show a similar order of
cost. These averages include
TCP window steps; they are not constant per-kB slopes. Mainnet and devnet
also measure adoption, including processing, rather than mock-body receipt.

Absolute diffusion times depend strongly on topology and link activity.
Transaction traffic softens the idle-link TCP steps; no single simulated
arrival time should be treated as a mainnet prediction.

## How to launch

Build the pinned simulator from the repository root. This needs Git,
Rust/Cargo and Python 3; the analysis has no Python package dependencies.

```bash
git submodule update --init external/leios-tools
(cd external/leios-tools/sim-rs && cargo build --release -p sim-cli)
cd experiments/leios-praos-diffusion
```

Run a size sweep, then generate its table and CSV:

```bash
./sweep.sh topologies/topology-v2-scaled-2685-bw10.yaml 1800
CSV=results/v2-scaled-2685-tcp.csv ./table.sh topologies/topology-v2-scaled-2685-bw10.yaml > results/v2-scaled-2685-tcp.md
```

The other result sets use these commands:

```bash
# Scaled v3, same settings as the main v2/v4 comparison
./sweep.sh topologies/topology-v3-scaled-2685-bw10.yaml 1800

# Original v3, TCP window model on and off
./sweep.sh topologies/topology-v3-bw10.yaml 3000
./sweep.sh topologies/topology-v3-bw10.yaml 3000 notcp

# Repaired v4, 2,685 nodes
./sweep.sh topologies/topology-v4-mainnet-fixed-bw10.yaml 1800

# 100 nodes with transaction traffic, varying only the header
HEADERS="870 4106 10000 14000 16000 30000 45000" BODIES="" TAG=txs EXTRA=config/txs-mainnet-load.yaml ./sweep.sh topologies/topology-v3-bw10.yaml 3000
```

Pass the same topology, mode and `TAG` to [table.sh](table.sh) when
summarizing a run. For example:

```bash
./table.sh topologies/topology-v3-bw10.yaml notcp
TAG=txs ./table.sh topologies/topology-v3-bw10.yaml
```

[sweep.sh](sweep.sh) accepts `HEADERS` and `BODIES` to select sizes,
`EXTRA` for configuration overlays, and `TAG` to distinguish runs.
Compressed traces go in `runs/` and are not committed. The topology files
are ready to use. [fetch-topologies.sh](fetch-topologies.sh) rebuilds the
original topologies from pinned upstream data, or creates other bandwidth
variants with, for example, `BW=100 ./fetch-topologies.sh`.

## The v4 topology fix

The upstream v4 topology gave an implausible empty-block p95 of 40 ms.
Links below 1 ms connected 2,656 of its 2,685 nodes, creating fast paths
across almost the whole network. Comparing its latencies with the source
measurements indicated that round-trip times had been used as one-way
delays, while a fixed 0.5 ms minimum gave even some cross-country links
near-zero latency. Many node coordinates were also placeholders.

[fix-topology-v4.py](fix-topology-v4.py) resamples latencies from measured
round-trip ranges and halves them for one-way delay. It applies a minimum
based on the distance between country centres, or 1 ms otherwise, without
using the unreliable node coordinates. The repair changes only latencies;
pools, stake and connections stay the same.

The repaired topology has no sub-millisecond links. Empty-block p95 is
244 ms in the sweep above. Its direct pool connections still make it an
optimistic estimate of diffusion time; v2 and v3 retain separate producers
and relays.

## Limits

The v2/v3 expansions use [scale-topology.py](scale-topology.py) with seed 1.
They copy producer/relay groups and randomly match relay links across
copies, preserving the original delays and approximately the geographic
and stake proportions. Paths and clustering change; v2's average directed
connection count rises from 25.8 to 27.4 per node. Both inherit the upstream
latency calculation, including its final factor of eight. These are
synthetic expansions rather than fresh mainnet reconstructions. Each
scenario uses one seed, with different generated blocks across topologies.

Simulation times start at block generation; PoolTool's mainnet times start
at the slot boundary and include forging. The simulator assigns 71 ms to
forging. It models no packet loss, memory or disk delays, and CPU tasks
run in a first-in, first-out queue. Its header exchange also differs from
real ChainSync, which pushes headers. These results describe size costs
under the stated settings, rather than a calibrated replica of mainnet.
