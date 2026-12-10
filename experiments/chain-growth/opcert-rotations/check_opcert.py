"""Check how often a pool changes its KES key without changing the counter.

aggregate.py counts a rotation only when the op cert counter changes, but
the protocol also accepts a new hot key under the old counter. Koios
/block_info returns the hot key of each block, so this script takes up to
--per-pool evenly spaced blocks of every pool, fetches their hot keys, and
compares consecutive samples:

  normal   counter changed and key changed
  hidden   key changed, counter did not     (missed by aggregate.py)
  reissue  counter changed, key did not
  none     no change

A hidden rotation that is reverted between two samples goes unnoticed, so
the hidden count is a lower bound; raise --per-pool for a finer check.
About 900 requests at the default 30 blocks per pool. Responses are
cached, so a rerun only fetches what is missing.

Run from the chain-growth folder:
      python opcert-rotations/check_opcert.py
      python opcert-rotations/check_opcert.py --full-pools data/flagged_pools.txt   # every block of listed pools
"""

import argparse
import csv
import json
import os
import sys
import time
import urllib.error
import urllib.request
from collections import defaultdict

KOIOS = "https://api.koios.rest/api/v1/block_info?select=hash,op_cert,op_cert_counter"
BATCH = 70
SLEEP = 0.12


def sample_indices(n, k):
    """k evenly spaced indices into range(n), first and last always included."""
    if n <= k:
        return list(range(n))
    return sorted({round(i * (n - 1) / (k - 1)) for i in range(k)})


def choose_blocks(blocks_path, per_pool, full_pools=frozenset()):
    """Return {pool: [(height, counter, hash), ...]} for the sampled blocks.
    Pools in full_pools get every block; when full_pools is given, only those
    pools are returned."""
    by_pool = defaultdict(list)
    with open(blocks_path, newline="") as f:
        for r in csv.DictReader(f):
            by_pool[r["pool"]].append((int(r["block_height"]), int(r["op_cert_counter"] or 0), r["hash"]))
    chosen = {}
    for pool, blocks in by_pool.items():
        if full_pools and pool not in full_pools:
            continue
        blocks.sort()
        idx = range(len(blocks)) if pool in full_pools else sample_indices(len(blocks), per_pool)
        chosen[pool] = [blocks[i] for i in idx]
    return chosen


def load_cache(path):
    cache = {}
    if os.path.exists(path):
        with open(path) as f:
            for line in f:
                d = json.loads(line)
                cache[d["hash"]] = d
    return cache


def post(hashes, headers, retries=8):
    body = json.dumps({"_block_hashes": hashes}).encode()
    for attempt in range(retries):
        try:
            req = urllib.request.Request(KOIOS, data=body, headers=headers)
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            if e.code < 500 and e.code != 429:
                sys.exit(f"Koios returned HTTP {e.code}: {e.read()[:300]!r}")
            err = e
        except (urllib.error.URLError, TimeoutError, OSError) as e:
            err = e
        wait = min(120, 3 * 2 ** attempt)
        print(f"  retry {attempt + 1}/{retries - 1} in {wait}s after {type(err).__name__}: {err}", flush=True)
        time.sleep(wait)
    raise err


def fetch_missing(chosen, cache_path, headers):
    cache = load_cache(cache_path)
    missing = [h for blocks in chosen.values() for _, _, h in blocks if h not in cache]
    batches = [missing[i:i + BATCH] for i in range(0, len(missing), BATCH)]
    print(f"{sum(len(b) for b in chosen.values()):,} sampled blocks from {len(chosen):,} pools; "
          f"{len(cache):,} cached, {len(missing):,} to fetch in {len(batches):,} requests", flush=True)
    t0 = time.time()
    with open(cache_path, "a") as f:
        for i, batch in enumerate(batches, 1):
            for d in post(batch, headers):
                rec = {"hash": d["hash"], "op_cert": d["op_cert"], "op_cert_counter": d["op_cert_counter"]}
                f.write(json.dumps(rec) + "\n")
                cache[d["hash"]] = rec
            f.flush()
            elapsed = time.time() - t0
            print(f"  batch {i:,}/{len(batches):,}  {elapsed:4.0f}s elapsed  ETA {(len(batches) - i) * elapsed / i:4.0f}s",
                  flush=True)
            time.sleep(SLEEP)
    return cache


