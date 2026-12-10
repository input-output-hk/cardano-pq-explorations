"""How long pools keep one KES key, from the cached hot keys of check_opcert.py.

Reads data/blocks.csv (every block: pool, counter, time) and the hot keys
check_opcert.py cached in data/block_info_cache.jsonl (30 sampled blocks
per pool, every block for the pools listed in --full-pools). Writes:

  out/key_age.md         the headline numbers, also printed
  out/key_age_pools.csv  per pool: blocks, blocks with a known key,
                         longest span of one key between observations,
                         blocks attributed to a key older than 93 days
                         and whether that attribution is observed
                         (every block's key known) or interpolated
                         (between sampled blocks)
  data/flagged_pools.txt pools worth a full check: a hidden rotation in
                         the sampled check, or over 100 blocks without a
                         counter change (input of check_opcert.py --full-pools)
  data/random_pools.txt  --random-pools unflagged pools with at least 100
                         blocks, drawn with --seed, for a full check that
                         measures what the sample misses elsewhere

A key "spans" the time between the first and last sampled block seen with
it. Spans are lower bounds: the key may have been in use before the first
and after the last observation. A block is attributed to an old key when
it lies more than 93 days after the key was first observed and no later
than the last block seen with that key.

Run from the chain-growth folder, after check_opcert.py:
      python opcert-rotations/key_age.py
"""

import argparse
import csv
import math
import os
import random
import sys
from collections import defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from check_opcert import classify, load_cache, sample_indices  # noqa: E402

DAY = 86_400
LIFETIME = 93 * DAY          # 62 KES periods of 36 h
LARGE_POOL = 5_000           # blocks in the window


def load_blocks(path):
    """{pool: [(height, time, counter, hash)]} sorted by height."""
    by_pool = defaultdict(list)
    with open(path, newline="") as f:
        for r in csv.DictReader(f):
            by_pool[r["pool"]].append((int(r["block_height"]), int(r["block_time"]),
                                       int(r["op_cert_counter"] or 0), r["hash"]))
    for blocks in by_pool.values():
        blocks.sort()
    return by_pool


def key_runs(observed):
    """Consecutive observations with the same key: [(key, first_time, last_time, n)]."""
    runs = []
    for _, t, _, _, key in observed:
        if runs and runs[-1][0] == key:
            runs[-1][2], runs[-1][3] = t, runs[-1][3] + 1
        else:
            runs.append([key, t, t, 1])
    return runs


