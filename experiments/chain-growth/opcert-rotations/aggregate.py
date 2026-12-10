"""Chain growth and KES rotation numbers from the block list.

Reads data/blocks.csv (from fetch_blocks.py) and writes to --out:

  epochs.csv     per epoch: blocks, body bytes, transactions, size
                 percentiles, active pools, rotations
  rotations.csv  every KES rotation: pool, block, epoch, old and new
                 counter, days since that pool's previous rotation
  pools.csv      per pool: blocks produced, rotations, rotation interval
  summary.md     the headline numbers, also printed

A rotation is a change of the op cert counter between two consecutive
blocks of the same pool. The first block of a pool in the window may or
may not carry a new certificate, so it is counted separately as a
"first appearance" and gives the upper bound. A new hot key under an
unchanged counter is invisible here; check_opcert.py measures those.

Run from the chain-growth folder:
      python opcert-rotations/aggregate.py
"""

import argparse
import csv
import os
import statistics
import sys
from collections import defaultdict

SLOT_SECONDS = 1
KES_PERIOD_SLOTS = 129_600          # 36 h
MAX_KES_EVOLUTIONS = 62             # mainnet: 62 periods = 93 days
SECONDS_PER_DAY = 86_400
EMPTY_BODY = 4                      # body size of a block with no transactions
PERIODS = [("early 2025", 532, 549), ("last 90 days", 637, 654)]   # the periods PQ-CHAIN-GROWTH-SUMMARY.md tables


def read_blocks(path):
    """Return rows sorted by ascending height as tuples
    (height, epoch, slot, time, size, tx_count, pool, counter)."""
    rows = []
    with open(path, newline="") as f:
        for r in csv.DictReader(f):
            rows.append((int(r["block_height"]), int(r["epoch_no"]), int(r["abs_slot"]),
                         int(r["block_time"]), int(r["block_size"]), int(r["tx_count"]),
                         r["pool"], int(r["op_cert_counter"]) if r["op_cert_counter"] else None))
    rows.sort()
    return rows


def percentile(sorted_vals, p):
    if not sorted_vals:
        return 0
    k = (len(sorted_vals) - 1) * p
    lo, hi = int(k), min(int(k) + 1, len(sorted_vals) - 1)
    return sorted_vals[lo] + (sorted_vals[hi] - sorted_vals[lo]) * (k - lo)


def detect_rotations(rows):
    """Walk blocks in chain order and record counter changes per pool.
    Returns (rotations, first_appearances, anomalies, per_pool)."""
    last = {}            # pool -> (counter, height, slot)
    last_rot = {}        # pool -> (height, slot) of previous rotation
    rotations, firsts, anomalies = [], [], []
    per_pool = defaultdict(lambda: {"blocks": 0, "first": None, "last": None, "intervals": []})
    for height, epoch, slot, t, size, txs, pool, counter in rows:
        pp = per_pool[pool]
        pp["blocks"] += 1
        pp["first"] = height if pp["first"] is None else pp["first"]
        pp["last"] = height
        if pool not in last:
            firsts.append((pool, height, epoch, slot, t, counter))
        else:
            prev_counter, prev_height, prev_slot = last[pool]
            if counter != prev_counter:
                if counter is None or prev_counter is None or counter < prev_counter or counter > prev_counter + 1:
                    anomalies.append((pool, height, prev_counter, counter))
                since_blocks = since_days = ""
                if pool in last_rot:
                    since_blocks = height - last_rot[pool][0]
                    since_days = round((slot - last_rot[pool][1]) * SLOT_SECONDS / SECONDS_PER_DAY, 2)
                    pp["intervals"].append(float(since_days))
                rotations.append((pool, height, epoch, slot, t, prev_counter, counter, since_blocks, since_days))
                last_rot[pool] = (height, slot)
        last[pool] = (counter, height, slot)
    return rotations, firsts, anomalies, per_pool


def epoch_table(rows, rotations, firsts):
    rot_by_epoch = defaultdict(int)
    for r in rotations:
        rot_by_epoch[r[2]] += 1
    first_by_epoch = defaultdict(int)
    for r in firsts:
        first_by_epoch[r[2]] += 1
    by_epoch = defaultdict(list)
    for r in rows:
        by_epoch[r[1]].append(r)
    table = []
    for epoch in sorted(by_epoch):
        blocks = by_epoch[epoch]
        sizes = sorted(b[4] for b in blocks)
        table.append({
            "epoch": epoch,
            "blocks": len(blocks),
            "empty_blocks": sum(1 for s in sizes if s <= EMPTY_BODY),
            "body_bytes": sum(sizes),
            "txs": sum(b[5] for b in blocks),
            "body_mean": round(statistics.mean(sizes), 1),
            "body_median": percentile(sizes, 0.5),
            "body_p90": round(percentile(sizes, 0.9)),
            "body_p99": round(percentile(sizes, 0.99)),
            "body_max": sizes[-1],
            "pools": len({b[6] for b in blocks}),
            "rotations": rot_by_epoch[epoch],
            "first_appearances": first_by_epoch[epoch],
            "opcert_headers": rot_by_epoch[epoch] + first_by_epoch[epoch],
            "first_slot": blocks[0][2],
            "last_slot": blocks[-1][2],
        })
    return table


