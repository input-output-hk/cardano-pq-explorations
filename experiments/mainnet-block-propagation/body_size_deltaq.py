"""Predicted effect of block body size on Praos diffusion, from the DeltaQ model.

Reuses the model in ../deltaq-header/deltaq.py (Leios TR1 "used Cardano"
model: one hop = request, header, body request, body; 1 to 4 hops) and
makes the body leg a function of body size instead of the fixed 64 kB
leg. Header stays at today's 870 B.

Two ways of counting the body leg are reported:

  tr1   The model's own convention: one one-way latency per TCP flight,
        with a 32 kB first flight (warm connection). At 64 kB this gives
        two flights and reproduces the published 64 kB leg to within 5 ms.
  cold  The convention deltaq.py uses for headers: a 14.4 kB first flight
        (initcwnd 10), one full round trip per extra flight, plus
        serialization of the body bytes at --bw-mbps.

Sizes are the mainnet body-size quantiles measured in
docs/research_notes/benchmarks/infrastructure.md section 1.9, plus the
TCP-window boundaries and the protocol maximum.

Run:  python body_size_deltaq.py [--bw-mbps 10]
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                "..", "deltaq-header"))
import deltaq as dq  # noqa: E402

SIZES = [
    (4,     "empty block (body = 4 B)"),
    (2549,  "median body, epochs 653-654"),
    (5198,  "mean body"),
    (13321, "p90 body"),
    (14400, "cold first-flight boundary"),
    (16000, "just past the cold boundary"),
    (33941, "p99 body (past the warm 32 kB boundary)"),
    (45000, "just past the cold two-flight boundary"),
    (65536, "TR1 model body"),
    (90112, "maxBlockBodySize"),
]


def body_leg_tr1(size):
    k = dq.flights(size, dq.WARM_WINDOW)
    return {round(k * lat, dq.R): 1 / 3 for lat in dq.CLASSES}


def body_leg_cold(size, bw_bps):
    k = dq.flights(size, dq.COLD_WINDOW)
    ser = size * 8 / bw_bps
    out = {}
    for lat in dq.CLASSES:
        t = round(lat + (k - 1) * 2 * lat + ser, dq.R)
        out[t] = out.get(t, 0.0) + 1 / 3
    return out


def hop(body_leg):
    header = dq.header_leg(dq.TODAY_HEADER, dq.COLD_WINDOW, 1e9)
    return dq.seq(dq.seq(dq.seq(dq.SMALL, header), dq.SMALL), body_leg)


def table(leg_fn):
    rows, base = [], None
    for size, label in SIZES:
        s = dq.stats(dq.diffuse(hop(leg_fn(size))))
        if base is None:
            base = s
        rows.append((size, label, s, {k: s[k] - base[k] for k in s}))
    return rows


def show(title, rows):
    print(f"\n### {title}\n")
    print("| body | label | p50 | p95 | p99 | Δp50 | Δp95 | Δp95 per kB |")
    print("|---|---|---|---|---|---|---|---|")
    for size, label, s, d in rows:
        per_kb = 1000 * d["p95"] / max(size - 4, 1) * 1000  # ms per kB
        print(f"| {size:,} B | {label} | {s['p50']:.3f} s | {s['p95']:.3f} s "
              f"| {s['p99']:.3f} s | +{1000 * d['p50']:.0f} ms "
              f"| +{1000 * d['p95']:.0f} ms | {per_kb:.1f} ms/kB |")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bw-mbps", type=float, default=10.0,
                    help="serialization bandwidth for the cold variant, Mbps")
    args = ap.parse_args()
    bw = args.bw_mbps * 1e6

    chk = dq.stats(dq.diffuse(hop(body_leg_tr1(65536))))
    ref = dq.stats(dq.diffuse(dq.hop_block(dq.TODAY_HEADER, dq.COLD_WINDOW, bw, 0)))
    print(f"Check: TR1 convention at 64 kB gives p95 {chk['p95']:.3f} s; "
          f"published-constant model gives {ref['p95']:.3f} s.")

    show("TR1 convention: warm 32 kB window, one latency per flight",
         table(body_leg_tr1))
    show(f"Cold window 14.4 kB, one RTT per extra flight, {args.bw_mbps:g} Mbps serialization",
         table(lambda s: body_leg_cold(s, bw)))


if __name__ == "__main__":
    main()
