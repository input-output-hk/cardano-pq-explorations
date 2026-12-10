# Header diffusion under PQ sizes: a ΔQ analysis

How much does a bigger block header slow down block propagation? This is
the measurement task of [PQ-PRAOS.md](../../reports/PQ-PRAOS.md) §5 (research direction
\#4), answered here analytically with the ΔQ method — the same method IOG
used to set Praos's network parameters. We start from IOG's published
diffusion model, add our measured KES numbers from §2b, and compute the
result exactly. Every number reproduces from
`experiments/deltaq-header/deltaq.py` (plain Python, no dependencies).

Summary: header size cost is a cliff, not a
slope. Every header under ~14 kB propagates essentially as fast as
today's — including both §2b candidates, which cost additional 5–8 milliseconds
against a 5-second budget. Past ~14 kB the cost jumps by about 1.3 s at
once. The cliff sits at a TCP constant (the initial congestion window),
and subtracting our header share from it yields a size budget of ~10 kB
for the VRF proof — the threshold §5 had only guessed at.

## 1. The question

Praos is only secure if a new block reaches most of the network well
before the next block is due. On mainnet the target is ~5 s for a block
to reach 95% of stake. Today's header is ~870 B. The PQ replacements make
it bigger: with the §2b KES candidates and the op-cert restructuring, the header size becomes ~3–4 kB and the VRF proof adds an external unknown of 5–20 kB on top.
The question is what each of these sizes costs in propagation time. We
compute the cost for each size §5 names (2.5, 5, 10, 20, 30 kB) and for
the two concrete candidates.

## 2. Method

### 2.1 ΔQ in brief

ΔQ describes an outcome — here, "a block forged at slot t has reached a
random node" — as a probability distribution over completion time. Small
components (one message over one link) get measured distributions, and
larger outcomes are built by combining them: steps that happen one after
another are convolved; alternatives ("the path was 3 hops long, with
probability p") are mixed with their weights. Every distribution here is
a finite list of (time, probability) points, so the results are computed
exactly — the tables below are not simulation outputs and carry no
sampling error. The method is described in Haeri, Thompson, Davies,
Hammond, Chapman & Van Roy, *Mind Your Outcomes* (Computers 11(3), 2022),
whose case study is Cardano block diffusion itself.

### 2.2 The published baseline

The starting point is the Praos diffusion model from Ouroboros Leios
technical report #1, as recorded in the Leios repository's ΔQ tool
([`delta_q/models.txt`](https://github.com/input-output-hk/ouroboros-leios/blob/main/delta_q/models.txt),
"TR1 used Cardano model"). It says three things:

- **One hop** — one node handing a block to the next — is four messages:
  a request, the header, a body request, and the 64 kB body.
- **Each message's latency** depends on distance, with three equally
  likely classes: 12 ms (same datacenter), 69 ms (same continent),
  268 ms (intercontinental) for a small message; 24/143/531 ms for the
  64 kB body.
- **A path is 1 to 4 hops**, with weights fitted for a ~2,500-node graph
  of average degree 15: 0.6%, 8.58%, 65.86%, 24.96%.

Reproducing this model with today's 870 B header gives the baseline row
of every table: mean 1.833 s, p95 2.896 s, worst path 5.34 s. (p95 is
the time by which 95% of the network has the block — the percentile the
5 s target is stated against.) Two things are worth noting before
changing anything. First, today's p95 uses 58% of the budget; that
margin is what PQ growth spends. Second, the model's absolute worst path
(four intercontinental hops) already exceeds 5 s today — the target has
always been about the 95th percentile, not the worst case.

### 2.3 Where header size matters: TCP flights

All node-to-node traffic runs over TCP, and TCP does not put a large
message on the wire all at once. The sender transmits a limited amount —
the *congestion window* — and then has to stop and wait for
acknowledgements before sending more. One such send-and-wait cycle is
called a **flight**, and each flight costs one full round trip. A message
that fits inside the current window arrives in a single flight; a larger
message needs two or more. The window is not fixed: it starts small on a
fresh connection (10 packets ≈ 14.4 kB on stock Linux) and roughly
doubles with each flight while the transfer goes well.

The published Praos model already behaves this way. Its transfer times step
with size — a small message costs 1× the distance latency, 64 kB costs
~2×, 1 MB costs ~6× — and those steps are exactly flight counts with a
first window of ~32 kB. That is a window measured mid-transfer, on a
connection that is already warmed up. The catch is that Praos
connections are usually *not* warm: blocks arrive ~20 s apart, and Linux
shrinks the window back to its initial size after a fraction of a second
of idle (`tcp_slow_start_after_idle=1` is the default; the keep-alive
protocol's small packets do not prevent it). So we compute everything
twice: with a **cold** first flight of 14.4 kB (the realistic default)
and a **warm** one of 32 kB (what the published numbers imply).

The header-carrying message for a header of B bytes is then modeled as:

```text
legTime(B, class) = latency(class) × (1 + 2 × (flights(B) − 1))
                    + (B − 870) × 8 / bandwidth
flights(B)        = 1                       if B ≤ firstFlight
                    ⌈log₂(B/firstFlight+1)⌉ otherwise
```

Notation:

- **B** — the header size in bytes; 870 is today's header, so the
  second term counts only the extra bytes.
- **class** — the distance class of this message (§2.2): same
  datacenter, same continent, or intercontinental.
- **latency(class)** — the one-way latency of that class for a small
  message: 12, 69 or 268 ms.
- **flights(B)** — how many TCP flights the header needs.
- **firstFlight** — how many bytes the first flight can carry: 14.4 kB
  (cold) or 32 kB (warm).
- **bandwidth** — the link speed used to price the extra bytes: 10 Mbps,
  the SPO minimum spec, a deliberate lower bound (at 100 Mbps this term
  is a tenth as large).

In words: a header that fits the first flight costs the same latency as
today, plus the time to push the extra bytes down the link. A header
that does not fit pays one extra round trip per additional flight, and a
round trip is twice the one-way latency. At B = 870 the formula reduces
exactly to the published model, so every difference in the tables is
attributable to the header change alone.

### 2.4 Verification

PQ KES verification is slower than today's Ed25519 by +61 µs per hop (ML-DSA-44
candidate) or +7 µs (LMS W = 4); the worst of these is added to every
non-baseline row. The PQ VRF verification time is unknown; the script's
`--vrf-verify-ms` knob adds a per-hop cost, and §3.5 shows its scale.

### 2.5 What is computed

Two outcomes, each computed for every header size and both window
assumptions:

- **Full-block diffusion** — the published hop with the header message
  inflated. This is what the 5 s budget governs.
- **Header wavefront** — with diffusion pipelining, nodes forward a
  header after validating only the header, so the header front runs
  ahead of the bodies. This is what gates tip propagation, and what
  Peras votes and Leios certificates will inherit.

## 3. Results

### 3.1 Full-block diffusion, cold window (the conservative case)

The model's basic quantity is the time for the block to reach one
randomly chosen node. The model has no losses, so every node receives
the block eventually; the columns are different points on that timing
distribution. **mean** is the average arrival time at a node — a
per-node average, not tied to any fraction of the network reached.
**p95** and **p99** are the times by which 95% and 99% of the network
has the block; p95 is the number the 5 s target is stated against.
**worst path** is the time by which the last node has it in the model's
worst case — a four-hop path in which all sixteen messages draw the
intercontinental class. Its probability is about 6 × 10⁻⁹, so it bounds
the tail rather than describing anything typical. **Δp95** is the change
in p95 against today's header.

| header | label | mean | p95 | p99 | worst path | Δp95 | p95 of 5 s |
|---|---|---|---|---|---|---|---|
| 870 B | today (Conway header) | 1.833 s | 2.896 s | 3.388 s | 5.340 s | — | 57.9% |
| 2,500 B | size named in §5 | 1.838 s | 2.900 s | 3.393 s | 5.345 s | +0.004 s | 58.0% |
| 2,938 B | non-VRF share, LMS W=4 | 1.839 s | 2.901 s | 3.395 s | 5.347 s | +0.005 s | 58.0% |
| 4,106 B | non-VRF share, ML-DSA-44 | 1.842 s | 2.904 s | 3.399 s | 5.351 s | +0.008 s | 58.1% |
| 5,000 B | size named in §5 | 1.844 s | 2.906 s | 3.401 s | 5.353 s | +0.010 s | 58.1% |
| 10,000 B | size named in §5 | 1.857 s | 2.918 s | 3.417 s | 5.369 s | +0.022 s | 58.4% |
| 14,400 B | cold first-flight boundary | 1.868 s | 2.930 s | 3.432 s | 5.384 s | +0.034 s | 58.6% |
| 16,000 B | just past the boundary | 2.605 s | 4.154 s | 4.863 s | 7.533 s | +1.258 s | 83.1% |
| 20,000 B | size named in §5 | 2.615 s | 4.166 s | 4.874 s | 7.545 s | +1.270 s | 83.3% |
| 30,000 B | size named in §5 | 2.640 s | 4.195 s | 4.906 s | 7.577 s | +1.299 s | 83.9% |
| 43,200 B | cold two-flight boundary | 2.674 s | 4.233 s | 4.949 s | 7.620 s | +1.337 s | 84.7% |
| 45,000 B | just past the two-flight boundary | 3.411 s | 5.599 s | 6.581 s | 9.769 s | +2.703 s | 112.0% |

The shape of this table is the finding. From 870 B to 14.4 kB the cost
grows only with the time to push the extra bytes: at most +34 ms at p95,
under 1% of the budget. Then, crossing the 14.4 kB window boundary turns
the header from one flight into two, every hop pays one extra round
trip, and p95 jumps by 1.26 s within a single 1,600 B step. What matters
is not how big the header is, but which side of that boundary it lands
on.

The last two rows show the pattern repeating. Because the window doubles
with each flight, two flights carry 14.4 + 28.8 = 43.2 kB, so 43,200 B
is the last size that fits two flights. Between the boundaries the table
is flat again — the whole 16–43.2 kB plateau spans only 79 ms at p95 —
and then the step past 43.2 kB adds a third flight, another full round
trip per hop, and another 1.37 s at p95. That second jump lands at 112%
of the budget: a header past the second cliff misses the 5 s target
outright, on this model's cold paths.

Under the warm window the first cliff moves to 32 kB — past every size
§5 names, so even a 30 kB header then costs only +78 ms at p95. The two
largest rows sit beyond 32 kB even warm, and pay the familiar two-flight
price (+1.34 s at p95). But warm is an assumption about how every
relay's operating system is tuned, not about the protocol (§3.6).

### 3.2 The candidates

The two §2b KES candidates with the op-cert restructuring — the migration
plan's actual proposal — are the 2,938 B and 4,106 B rows. They cost +5
and +8 ms at p95. That is noise: diffusion cannot tell the two apart,
so the KES choice can be made purely on the §2b criteria (assumptions,
signer state, boundary cost). It also settles the LMS W = 8 fallback,
whose only purpose was to buy a smaller header at the price of slower
verification: everything on the plateau costs the same, so the fallback
buys nothing with respect to diffusion time (still might be valuable to save blockchain space).

### 3.3 The VRF budget

The distance from our header share to the cliff is the room left for the
VRF. On the cold window: 14,400 − 4,106 = **10.3 kB** on top of the
ML-DSA-44 candidate (11.5 kB on the LMS one) for VRF key, output and
proof together. This derives the ~10 kB threshold that §5 option 2 could
only state as folklore: it is the initial congestion window minus our
share. The message to the VRF track is correspondingly simple: a proof
that keeps the whole header under ~14 kB costs nothing measurable; one
that lands it at 16–30 kB costs ~25 percentage points of the diffusion
budget on cold paths; only past that is the header split of option 2
worth its complexity.

### 3.4 Header wavefront (diffusion pipelining)

| header | cold window p95 | Δp95 | warm window p95 | Δp95 |
|---|---|---|---|---|
| 870 B | 0.804 s | — | 0.804 s | — |
| 2,938 B | 0.809 s | +0.005 s | 0.809 s | +0.005 s |
| 4,106 B | 0.812 s | +0.008 s | 0.812 s | +0.008 s |
| 10,000 B | 0.826 s | +0.022 s | 0.826 s | +0.022 s |
| 14,400 B | 0.837 s | +0.033 s | 0.837 s | +0.033 s |
| 16,000 B | 2.448 s | +1.644 s | 0.840 s | +0.036 s |
| 30,000 B | 2.482 s | +1.678 s | 0.874 s | +0.070 s |

Same story, sharper cliff: header-only propagation is almost entirely
round-trip time, so the extra flight triples p95 instead of adding 40%.
Peras votes and Leios certificates will travel the same kind of path, so
this generalizes to a design rule worth stating once: **every
consensus-critical message should fit one TCP flight — ~14 kB cold.**

### 3.5 Verification

The KES verification delta (+61 µs per hop at worst) moves the end
result by under 0.3 ms: invisible. A hypothetical PQ VRF verify of
+1 ms per hop adds ~3 ms at p95; even +10 ms per hop adds only ~33 ms.
Diffusion therefore puts no meaningful ceiling on verification cost. The
places where verify time does bind are elsewhere: syncing from genesis
(millions of headers; §3 stage 3 of the migration plan) and CPU load on
validating nodes, neither of which this model captures.

### 3.6 The operational lever

The whole difference between the cold and warm tables is one Linux
setting: `net.ipv4.tcp_slow_start_after_idle=0` stops the window from
shrinking between blocks, moving the cliff from 14.4 kB to 32 kB or
beyond. It is tempting to buy header room this way, and SPO tuning
guides already recommend the setting. But it is a per-host setting on
~3,000 independently run relays, the default is the bad value, and no
protocol rule can observe or enforce it. Treat it as hardening, not
headroom: design to the cold window, keep warm as margin.

## 4. Limitations

1. **Model vintage.** The hop-count weights were fitted for ~2,500 nodes
   at degree 15; mainnet has grown and P2P valencies differ. This shifts
   path lengths somewhat, but not the plateau-and-cliff shape.
2. **Body size.** The model carries a 64 kB body; mainnet allows
   90,112 B. The baseline is slightly optimistic in absolute terms, but
   the deltas attach to the header only and are unaffected.
3. **No loss, no load.** The model has no packet loss and no congestion.
   Loss interacts with size (more packets, more exposure, and a lost
   packet costs a retransmission timeout), so the cliff is likely
   sharper in practice, not softer. This is the main thing for the
   simulation half of direction #4 to measure.
4. **Distance classes.** The model draws each message's distance class
   independently within a hop; a later variant makes a hop wholly
   near/mid/far. Correlation fattens the tails a little; it is a
   one-line swap in the script.
5. **Flight arithmetic.** The exact cold boundary depends on packet size
   (14.4–14.6 kB) and on the initial-window setting (10 on stock Linux).
   Neither moves the boundary's order of magnitude.
6. **Protocol limits.** Chain-sync's `MsgRollForward` does carry the
   full header, so the model inflates the right message — but the
   `max_bh_size` protocol parameter (1,100 B today) and the
   mini-protocol codec limits must be raised for any PQ header. This
   analysis assumes that change; it does not evaluate it.
7. **Analytical, not empirical.** This is the published model plus TCP
   arithmetic. It locates boundaries and prices options; it does not
   certify mainnet behavior. The testnet/simulation measurement remains
   the confirmation step, now with three concrete hypotheses: the flat
   plateau, the cliffs at 14–16 kB and 43–45 kB cold, and their move to
   32 kB and beyond warm.

## 5. What this settles

§5 ranked three options; this analysis prices them. Option 1 (shrink
what we own) puts both candidates on the flat plateau at +5–8 ms, so
nothing more drastic is justified unless the VRF proof alone exceeds
~10 kB. Option 2 (split the header) now has a derived trigger instead of
a guessed one. Option 3 (slow the chain down) has no case on this
evidence: even the 30 kB drop-in stays inside the budget at p95, though
at 84% of it — margin §5 was right to call unacceptable. The §2b KES
recommendation stands, now propagation-priced: take either candidate,
drop the W = 8 fallback, and spend the freed attention on the VRF proof
size — the only term that can still push the header over the cliff.

## References

- [PQ-PRAOS.md](../../reports/PQ-PRAOS.md) §2b (KES candidates, measured), §5 (header
  budget, options), research direction #4.
- `experiments/deltaq-header/deltaq.py` — the model; `experiments/pq-kes/`
  — the measured KES sizes and verify times.
- Leios ΔQ models: [ouroboros-leios/delta_q/models.txt](https://github.com/input-output-hk/ouroboros-leios/blob/main/delta_q/models.txt)
  ("TR1 used Cardano model", hop weights, latency classes); the tool's
  [README](https://github.com/input-output-hk/ouroboros-leios/blob/main/delta_q/README.md)
  for the 2,500-node/degree-15 provenance of the hop distribution.
- Haeri, Thompson, Davies, Hammond, Chapman, Van Roy: *Mind Your
  Outcomes: The ΔQSD Paradigm for Quality-Centric Systems Development*,
  Computers 11(3):45, 2022 — the ΔQ method and the original Cardano
  diffusion case study.
- Δp ≈ 5 s parameterization: [IOG, network evolution post](https://www.iog.io/news/slow-and-steady-wins-the-race-network-evolution-for-network-growth);
  [cardano-node #2476](https://github.com/input-output-hk/cardano-node/pull/2476).
- TCP initial window: RFC 6928; idle-window decay:
  `tcp_slow_start_after_idle`, Linux `ip-sysctl` documentation.
