#!/usr/bin/env python3
"""Header and block diffusion from the devnet's node logs.

Reads every <WORKING_DIR>/<node>/node.log (JSON lines from the node's
MachineFormat stdout tracer), matches each forged block to its arrival at
every other node and prints adoption-delay centiles, the block-size
distribution and the count of size-limit and bearer failures.

For each block, forged at time T0 on its producer, and each other node:

  header    first ChainSync.Client.DownloadedHeader for the block
  body      first BlockFetch.Client.CompletedBlockFetch for the block
  adopted   ChainDB.AddBlockEvent.AddedToCurrentChain with the block as tip

All three are wall-clock deltas from T0, in milliseconds, so they need the
nodes to share a clock (one machine, or NTP). Blocks that never reach a node
are counted as missing, not dropped from the statistics.

Usage: analyse.py WORKING_DIR [--json OUT] [--skip-slots N]
"""
import argparse
import glob
import hashlib
import json
import os
import statistics
import sys
from bisect import bisect_right
from collections import defaultdict
from datetime import datetime, timezone

# Size-limit failures first, then the generic bearer error (a peer resetting
# the connection after its own limit tripped shows up as MuxErrored here).
FAILURES = ("IngressQueueOverRun", "ExceededSizeLimit", "HeaderSizeTooLarge",
            "MuxErrored", "TraceForgedInvalidBlock", "InvalidSignatureOCERT",
            "InvalidKesSignatureOCERT")


def ts(s):
    # 2026-09-29T17:27:03.001869278Z: trim to microseconds for fromisoformat.
    head, _, frac = s.rstrip("Z").partition(".")
    return datetime.fromisoformat(head + "." + (frac + "000000")[:6]).replace(tzinfo=timezone.utc).timestamp()