def analyse(by_pool, keys, per_pool):
    total_blocks = sum(len(b) for b in by_pool.values())
    rows, pools_over, pools_over_twice = [], set(), set()
    old_observed = old_interpolated = 0
    for pool, blocks in by_pool.items():
        observed = [(h, t, c, x, keys[x][0]) for h, t, c, x in blocks if x in keys]
        full = len(observed) == len(blocks)
        runs = key_runs(observed)
        longest = max((last - first for _, first, last, _ in runs), default=0)
        old = 0
        if full:
            first_seen = {}
            for _, t, _, _, key in observed:
                first_seen.setdefault(key, t)
                old += t - first_seen[key] > LIFETIME
        else:
            for _, first, last, _ in runs:
                if last - first > LIFETIME:
                    old += sum(1 for _, t, _, _ in blocks if first + LIFETIME < t <= last)
        if longest > LIFETIME:
            pools_over.add(pool)
            if longest > 2 * LIFETIME:
                pools_over_twice.add(pool)
            if full:
                old_observed += old
            else:
                old_interpolated += old
        rows.append({"pool": pool, "blocks": len(blocks), "blocks_with_known_key": len(observed),
                     "fully_checked": int(full), "longest_key_span_days": round(longest / DAY, 1),
                     "old_key_blocks": old, "attribution": "observed" if full else "interpolated"})

    # counter runs over the whole listing: a run longer than the lifetime was
    # served by more than one certificate; with one key throughout, the
    # certificates were re-issued for the same key without a counter change
    counter_runs = runs_over = hidden_inside = 0
    same_key_runs, same_key_pools, same_key_blocks, implied = 0, set(), 0, 0
    for pool, blocks in by_pool.items():
        start = 0
        for i in range(1, len(blocks) + 1):
            if i == len(blocks) or blocks[i][2] != blocks[start][2]:
                counter_runs += 1
                span = blocks[i - 1][1] - blocks[start][1]
                if span > LIFETIME:
                    runs_over += 1
                    seen = {keys[x][0] for _, _, _, x in blocks[start:i] if x in keys}
                    if len(seen) > 1:
                        hidden_inside += 1
                    elif seen:
                        same_key_runs += 1
                        same_key_pools.add(pool)
                        same_key_blocks += i - start
                        implied += math.ceil(span / LIFETIME) - 1
                start = i

    # the sampled check (per_pool evenly spaced blocks), as check_opcert.py ran it
    sampled = {pool: [(blocks[i][0], blocks[i][2], blocks[i][3]) for i in sample_indices(len(blocks), per_pool)]
               for pool, blocks in by_pool.items()}
    _, events = classify(sampled, keys)
    hidden_pools = {e[0] for e in events if e[5] == "hidden"}
    reissues = [e for e in events if e[5] == "reissue"]
    reissues_over = sum(1 for e in reissues if e[0] in pools_over)
    never_changed = {p for p, b in by_pool.items() if len(b) > 100 and len({c for _, _, c, _ in b}) == 1}
    flagged = sorted(hidden_pools | never_changed)

    blocks_over = sum(len(by_pool[p]) for p in pools_over)
    large_over = sum(1 for p in pools_over if len(by_pool[p]) > LARGE_POOL)
    fully = sum(1 for p in pools_over if len(by_pool[p]) == sum(1 for *_, x in by_pool[p] if x in keys))
    lines = [
        "# KES key age from cached hot keys\n",
        f"- pools: {len(by_pool):,}; blocks: {total_blocks:,}; blocks with a known key: "
        f"{sum(len([1 for *_, x in b if x in keys]) for b in by_pool.values()):,}",
        f"- pools that kept one key longer than 93 days between observations: {len(pools_over)} "
        f"({len(pools_over) / len(by_pool):.1%}); longer than 186 days: {len(pools_over_twice)}; "
        f"in the largest size class (over {LARGE_POOL:,} blocks): {large_over}; fully checked: {fully}",
        f"- blocks produced by those pools: {blocks_over:,} ({blocks_over / total_blocks:.1%} of all blocks)",
        f"- blocks attributed to a key older than 93 days: {old_observed + old_interpolated:,} "
        f"({(old_observed + old_interpolated) / total_blocks:.1%} of all blocks), of which "
        f"{old_observed:,} observed (every block's key known) and {old_interpolated:,} interpolated "
        f"between sampled blocks",
        f"- sampled check ({per_pool} blocks per pool): hidden rotations {sum(1 for e in events if e[5] == 'hidden')} "
        f"in {len(hidden_pools)} pools; re-issues (counter changed, key unchanged) {len(reissues):,}, "
        f"{reissues_over:,} of them from the pools above",
        f"- counter runs: {counter_runs:,}; longer than 93 days: {runs_over}; of which with a key change inside: "
        f"{hidden_inside}; with one key throughout: {same_key_runs} runs in {len(same_key_pools)} pools "
        f"({same_key_blocks:,} blocks), implying at least {implied} re-issues that changed neither key nor counter",
        f"- flagged pools (hidden rotation in the sampled check, or over 100 blocks with one counter): {len(flagged)}",
    ]
    return "\n".join(lines) + "\n", rows, flagged


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--blocks", default="data/blocks.csv")
    ap.add_argument("--cache", default="data/block_info_cache.jsonl")
    ap.add_argument("--per-pool", type=int, default=30, help="sample size check_opcert.py used")
    ap.add_argument("--out", default="out")
    ap.add_argument("--flagged", default="data/flagged_pools.txt")
    ap.add_argument("--random-pools", type=int, default=30)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--random-out", default="data/random_pools.txt")
    args = ap.parse_args()
    by_pool = load_blocks(args.blocks)
    keys = {h: (d["op_cert"], d["op_cert_counter"]) for h, d in load_cache(args.cache).items()}
    text, rows, flagged = analyse(by_pool, keys, args.per_pool)
    os.makedirs(args.out, exist_ok=True)
    with open(os.path.join(args.out, "key_age_pools.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(sorted(rows, key=lambda r: -r["longest_key_span_days"]))
    with open(os.path.join(args.out, "key_age.md"), "w") as f:
        f.write(text)
    with open(args.flagged, "w") as f:
        f.write("\n".join(flagged) + "\n")
    candidates = sorted(p for p, b in by_pool.items() if len(b) >= 100 and p not in set(flagged))
    with open(args.random_out, "w") as f:
        f.write("\n".join(random.Random(args.seed).sample(candidates, args.random_pools)) + "\n")
    print(text)


if __name__ == "__main__":
    main()