def write_csv(path, header, rows):
    with open(path, "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(header)
        w.writerows(rows)


def summarize(rows, table, rotations, firsts, anomalies, per_pool):
    n_blocks = len(rows)
    n_rot = len(rotations)
    n_first = len(firsts)
    span_days = (rows[-1][2] - rows[0][2]) * SLOT_SECONDS / SECONDS_PER_DAY
    body_bytes = sum(r[4] for r in rows)
    txs = sum(r[5] for r in rows)
    intervals = sorted(r[8] for r in rotations if r[8] != "")
    lines = []
    lines.append(f"# Chain growth and KES rotations, blocks {rows[0][0]:,} to {rows[-1][0]:,}\n")
    lines.append(f"- window: epochs {rows[0][1]} to {rows[-1][1]}, {span_days:,.1f} days, "
                 f"{n_blocks:,} blocks, {txs:,} transactions, {len(per_pool):,} distinct pools")
    lines.append(f"- blocks per day: {n_blocks / span_days:,.0f}; per year: {n_blocks / span_days * 365.25:,.0f}")
    lines.append(f"- body bytes: {body_bytes / 1e9:.2f} GB total, {body_bytes / span_days / 1e6:.1f} MB/day, "
                 f"{body_bytes / span_days * 365.25 / 1e9:.1f} GB/year; mean body {body_bytes / n_blocks:,.0f} B")
    lines.append(f"- empty blocks: {sum(1 for r in rows if r[4] <= EMPTY_BODY) / n_blocks:.1%}; "
                 f"transactions per block: {txs / n_blocks:.2f}")
    lines.append("")
    lines.append("## Periods\n")
    lines.append("| period | epochs | blocks/day | body GB/yr | mean body B | txs/day | txs/block | empty |")
    lines.append("|---|---|---|---|---|---|---|---|")
    for label, lo, hi in PERIODS:
        sel = [r for r in rows if lo <= r[1] <= hi]
        if not sel:
            continue
        days = (sel[-1][2] - sel[0][2]) * SLOT_SECONDS / SECONDS_PER_DAY
        body, tx = sum(r[4] for r in sel), sum(r[5] for r in sel)
        lines.append(f"| {label} | {lo} to {hi} | {len(sel) / days:,.0f} | {body / days * 365.25 / 1e9:.1f} | "
                     f"{body / len(sel):,.0f} | {tx / days:,.0f} | {tx / len(sel):.1f} | "
                     f"{sum(1 for r in sel if r[4] <= EMPTY_BODY) / len(sel):.0%} |")
    lines.append("")
    lines.append("## KES rotations (op cert counter changes)\n")
    lines.append(f"- rotations observed: {n_rot:,}; first appearances (unknown whether new cert): {n_first:,}")
    lines.append(f"- rotations per day: {n_rot / span_days:.1f}; per pool per year: "
                 f"{n_rot / len(per_pool) / span_days * 365.25:.2f}")
    lines.append(f"- headers that would carry an op cert under the rotation-only rule: "
                 f"{n_rot / n_blocks:.3%} (rotations only) to {(n_rot + n_first) / n_blocks:.3%} "
                 f"(counting every first appearance as new)")
    if intervals:
        lines.append(f"- interval between a pool's consecutive rotations (days): "
                     f"median {percentile(intervals, 0.5):.1f}, p10 {percentile(intervals, 0.1):.1f}, "
                     f"p90 {percentile(intervals, 0.9):.1f}, max {intervals[-1]:.1f}; n = {len(intervals):,}")
        bins = [(0, 30), (30, 60), (60, 85), (85, 93), (93, 10_000)]
        hist = ", ".join(f"{lo}-{hi if hi < 10_000 else '+'} d: {sum(1 for x in intervals if lo <= x < hi) / len(intervals):.0%}"
                         for lo, hi in bins)
        lines.append(f"- interval histogram: {hist}")
        lines.append(f"  (a certificate is valid for {MAX_KES_EVOLUTIONS} KES periods of "
                     f"{KES_PERIOD_SLOTS * SLOT_SECONDS / 3600:.0f} h = "
                     f"{MAX_KES_EVOLUTIONS * KES_PERIOD_SLOTS * SLOT_SECONDS / SECONDS_PER_DAY:.0f} days)")
    if anomalies:
        lines.append(f"- ANOMALIES: {len(anomalies)} counter changes that are not +1 (first 5): {anomalies[:5]}")
    else:
        lines.append("- every observed counter change is exactly +1, as the OCERT rule requires")
    lines.append("")
    lines.append("## Per epoch (complete epochs only)\n")
    lines.append("| epoch | blocks | empty | body MB | txs | body mean B | p99 B | pools | rotations | op cert headers |")
    lines.append("|---|---|---|---|---|---|---|---|---|---|")
    for e in table[1:-1]:
        lines.append(f"| {e['epoch']} | {e['blocks']:,} | {e['empty_blocks'] / e['blocks']:.0%} | "
                     f"{e['body_bytes'] / 1e6:.0f} | {e['txs']:,} | {e['body_mean']:,.0f} | {e['body_p99']:,} | "
                     f"{e['pools']} | {e['rotations']} | {e['opcert_headers'] / e['blocks']:.2%} |")
    return "\n".join(lines) + "\n"


def run(blocks_path, out_dir):
    print(f"reading {blocks_path}", flush=True)
    rows = read_blocks(blocks_path)
    print(f"  {len(rows):,} blocks, heights {rows[0][0]:,} to {rows[-1][0]:,}", flush=True)
    gaps = [(a[0], b[0]) for a, b in zip(rows, rows[1:]) if b[0] != a[0] + 1]
    if gaps:
        print(f"  WARNING: {len(gaps)} gaps in heights, first: {gaps[:3]}", flush=True)
    rotations, firsts, anomalies, per_pool = detect_rotations(rows)
    table = epoch_table(rows, rotations, firsts)
    os.makedirs(out_dir, exist_ok=True)
    write_csv(os.path.join(out_dir, "epochs.csv"), list(table[0].keys()), [list(e.values()) for e in table])
    write_csv(os.path.join(out_dir, "rotations.csv"),
              ["pool", "block_height", "epoch", "abs_slot", "block_time", "old_counter", "new_counter",
               "chain_blocks_since_prev_rotation", "days_since_prev_rotation"], rotations)
    rot_count = defaultdict(int)
    for r in rotations:
        rot_count[r[0]] += 1
    write_csv(os.path.join(out_dir, "pools.csv"),
              ["pool", "blocks", "first_height", "last_height", "rotations", "mean_interval_days", "max_interval_days"],
              [(p, d["blocks"], d["first"], d["last"], rot_count[p],
                round(statistics.mean(d["intervals"]), 1) if d["intervals"] else "",
                max(d["intervals"]) if d["intervals"] else "")
               for p, d in sorted(per_pool.items(), key=lambda kv: -kv[1]["blocks"])])
    summary = summarize(rows, table, rotations, firsts, anomalies, per_pool)
    with open(os.path.join(out_dir, "summary.md"), "w") as f:
        f.write(summary)
    print(summary)


def self_test():
    # two pools; pool A rotates at height 4 (counter 1->2) and 7 (2->3); pool B never rotates
    rows = [
        (1, 10, 100, 0, 4, 0, "A", 1), (2, 10, 200, 0, 500, 1, "B", 7), (3, 10, 300, 0, 4, 0, "A", 1),
        (4, 11, 400, 0, 900, 2, "A", 2), (5, 11, 500, 0, 4, 0, "B", 7), (6, 11, 600, 0, 4, 0, "A", 2),
        (7, 12, 700 + 86_400, 0, 4, 0, "A", 3), (8, 12, 800 + 86_400, 0, 4, 0, "B", 7),
    ]
    rot, firsts, anomalies, per_pool = detect_rotations(rows)
    assert [(r[0], r[1], r[5], r[6]) for r in rot] == [("A", 4, 1, 2), ("A", 7, 2, 3)], rot
    assert rot[0][8] == "" and abs(rot[1][8] - (86_400 + 300) / 86_400) < 0.01
    assert len(firsts) == 2 and not anomalies
    table = epoch_table(rows, rot, firsts)
    assert [e["rotations"] for e in table] == [0, 1, 1] and table[0]["first_appearances"] == 2
    assert table[1]["body_bytes"] == 908 and table[1]["empty_blocks"] == 2
    assert percentile([1, 2, 3, 4], 0.5) == 2.5
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--blocks", default="data/blocks.csv")
    ap.add_argument("--out", default="out")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        self_test()
    else:
        run(args.blocks, args.out)


if __name__ == "__main__":
    main()
