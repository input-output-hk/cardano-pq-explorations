# deltaq-header

How much does a bigger block header slow down block propagation? This is
the analytical half of the measurement task in
[reports/PQ-PRAOS.md](../../reports/PQ-PRAOS.md) §5 (research direction
\#4), answered with the ΔQ method — the same method IOG used to set
Praos's network parameters. Method and results are written up in
[PQ-HEADER-DIFFUSION.md](PQ-HEADER-DIFFUSION.md).

```
python deltaq.py                      # the tables in the report
python deltaq.py --vrf-verify-ms 5   # extra per-hop VRF verify cost
python deltaq.py --bw-mbps 100       # different link bandwidth
```

Plain Python, no dependencies. Every distribution is a finite list of
(time, probability) points and every result is computed exactly, so runs
are deterministic and instant.

## What it is

The script reproduces the Praos block-diffusion model from Ouroboros
Leios technical report #1 (the "TR1 used Cardano model" in
[`ouroboros-leios/delta_q/models.txt`](https://github.com/input-output-hk/ouroboros-leios/blob/main/delta_q/models.txt)).
In that model, one hop between nodes is four messages (request, header,
body request, 64 kB body), each message's latency depends on distance
(same datacenter / same continent / intercontinental), and a path is 1–4
hops with weights fitted for a ~2,500-node graph. At today's 870 B
header the script evaluates exactly the model as published.

On top of that baseline it changes one thing: the size of the message
that carries the header. Headers that no longer fit into one TCP flight
pay one extra round trip per hop (see
[report §2.3](PQ-HEADER-DIFFUSION.md#23-where-header-size-matters-tcp-flights)
for what a flight is),
and all headers pay the time to push their extra bytes down the link. It
also adds the slower PQ KES verification per hop, measured in
[pq-kes/](../pq-kes/).

## How this relates to the Leios modelling

The model comes from the Leios repository; the implementation does not.
Their `delta_q` tool is an interactive web application (Rust compiled to
WebAssembly) for exploring ΔQ expressions by hand, and in its expression
language every message time is a hand-written constant — sweeping header
sizes would mean editing CDF literals for each size × window case. The
arithmetic behind those constants (flights, round trips, extra bytes) is
exactly what we need to compute, so `deltaq.py` is a new, independent
implementation of the model their files imply: the same composition
rules (convolve for "one after another", mix for "either/or"), the same
latency classes, hop structure and path weights, but with header size,
window and verify time as ordinary parameters.

## What was learned

- Header size cost is a cliff, not a slope: every header that fits the
  first TCP flight spreads at today's speed to within +34 ms at p95
  (< 1% of the 5 s budget). Both §2b candidates with the op-cert
  restructuring (2,938 B and 4,106 B before the VRF share) sit far
  below it.
- The cliff is the TCP initial window: ~14.4 kB on a cold connection,
  ~32 kB warm. Past it, every hop pays an extra round trip: p95 grows
  by +1.3 s, and the 20–30 kB drop-in-swap headers use ~84% of the
  diffusion budget. The pattern repeats at each window doubling: the
  second cliff sits at 43.2 kB cold (two flights), and just past it p95
  exceeds the 5 s budget outright.
- Subtracting the ML-DSA candidate's share from the 14.4 kB cliff
  leaves ~10 kB for the VRF proof — the threshold §5 could only guess
  at, now derived.
- Verification cost is noise at these sizes: the KES verify delta is
  +61 µs per hop, and even a +1 ms per hop VRF verify moves p95 by
  only ~3 ms.
