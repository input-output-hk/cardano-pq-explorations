"""DeltaQ model of Praos block diffusion under post-quantum header sizes.

Reproduces the Praos block-diffusion model of Leios Tech Report 1 -- the
"TR1 used Cardano model" in ouroboros-leios/delta_q/models.txt -- and then
inflates the header-carrying leg of each hop according to a TCP-flight
model of message size, plus the per-hop KES verification delta measured in
experiments/pq-kes. All arithmetic is exact discrete convolution over
point masses; nothing is sampled.

The published model:

  leg latencies (seconds), one message, equal 1/3 weight per distance class
                 near    mid     far
    single MTU   0.012   0.069   0.268
    64 kB        0.024   0.143   0.531
    1 MB         0.078   0.404   1.598

  hop  = MTU-leg ->- MTU-leg ->- MTU-leg ->- 64kB-leg
         (request, header response, body request, body response)
  path = 1 hop @ 0.6%%, 2 @ 8.58%%, 3 @ 65.86%%, 4 @ 24.96%%
         (~2500 nodes, average degree 15)

Header size matters through TCP flights: the model's own data quantizes transfer
time as 1 flight for <= 1 MTU, 2 for 64 kB, 6 for 1 MB, which pins the
first-flight capacity at ~32 kB (warm connection) and doubling growth.
A cold connection (initcwnd 10, MSS 1440) carries 14,400 B in flight one.
Headers that outgrow the first flight pay one extra round trip (twice the
one-way class latency) per doubling; headers inside it pay serialization
only.

Run:  python deltaq.py [--bw-mbps 10] [--vrf-verify-ms 0] [--kes-delta-us 61]
"""

import argparse
from math import ceil, log2

R = 6  # round all times to the microsecond

# ---------------------------------------------------------------- primitives

def seq(a, b):
    """Sequential composition: convolution of two point-mass distributions."""
    out = {}
    for ta, pa in a.items():
        for tb, pb in b.items():
            t = round(ta + tb, R)
            out[t] = out.get(t, 0.0) + pa * pb
    return out


def choice(*weighted):
    """Probabilistic choice: weighted mixture of distributions."""
    total = sum(w for w, _ in weighted)
    out = {}
    for w, d in weighted:
        for t, p in d.items():
            out[t] = out.get(t, 0.0) + p * w / total
    return out


def shift(d, dt):
    """Add a deterministic delay to every atom."""
    return {round(t + dt, R): p for t, p in d.items()}


def npow(d, n):
    out = {0.0: 1.0}
    for _ in range(n):
        out = seq(out, d)
    return out


def stats(d):
    atoms = sorted(d.items())
    mean = sum(t * p for t, p in atoms)

    def pct(q):
        c = 0.0
        for t, p in atoms:
            c += p
            if c >= q - 1e-12:
                return t
        return atoms[-1][0]

    return {"mean": mean, "p50": pct(0.50), "p95": pct(0.95),
            "p99": pct(0.99), "max": atoms[-1][0]}

# ------------------------------------------------------------------- inputs

CLASSES = [0.012, 0.069, 0.268]   # one-leg latency, single-MTU message
LARGE64 = [0.024, 0.143, 0.531]   # one-leg latency, 64 kB message
HOPS = [(1, 0.006), (2, 0.0858), (3, 0.6586), (4, 0.2496)]

SMALL = {t: 1 / 3 for t in CLASSES}
BIG = {t: 1 / 3 for t in LARGE64}

MSS = 1440
COLD_WINDOW = 10 * MSS       # initcwnd 10 -> 14,400 B in flight one
WARM_WINDOW = 32 * 1024      # pinned by the model's own 64 kB / 1 MB points
TODAY_HEADER = 870
BUDGET = 5.0

