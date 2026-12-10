#!/usr/bin/env python3
"""Diffusion statistics from a sim-cli JSONL trace of a Praos-only run.

For every ranking block: time from generation to (a) header arrival at each
node, taken from the CpuTaskScheduled event of task type ValRH, and (b) full
block arrival, taken from RBReceived. Reports per-block quantiles across
nodes, then the median over blocks, both unweighted and stake weighted.

usage: analyze.py TRACE.jsonl[.gz] TOPOLOGY.yaml [--label L] [--until SECONDS]
       analyze.py --self-test

--until excludes events at or after a known simulation stop time, including
actor shutdown events that can otherwise move the last-block cutoff.
--self-test checks this behaviour with a small synthetic trace.
"""
import gzip
import json
import statistics
import sys


def open_any(path):
    return gzip.open(path, "rt") if path.endswith(".gz") else open(path)


def quantile(values, q, weights=None):
    if not values:
        return float("nan")
    if weights is None:
        s = sorted(values)
        k = q * (len(s) - 1)
        lo, hi = int(k), min(int(k) + 1, len(s) - 1)
        return s[lo] + (s[hi] - s[lo]) * (k - lo)
    pairs = sorted(zip(values, weights))
    total = sum(weights)
    acc = 0.0
    for v, w in pairs:
        acc += w
        if acc >= q * total:
            return v
    return pairs[-1][0]


def load_stake(topo_path):
    """Node name -> stake. v2/v3 topologies are JSON-style YAML; v4 is
    block-style, which is read with a two-line regex since only the node
    names and stakes are needed (no PyYAML dependency)."""
    text = open(topo_path).read()
    try:
        nodes = json.loads(text)["nodes"]
        return {n: float(v.get("stake") or 0) for n, v in nodes.items()}
    except json.JSONDecodeError:
        import re
        stake, node = {}, None
        for line in text.splitlines():
            m = re.match(r"^  (\S+):\s*$", line)
            if m:
                node = m.group(1)
                stake[node] = 0.0
                continue
            m = re.match(r"^    stake:\s*(\d+)", line)
            if m and node:
                stake[node] = float(m.group(1))
        return stake