def classify(chosen, keys):
    """keys: {hash: (op_cert, counter)}. Returns per-pool transition counts and a flat list of events."""
    counts = defaultdict(lambda: defaultdict(int))
    events = []
    for pool, blocks in chosen.items():
        prev = None
        for height, counter, h in blocks:
            key, kcounter = keys[h]
            if prev is not None:
                pkey, pcounter, pheight = prev
                kind = ("normal" if key != pkey and kcounter != pcounter else
                        "hidden" if key != pkey else
                        "reissue" if kcounter != pcounter else "none")
                counts[pool][kind] += 1
                if kind != "none":
                    events.append((pool, pheight, height, pcounter, kcounter, kind))
            prev = (key, kcounter, height)
    return counts, events


def report(counts, events, per_pool):
    totals = defaultdict(int)
    for c in counts.values():
        for k, v in c.items():
            totals[k] += v
    pools_hidden = sum(1 for c in counts.values() if c["hidden"])
    lines = [f"# Hot-key spot check ({per_pool} sampled blocks per pool, {len(counts):,} pools)\n",
             f"- transitions between consecutive sampled blocks: {sum(totals.values()):,}",
             f"- normal rotations (counter and key change): {totals['normal']:,}",
             f"- hidden rotations (key changes, counter unchanged): {totals['hidden']:,} in {pools_hidden:,} pools",
             f"- re-issues (counter changes, key unchanged): {totals['reissue']:,}",
             f"- no change: {totals['none']:,}"]
    visible = totals["normal"] + totals["reissue"]
    if visible:
        lines.append(f"- hidden as a share of counter-visible rotations in this sample: {totals['hidden'] / visible:.1%}")
    return "\n".join(lines) + "\n"


def self_test():
    assert sample_indices(3, 5) == [0, 1, 2]
    assert sample_indices(100, 5) == [0, 25, 50, 74, 99]
    chosen = {"A": [(1, 1, "a1"), (2, 1, "a2"), (3, 2, "a3"), (4, 2, "a4")], "B": [(1, 5, "b1"), (2, 6, "b2")]}
    keys = {"a1": ("k1", 1), "a2": ("k2", 1), "a3": ("k3", 2), "a4": ("k3", 2), "b1": ("kb", 5), "b2": ("kb", 6)}
    counts, events = classify(chosen, keys)
    assert dict(counts["A"]) == {"hidden": 1, "normal": 1, "none": 1}, dict(counts["A"])
    assert dict(counts["B"]) == {"reissue": 1}
    assert [e[5] for e in events] == ["hidden", "normal", "reissue"]
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--blocks", default="data/blocks.csv")
    ap.add_argument("--per-pool", type=int, default=30)
    ap.add_argument("--cache", default="data/block_info_cache.jsonl")
    ap.add_argument("--out", default="out")
    ap.add_argument("--full-pools", help="file with one pool id per line: fetch every block of these "
                    "pools and nothing else (exact count for flagged pools)")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        self_test()
        return
    full = frozenset(l.strip() for l in open(args.full_pools) if l.strip()) if args.full_pools else frozenset()
    headers = {"Content-Type": "application/json", "Accept": "application/json"}
    if os.environ.get("KOIOS_TOKEN"):
        headers["Authorization"] = f"Bearer {os.environ['KOIOS_TOKEN']}"
    chosen = choose_blocks(args.blocks, args.per_pool, full)
    os.makedirs(os.path.dirname(args.cache) or ".", exist_ok=True)
    cache = fetch_missing(chosen, args.cache, headers)
    keys = {h: (d["op_cert"], d["op_cert_counter"]) for h, d in cache.items()}
    counts, events = classify(chosen, keys)
    os.makedirs(args.out, exist_ok=True)
    tag = "_full" if full else ""
    with open(os.path.join(args.out, f"opcert_check{tag}_events.csv"), "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["pool", "from_height", "to_height", "from_counter", "to_counter", "kind"])
        w.writerows(events)
    text = report(counts, events, "all" if full else args.per_pool)
    with open(os.path.join(args.out, f"opcert_check{tag}.md"), "w") as f:
        f.write(text)
    print(text)


if __name__ == "__main__":
    main()