# Total header size (B), label.  Sweep points are Section 5's measurement
# task; the two candidate rows are that section's non-VRF share:
# ~150 B fixed fields + KES signature + 32 B op-cert reference.
SIZES = [
    (870,   "today (Conway header)"),
    (2500,  "sweep point"),
    (2938,  "non-VRF share, LMS W=4 candidate"),
    (4106,  "non-VRF share, ML-DSA-44 candidate"),
    (5000,  "sweep point"),
    (10000, "sweep point"),
    (14400, "cold first-flight boundary"),
    (16000, "just past the cold boundary"),
    (20000, "sweep point"),
    (30000, "sweep point"),
    (43200, "cold two-flight boundary"),
    (45000, "just past the two-flight boundary"),
]

# ------------------------------------------------------------------- model

def flights(size, first_window):
    """TCP flights to deliver `size` bytes, window doubling per flight."""
    if size <= first_window:
        return 1
    return ceil(log2(size / first_window + 1))


def header_leg(size, first_window, bw_bps):
    """The header-carrying leg. At 870 B this is exactly the published
    single-MTU leg; extra flights each cost one full round trip (twice the
    one-way class latency), extra bytes cost serialization at bw_bps."""
    ser = max(0, size - TODAY_HEADER) * 8 / bw_bps
    k = flights(size, first_window)
    out = {}
    for lat in CLASSES:
        t = round(lat + (k - 1) * 2 * lat + ser, R)
        out[t] = out.get(t, 0.0) + 1 / 3
    return out


def hop_block(size, fw, bw, dv):
    """One hop of full-block diffusion (TR1 structure), header leg inflated."""
    h = seq(seq(seq(SMALL, header_leg(size, fw, bw)), SMALL), BIG)
    return shift(h, dv) if dv else h


def hop_wavefront(size, fw, bw, dv):
    """One hop of the header wavefront under diffusion pipelining: the
    header push plus validation; body fetch trails behind."""
    h = header_leg(size, fw, bw)
    return shift(h, dv) if dv else h


def diffuse(hop):
    return choice(*[(w, npow(hop, n)) for n, w in HOPS])

# ------------------------------------------------------------------- report

def table(hop_fn, fw, bw, dv):
    base = None
    rows = []
    for size, label in SIZES:
        d = diffuse(hop_fn(size, fw, bw, dv if size != TODAY_HEADER else 0.0))
        s = stats(d)
        if size == TODAY_HEADER:
            base = s
        rows.append((size, label, s,
                     {k: s[k] - base[k] for k in s} if base else None))
    return rows


def show(title, rows):
    print(f"\n### {title}\n")
    print("| header | label | mean | p50 | p95 | p99 | worst path | Δp95 | p95 of 5 s |")
    print("|---|---|---|---|---|---|---|---|---|")
    for size, label, s, d in rows:
        print(f"| {size:,} B | {label} "
              f"| {s['mean']:.3f} s | {s['p50']:.3f} s | {s['p95']:.3f} s "
              f"| {s['p99']:.3f} s | {s['max']:.3f} s "
              f"| +{d['p95']:.3f} s | {100 * s['p95'] / BUDGET:.1f}% |")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bw-mbps", type=float, default=10.0,
                    help="serialization bandwidth, Mbps (SPO minimum spec)")
    ap.add_argument("--vrf-verify-ms", type=float, default=0.0,
                    help="extra per-hop VRF verification, ms (open input)")
    ap.add_argument("--kes-delta-us", type=float, default=61.0,
                    help="per-hop KES verify delta, us (86-25 for ML-DSA-44)")
    args = ap.parse_args()

    bw = args.bw_mbps * 1e6
    dv = args.kes_delta_us * 1e-6 + args.vrf_verify_ms * 1e-3

    print("Baseline check (TR1 model, 870 B header, 64 kB body): "
          f"{stats(diffuse(hop_block(TODAY_HEADER, COLD_WINDOW, bw, 0)))}")

    for name, fw in (("cold window (initcwnd 10, 14.4 kB first flight)", COLD_WINDOW),
                     ("warm window (32 kB first flight, model-calibrated)", WARM_WINDOW)):
        show(f"Full-block diffusion — {name}", table(hop_block, fw, bw, dv))
        show(f"Header wavefront (diffusion pipelining) — {name}",
             table(hop_wavefront, fw, bw, dv))


if __name__ == "__main__":
    main()