def main():
    args = sys.argv[1:]
    label = ""
    if "--label" in args:
        i = args.index("--label")
        label = args[i + 1]
        del args[i:i + 2]
    until = None
    if "--until" in args:
        i = args.index("--until")
        until = float(args[i + 1])
        del args[i:i + 2]
    trace, topo_path = args[0], args[1]

    stake = load_stake(topo_path)
    total_stake = sum(stake.values())
    n_nodes = len(stake)

    generated = {}      # block id -> (time, slot, header_bytes, size_bytes)
    gen_order = []      # (time, id), for attributing ValRH events
    body_arrival = {}   # id -> {node: time}
    valrh = []          # (time, node)

    with open_any(trace) as f:
        for line in f:
            ev = json.loads(line)
            t = ev["time_s"]
            if until is not None and t >= until:
                continue
            m = ev["message"]
            typ = m.get("type")
            if typ == "RBGenerated":
                generated[m["id"]] = (t, m["slot"], m["header_bytes"], m["size_bytes"])
                gen_order.append((t, m["id"]))
            elif typ == "RBReceived":
                d = body_arrival.setdefault(m["id"], {})
                r = m["recipient"]
                if r not in d or t < d[r]:
                    d[r] = t
            elif typ == "CpuTaskFinished" and m.get("task_type") == "ValRH":
                # Patched simulator: `extra` holds the block id. Arrival is
                # when the task was scheduled, i.e. finish minus wall time.
                bid = m.get("extra") or None
                valrh.append((t - m["wall_time_s"], m["task"]["node"], bid))

    # Attribute each ValRH event to the latest block generated before it.
    gen_order.sort()
    import bisect
    gen_times = [g[0] for g in gen_order]
    header_arrival = {}
    # The patched `extra` field is "<slot>-<numeric node index>", while
    # RBGenerated ids are "<slot>-<node name>". Match on slot; skip the rare
    # slots with two blocks (slot battles).
    by_slot = {}
    for bid in generated:
        by_slot.setdefault(bid.split("-")[0], []).append(bid)
    for t, node, bid in valrh:
        if bid is None:  # unpatched simulator: fall back to nearest block
            i = bisect.bisect_right(gen_times, t) - 1
            if i < 0:
                continue
            bid = gen_order[i][1]
        else:
            cands = by_slot.get(bid.split("-")[0], [])
            if len(cands) != 1:
                continue
            bid = cands[0]
        d = header_arrival.setdefault(bid, {})
        if node not in d:  # first header arrival counts
            d[node] = t

    rows = []
    for bid, (t0, slot, hb, sb) in generated.items():
        if t0 > max(gen_times) - 30:   # skip blocks near the end of the run
            continue
        h = header_arrival.get(bid, {})
        b = body_arrival.get(bid, {})
        rows.append({
            "id": bid, "t0": t0, "header_bytes": hb, "size_bytes": sb,
            "h_cov": len(h) / n_nodes, "b_cov": len(b) / n_nodes,
            "h_p50": quantile([v - t0 for v in h.values()], 0.5),
            "h_p95": quantile([v - t0 for v in h.values()], 0.95),
            "b_p50": quantile([v - t0 for v in b.values()], 0.5),
            "b_p95": quantile([v - t0 for v in b.values()], 0.95),
            "b_p95_stake": quantile([v - t0 for n, v in b.items() if stake[n] > 0],
                                    0.95, [stake[n] for n in b if stake[n] > 0]),
            "b_max": max((v - t0 for v in b.values()), default=float("nan")),
        })

    if not rows:
        print("no blocks"); return
    def med(k):
        vals = [r[k] for r in rows if r[k] == r[k]]  # drop NaN
        return statistics.median(vals) if vals else float("nan")
    hb = rows[0]["header_bytes"]; sb = statistics.median(r["size_bytes"] for r in rows)
    print(f"{label or trace}: {len(rows)} blocks, header {hb} B, block {sb:.0f} B, "
          f"{n_nodes} nodes ({sum(1 for s in stake.values() if s > 0)} with stake)")
    print(f"  coverage: header {med('h_cov'):.3f}  body {med('b_cov'):.3f}")
    print(f"  header arrival  p50 {med('h_p50')*1000:7.0f} ms   p95 {med('h_p95')*1000:7.0f} ms")
    print(f"  block arrival   p50 {med('b_p50')*1000:7.0f} ms   p95 {med('b_p95')*1000:7.0f} ms   "
          f"p95(stake) {med('b_p95_stake')*1000:7.0f} ms   max {med('b_max')*1000:7.0f} ms")
    if "--csv" in sys.argv:
        print("label,blocks,header_bytes,size_bytes,h_p50,h_p95,b_p50,b_p95,b_p95_stake,b_max")
        print(f"{label},{len(rows)},{hb},{sb:.0f},{med('h_p50'):.4f},{med('h_p95'):.4f},"
              f"{med('b_p50'):.4f},{med('b_p95'):.4f},{med('b_p95_stake'):.4f},{med('b_max'):.4f}")


def self_test():
    """Check that a shutdown event cannot change the retained sample."""
    import csv
    import io
    from pathlib import Path
    import subprocess
    import tempfile

    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        topology = root / "topology.yaml"
        topology.write_text(json.dumps({"nodes": {"peer": {"stake": 1}}}))

        def block(time, slot):
            return [
                {"time_s": time, "message": {
                    "type": "RBGenerated", "id": str(slot), "slot": slot,
                    "header_bytes": 870, "size_bytes": 870,
                }},
                {"time_s": time + 0.2, "message": {
                    "type": "RBReceived", "id": str(slot), "recipient": "peer",
                }},
            ]

        def analyze(events, *options):
            trace = root / "trace.jsonl"
            trace.write_text("".join(json.dumps(e) + "\n" for e in events))
            result = subprocess.run(
                [sys.executable, str(Path(__file__).resolve()), str(trace),
                 str(topology), "--label", "test", "--csv", *options],
                check=True, capture_output=True, text=True,
            )
            return next(csv.DictReader(io.StringIO(
                "\n".join(result.stdout.splitlines()[-2:])
            )))

        clean = block(1, 1) + block(40, 40) + block(62, 62)
        expected = analyze(clean)
        # A future-slot block at shutdown moves the cutoff from 32s to 50s.
        contaminated = clean + block(80, 100)
        if expected["blocks"] != "1" or analyze(contaminated)["blocks"] != "2":
            raise AssertionError("fixture did not reproduce the shutdown cutoff issue")
        if analyze(contaminated, "--until", "80") != expected:
            raise AssertionError("--until did not preserve the original sample and results")
    print("Shutdown cutoff self-test passed.")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    else:
        main()