def pct(xs, p):
    if not xs:
        return None
    xs = sorted(xs)
    k = (len(xs) - 1) * p
    lo, hi = int(k), min(int(k) + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (k - lo)


def shutdown_windows(working_dir):
    """Explicit full-stop windows, ending when the harness starts nodes again."""
    path = os.path.join(working_dir, "lifecycle.jsonl")
    if not os.path.exists(path):
        return [], []
    with open(path) as f:
        events = sorted((ts(e["at"]), e["event"])
                        for line in f if line.strip() for e in [json.loads(line)])
    return [t for t, _ in events], [event for _, event in events]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("working_dir")
    ap.add_argument("--json", help="write the raw per-(block,node) deltas here")
    ap.add_argument("--skip-slots", type=int, default=60,
                    help="ignore blocks forged in the first N slots (warm-up)")
    ap.add_argument("--from-slot", type=int, help="inclusive measurement start slot")
    ap.add_argument("--to-slot", type=int, help="inclusive measurement end slot")
    ap.add_argument("--max-blocks", type=int, help="take the first N eligible forged blocks")
    args = ap.parse_args()

    forged = {}                     # hash -> (t0, producer, slot, blockNo)
    size = {}                       # hash -> block size at the producer
    header = defaultdict(dict)      # hash -> node -> t
    body = defaultdict(dict)
    adopted = defaultdict(dict)
    failures = defaultdict(lambda: defaultdict(int))
    shutdown_failures = defaultdict(lambda: defaultdict(int))
    lifecycle_times, lifecycle_events = shutdown_windows(args.working_dir)
    nodes = []

    for log in sorted(glob.glob(os.path.join(args.working_dir, "*", "node.log"))):
        node = os.path.basename(os.path.dirname(log))
        nodes.append(node)
        with open(log) as f:
            for line in f:
                if not line.startswith("{"):
                    continue
                try:
                    m = json.loads(line)
                except json.JSONDecodeError:
                    continue
                event_index = (bisect_right(lifecycle_times, ts(m["at"])) - 1
                               if "at" in m else -1)
                during_shutdown = (event_index >= 0
                                   and lifecycle_events[event_index] == "stop")
                for word in FAILURES:
                    if word in line:
                        counts = (shutdown_failures if word == "MuxErrored"
                                  and during_shutdown else failures)
                        counts[node][word] += 1
                ns = m.get("ns", "")
                d = m.get("data", {})
                if ns == "Forge.Loop.ForgedBlock":
                    forged[d["block"]] = (ts(m["at"]), node, d["slot"], d.get("blockNo"))
                elif ns == "Forge.Loop.AdoptedBlock":
                    size[d["blockHash"]] = d.get("blockSize")
                elif ns == "ChainSync.Client.DownloadedHeader":
                    header[d["block"]].setdefault(node, ts(m["at"]))
                elif ns == "BlockFetch.Client.CompletedBlockFetch":
                    body[d["block"]].setdefault(node, ts(m["at"]))
                elif ns in ("ChainDB.AddBlockEvent.AddedToCurrentChain",
                            "ChainDB.AddBlockEvent.SwitchedToAFork"):
                    h = d.get("newtip", "").split("@")[0]
                    if h:
                        adopted[h].setdefault(node, ts(m["at"]))

    if not forged:
        sys.exit("no Forge.Loop.ForgedBlock messages found under " + args.working_dir)

    first_slot = min(s for _, _, s, _ in forged.values())
    rows = []
    missing = defaultdict(int)
    selected = []
    for h, (t0, producer, slot, bno) in sorted(forged.items(), key=lambda kv: kv[1][2]):
        if slot < first_slot + args.skip_slots:
            continue
        if args.from_slot is not None and slot < args.from_slot:
            continue
        if args.to_slot is not None and slot > args.to_slot:
            continue
        if args.max_blocks is not None and len(selected) >= args.max_blocks:
            break
        selected.append({"block": h, "slot": slot, "producer": producer,
                         "blockNo": bno, "size": size.get(h)})
        for node in nodes:
            if node == producer:
                continue
            row = {"block": h[:16], "slot": slot, "blockNo": bno, "producer": producer, "node": node,
                   "size": size.get(h)}
            for name, table in (("header", header), ("body", body), ("adopted", adopted)):
                t = table.get(h, {}).get(node)
                row[name + "_ms"] = None if t is None else round((t - t0) * 1000, 3)
                if t is None:
                    missing[name] += 1
            rows.append(row)

    blocks = {r["block"] for r in rows}
    print(f"nodes: {len(nodes)}   blocks after warm-up: {len(blocks)}   (block, node) pairs: {len(rows)}")
    sizes = [b["size"] for b in selected if b["size"]]
    if sizes:
        print(f"block size at producer (bytes): min {min(sizes)}  median {statistics.median(sizes):.0f}  max {max(sizes)}")
        med = statistics.median(sizes)
        big = [(slot, h[:16], s) for h, (t0, prod, slot, bno) in forged.items() if h in {b["block"] for b in selected}
               for s in [size.get(h)] if s and s > med * 1.5]
        if big:
            print("blocks more than 1.5x the median size:")
            for slot, h, s in sorted(big):
                print(f"  slot {slot}  {h}  {s} bytes")
    print()
    print(f"{'delta from forge (ms)':<24}{'n':>6}{'p50':>10}{'p90':>10}{'p95':>10}{'p99':>10}{'max':>10}{'missing':>9}")
    for name in ("header", "body", "adopted"):
        xs = [r[name + "_ms"] for r in rows if r[name + "_ms"] is not None]
        if xs:
            print(f"{name:<24}{len(xs):>6}{pct(xs, .5):>10.1f}{pct(xs, .9):>10.1f}{pct(xs, .95):>10.1f}{pct(xs, .99):>10.1f}{max(xs):>10.1f}{missing[name]:>9}")
        else:
            print(f"{name:<24}{0:>6}{'-':>10}{'-':>10}{'-':>10}{'-':>10}{'-':>10}{missing[name]:>9}")

    # Hop structure: producer -> own relays -> other relays -> other producers.
    def hops(r):
        p, n = r["producer"], r["node"]
        if n.startswith("relay") and n[5] == p[2]:
            return 1
        if n.startswith("relay"):
            return 2
        return 3
    print()
    print(f"{'adopted by hop count':<24}{'n':>6}{'p50':>10}{'p95':>10}{'max':>10}")
    for k in (1, 2, 3):
        xs = [r["adopted_ms"] for r in rows if hops(r) == k and r["adopted_ms"] is not None]
        if xs:
            print(f"{k} hop(s){'':<17}{len(xs):>6}{pct(xs, .5):>10.1f}{pct(xs, .95):>10.1f}{max(xs):>10.1f}")

    print()
    total = {w: sum(f.get(w, 0) for f in failures.values()) for w in FAILURES}
    if any(total.values()):
        print("failure words in logs:", ", ".join(f"{w} {n}" for w, n in total.items() if n))
        for node in nodes:
            if failures[node]:
                print(f"  {node}: " + ", ".join(f"{w} {n}" for w, n in failures[node].items()))
    else:
        print("no size-limit or operational bearer failure words in logs")

    shutdown_count = sum(f.get("MuxErrored", 0) for f in shutdown_failures.values())
    if shutdown_count:
        print(f"MuxErrored during recorded shutdown: {shutdown_count} "
              "(reported separately; not proof of cause)")
    if not lifecycle_times:
        print("no lifecycle markers: all bearer errors included in failure counts")

    if args.json:
        with open(args.json, "w") as f:
            json.dump({"rows": rows, "blocks": selected,
                       "analysis_script_sha256": hashlib.sha256(open(__file__, "rb").read()).hexdigest(),
                       "failures": {n: dict(v) for n, v in failures.items()},
                       "shutdown_failures": {n: dict(v) for n, v in shutdown_failures.items()}},
                      f, indent=1)
        print(f"wrote {args.json}")


if __name__ == "__main__":
    main()
