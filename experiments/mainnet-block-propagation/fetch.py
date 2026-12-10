"""Sample mainnet blocks across body-size bins and pull PoolTool arrival data.

Step 1  Koios /blocks (free, no key needed) lists recent blocks with hash,
        height, epoch, body size and tx count.
Step 2  Blocks are grouped into body-size bins and up to --per-bin blocks
        are drawn from each bin with a fixed seed.
Step 3  For each chosen block, the public PoolTool file
        https://s3-us-west-2.amazonaws.com/data.pooltool.io/blockdata/{height // 1000}/C_{hash}.json
        is fetched. Its "rawtips" map gives, per reporting relay (pool id),
        milliseconds from slot start until that relay adopted the block.

Outputs in --out: raw/*.json (as downloaded), blocks.csv (one row per
block with size and metadata) and tips.tsv (one row per reporter record).
analyze.py consumes the last two.

Both services must be reachable; the ARC research sandbox blocks them, so
run this from an ordinary machine. Rate limits honoured: Koios 100 requests
per 10 s per IP; PoolTool is throttled to one file per 0.75 s, the same as
the Leios team's fetch.sh.

Run:  python fetch.py --blocks 20000 --per-bin 40 --skip-recent 5000 --out out
      python fetch.py --blocks 400000 --max-height 13898300 --per-bin 750 --out out20
      python fetch.py --self-test
"""

import argparse
import csv
import http.client
import json
import os
import random
import sys
import time
import urllib.error
import urllib.request

KOIOS = "https://api.koios.rest/api/v1/blocks"
POOLTOOL = "https://s3-us-west-2.amazonaws.com/data.pooltool.io/blockdata/{prefix}/C_{hash}.json"
FIELDS = ["hash", "block_height", "epoch_no", "abs_slot", "block_time", "block_size", "tx_count", "pool"]
BINS = [(0, 4), (5, 2000), (2001, 5000), (5001, 10000), (10001, 20000),
        (20001, 40000), (40001, 65536), (65537, 90112)]
PAGE = 1000


def get(url, headers=None, retries=6):
    """GET with retries on any network error (timeouts included); 403/404 return as-is."""
    req = urllib.request.Request(url, headers=headers or {})
    for attempt in range(retries):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.status, r.read()
        except urllib.error.HTTPError as e:
            if e.code in (403, 404):
                return e.code, b""
            err = e
        except (urllib.error.URLError, TimeoutError, OSError, http.client.HTTPException) as e:
            err = e
        if attempt == retries - 1:
            raise err
        wait = min(60, 3 * 2 ** attempt)
        print(f"  retry {attempt + 1}/{retries - 1} in {wait}s after {type(err).__name__}: {err}",
              file=sys.stderr)
        time.sleep(wait)


