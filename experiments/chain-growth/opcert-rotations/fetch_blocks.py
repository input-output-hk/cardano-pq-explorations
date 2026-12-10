"""Download the list of mainnet blocks from Koios into a CSV.

One row per block: hash, height, epoch, slot, time, body size (header not
included), transaction count, pool, op cert counter, VRF key. Pages
through Koios /blocks 1,000 blocks at a time, newest first, and prints a
progress line after every page. Stop it any time: a rerun continues from
where the file ends.

Default range: 2025-01-01 (block 11,292,758) to the tip minus 100 blocks.
About 2.66 M blocks, 2,656 requests, 0.6 GB, 45 minutes. No API key needed.

Run from the chain-growth folder (data/ lives there):
      python opcert-rotations/fetch_blocks.py
      python opcert-rotations/fetch_blocks.py --from-height 4490511   # back to Shelley
"""

import argparse
import csv
import http.client
import json
import os
import sys
import time
import urllib.error
import urllib.request

KOIOS = "https://api.koios.rest/api/v1/blocks"
FIELDS = ["hash", "block_height", "epoch_no", "abs_slot", "block_time", "block_size",
          "tx_count", "pool", "op_cert_counter", "vrf_key"]
PAGE = 1000
FIRST_BLOCK_2025 = 11_292_758  # first block of 2025-01-01 UTC, epoch 531
SAFETY_MARGIN = 100  # newest blocks skipped so no listed block can be rolled back
SLEEP = 0.12  # Koios: 100 requests per 10 s per IP


def get(url, headers, retries=8):
    """GET with exponential backoff on network errors and 5xx/429."""
    req = urllib.request.Request(url, headers=headers)
    for attempt in range(retries):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.status, r.read()
        except urllib.error.HTTPError as e:
            if e.code < 500 and e.code != 429:
                sys.exit(f"Koios returned HTTP {e.code} for {url}\n{e.read()[:300]!r}")
            err = e
        except (urllib.error.URLError, TimeoutError, OSError, http.client.HTTPException) as e:
            err = e
        if attempt == retries - 1:
            raise err
        wait = min(120, 3 * 2 ** attempt)
        print(f"  retry {attempt + 1}/{retries - 1} in {wait}s after {type(err).__name__}: {err}",
              flush=True)
        time.sleep(wait)


def koios_headers():
    h = {"Accept": "application/json"}
    token = os.environ.get("KOIOS_TOKEN")
    if token:
        h["Authorization"] = f"Bearer {token}"
    return h


def tip_height(headers):
    """Current chain tip from /tip. Falls back to the newest block with a
    height in /blocks, since the very newest rows can have a null height."""
    status, body = get(KOIOS.replace("/blocks", "/tip"), headers)
    tip = json.loads(body)
    if tip and tip[0].get("block_height") is not None:
        return int(tip[0]["block_height"])
    status, body = get(f"{KOIOS}?select=block_height&block_height=not.is.null"
                       f"&order=block_height.desc.nullslast&limit=1", headers)
    return int(json.loads(body)[0]["block_height"])


def lowest_height_in(path):
    """Lowest block height already written, read from the file's tail.
    Rows are written in descending height, so the last complete row holds it."""
    size = os.path.getsize(path)
    with open(path, "rb") as f:
        f.seek(max(0, size - 4096))
        tail = f.read().decode().splitlines()
    for line in reversed(tail):
        parts = line.split(",")
        if len(parts) == len(FIELDS) and parts[1].isdigit():
            return int(parts[1])
    return None


def fetch(from_height, to_height, out, headers):
    new_file = not os.path.exists(out) or os.path.getsize(out) == 0
    cursor = to_height + 1
    if not new_file:
        low = lowest_height_in(out)
        if low is not None:
            cursor = low
            print(f"resuming: {out} already reaches down to height {low}", flush=True)
    total_pages = max(0, (cursor - from_height + PAGE - 1) // PAGE)
    print(f"listing heights {cursor - 1} down to {from_height}: "
          f"{cursor - from_height:,} blocks, {total_pages:,} requests", flush=True)
    t0 = time.time()
    pages = rows = 0
    with open(out, "a", newline="") as f:
        w = csv.writer(f)
        if new_file:
            w.writerow(FIELDS)
        while cursor > from_height:
            limit = min(PAGE, cursor - from_height)
            url = (f"{KOIOS}?select={','.join(FIELDS)}&block_height=lt.{cursor}"
                   f"&block_height=gte.{from_height}&order=block_height.desc&limit={limit}")
            status, body = get(url, headers)
            page = json.loads(body)
            if not page:
                print("Koios returned an empty page; stopping", flush=True)
                break
            heights = [int(r["block_height"]) for r in page]
            if heights[0] != cursor - 1 or heights != list(range(heights[0], heights[0] - len(heights), -1)):
                print(f"  WARNING: non-contiguous heights in page starting at {cursor - 1}: "
                      f"got {heights[0]}..{heights[-1]} ({len(heights)} rows)", flush=True)
            for r in page:
                w.writerow([r.get(k, "") if r.get(k) is not None else "" for k in FIELDS])
            f.flush()
            cursor = heights[-1]
            pages += 1
            rows += len(page)
            elapsed = time.time() - t0
            eta = (total_pages - pages) * elapsed / pages
            print(f"  page {pages:,}/{total_pages:,}  height {cursor:,}  epoch {page[-1]['epoch_no']}  "
                  f"{rows:,} rows  {elapsed:5.0f}s elapsed  ETA {eta:5.0f}s", flush=True)
            time.sleep(SLEEP)
    print(f"done: {rows:,} rows in {time.time() - t0:.0f}s -> {out}", flush=True)


def self_test():
    import tempfile
    with tempfile.NamedTemporaryFile("w", suffix=".csv", delete=False, newline="") as f:
        w = csv.writer(f)
        w.writerow(FIELDS)
        w.writerow(["h1", 500, 1, 1, 1, 4, 0, "p", 3, "vrf"])
        w.writerow(["h2", 499, 1, 1, 1, 4, 0, "p", 3, "vrf"])
        path = f.name
    assert lowest_height_in(path) == 499
    os.remove(path)
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--from-height", type=int, default=FIRST_BLOCK_2025,
                    help="lowest block height to include (default: first block of 2025)")
    ap.add_argument("--to-height", type=int,
                    help="highest block height to include (default: tip minus 100)")
    ap.add_argument("--out", default="data/blocks.csv")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        self_test()
        return
    headers = koios_headers()
    if args.to_height is None:
        args.to_height = tip_height(headers) - SAFETY_MARGIN
        print(f"tip minus {SAFETY_MARGIN}: to-height {args.to_height:,}", flush=True)
    os.makedirs(os.path.dirname(args.out) or ".", exist_ok=True)
    fetch(args.from_height, args.to_height, args.out, headers)


if __name__ == "__main__":
    main()