def koios_blocks(n, skip_recent, max_height, cache_path):
    """List n blocks at or below max_height (default: tip minus skip_recent),
    walking down by block height so that deep history needs no offsets.
    Pages are appended to cache_path as they arrive, and a rerun resumes
    from the lowest height already cached."""
    headers = {"Accept": "application/json"}
    token = os.environ.get("KOIOS_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    rows = []
    if os.path.exists(cache_path):
        with open(cache_path, newline="") as f:
            rows = list(csv.DictReader(f))
        print(f"  resuming: {len(rows)} blocks already listed in {cache_path}", file=sys.stderr)
    if rows:
        cursor = min(int(r["block_height"]) for r in rows)
    else:
        if max_height is None:
            status, body = get(f"{KOIOS}?select=block_height&order=block_height.desc&limit=1", headers)
            if status != 200:
                sys.exit(f"Koios returned {status} while reading the tip")
            max_height = int(json.loads(body)[0]["block_height"]) - skip_recent
        cursor = max_height + 1
    new_file = not rows
    with open(cache_path, "a", newline="") as cache:
        w = csv.DictWriter(cache, fieldnames=FIELDS)
        if new_file:
            w.writeheader()
        while len(rows) < n:
            url = (f"{KOIOS}?select={','.join(FIELDS)}&block_height=lt.{cursor}"
                   f"&order=block_height.desc&limit={min(PAGE, n - len(rows))}")
            status, body = get(url, headers)
            if status != 200:
                sys.exit(f"Koios returned {status} for {url}")
            page = json.loads(body)
            if not page:
                break
            for r in page:
                w.writerow({k: r.get(k, "") for k in FIELDS})
            cache.flush()
            rows.extend(page)
            cursor = int(page[-1]["block_height"])
            time.sleep(0.15)
            print(f"  koios: {len(rows)} blocks, down to height {cursor}", file=sys.stderr)
    return rows[:n]


def stratify(rows, per_bin, seed):
    rnd = random.Random(seed)
    chosen = []
    for lo, hi in BINS:
        pool = [r for r in rows if lo <= int(r["block_size"]) <= hi]
        rnd.shuffle(pool)
        chosen.extend(pool[:per_bin])
        print(f"  bin {lo}-{hi} B: {len(pool)} available, {min(per_bin, len(pool))} chosen",
              file=sys.stderr)
    return chosen


def parse_pooltool(doc):
    """Return [(pool_id, ms)] from a PoolTool block file; skips malformed values."""
    out = []
    for pool_id, v in (doc.get("rawtips") or {}).items():
        try:
            out.append((pool_id, int(v)))
        except (TypeError, ValueError):
            continue
    return out


def fetch_pooltool(chosen, out_dir):
    raw_dir = os.path.join(out_dir, "raw")
    os.makedirs(raw_dir, exist_ok=True)
    tips, missing = [], 0
    for i, r in enumerate(chosen, 1):
        h, height = r["hash"], int(r["block_height"])
        path = os.path.join(raw_dir, f"C_{h}.json")
        if os.path.exists(path):
            doc = json.load(open(path))
        else:
            status, body = get(POOLTOOL.format(prefix=height // 1000, hash=h))
            time.sleep(0.75)
            if status != 200 or not body:
                missing += 1
                print(f"  [{i}/{len(chosen)}] {height} no PoolTool file ({status})", file=sys.stderr)
                continue
            with open(path, "wb") as f:
                f.write(body)
            doc = json.loads(body)
        recs = parse_pooltool(doc)
        tips.extend((h, height, pid, ms) for pid, ms in recs)
        print(f"  [{i}/{len(chosen)}] {height} size {r['block_size']} reporters {len(recs)}",
              file=sys.stderr)
    return tips, missing


def write_outputs(chosen, tips, out_dir):
    with open(os.path.join(out_dir, "blocks.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=FIELDS)
        w.writeheader()
        for r in chosen:
            w.writerow({k: r.get(k, "") for k in FIELDS})
    with open(os.path.join(out_dir, "tips.tsv"), "w", newline="") as f:
        w = csv.writer(f, delimiter="\t")
        w.writerow(["hash", "block_height", "pool_id", "ms"])
        w.writerows(tips)


def self_test():
    doc = {"epoch": 538, "slot": 147290848, "rawtips": {"pool_a": 256, "pool_b": "155", "pool_c": None}}
    assert parse_pooltool(doc) == [("pool_a", 256), ("pool_b", 155)]
    rows = [{"block_size": str(s), "hash": f"h{s}", "block_height": "1"} for s in (4, 4, 100, 3000, 70000)]
    picked = stratify(rows, 1, 0)
    assert sorted(int(r["block_size"]) for r in picked) == [4, 100, 3000, 70000]
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--blocks", type=int, default=20000,
                    help="how many recent blocks to list from Koios before sampling")
    ap.add_argument("--skip-recent", type=int, default=5000,
                    help="skip this many newest blocks so PoolTool files are complete (~1 day)")
    ap.add_argument("--max-height", type=int,
                    help="start listing at this block height instead of tip minus --skip-recent")
    ap.add_argument("--per-bin", type=int, default=40)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--out", default="out")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        self_test()
        return
    os.makedirs(args.out, exist_ok=True)
    print("listing blocks from Koios", file=sys.stderr)
    rows = koios_blocks(args.blocks, args.skip_recent, args.max_height,
                        os.path.join(args.out, "koios_blocks.csv"))
    print(f"stratifying {len(rows)} blocks", file=sys.stderr)
    chosen = stratify(rows, args.per_bin, args.seed)
    print(f"fetching PoolTool files for {len(chosen)} blocks", file=sys.stderr)
    tips, missing = fetch_pooltool(chosen, args.out)
    write_outputs(chosen, tips, args.out)
    print(f"done: {len(chosen)} blocks, {len(tips)} reporter records, "
          f"{missing} blocks without PoolTool data -> {args.out}/", file=sys.stderr)


if __name__ == "__main__":
    main()
