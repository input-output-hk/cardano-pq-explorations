"""Fetch complete sampled blocks, including explicit empty-block checks.

Writes each epoch atomically after exact block/transaction identity, count
and non-null CBOR validation. A resume revalidates committed epoch files;
failed requests never become successful samples. Optional --reuse caches
supply already fetched rows, but cannot change the selected block frame.

Run from chain-growth:
  python3 transaction-witnesses/fetch_tx_cbor.py
"""

import argparse
import csv
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import json
import os
import sys
import time
import urllib.error
import urllib.request

from koios import koios_headers
from sample_blocks import atomic_json, checksum

KOIOS = "https://api.koios.rest/api/v1/block_tx_cbor?select=tx_hash,block_hash,block_height,epoch_no,cbor&order=block_height.asc,tx_hash.asc"
BATCH = 70
MAX_ROWS = 800
PAGE = 1000
SLEEP = 0.12


def post(hashes, headers, offset=0, retries=8):
    body = json.dumps({"_block_hashes": hashes}).encode()
    url = KOIOS + (f"&offset={offset}" if offset else "")
    for attempt in range(retries):
        try:
            req = urllib.request.Request(url, data=body, headers=headers)
            with urllib.request.urlopen(req, timeout=120) as r:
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


def fetch_batch(hashes, headers):
    """All transaction rows for the batch, following offset pages if a page is full."""
    rows, offset = [], 0
    while True:
        page = post(hashes, headers, offset)
        rows.extend(page)
        if len(page) < PAGE:
            return rows
        offset += PAGE
        time.sleep(SLEEP)


def make_batches(blocks, batch=BATCH, max_rows=MAX_ROWS):
    """Split blocks (dicts with hash and tx_count) into batches under both caps."""
    batches, cur, rows = [], [], 0
    for b in blocks:
        if cur and (len(cur) >= batch or rows + b["tx_count"] > max_rows):
            batches.append(cur)
            cur, rows = [], 0
        cur.append(b)
        rows += b["tx_count"]
    if cur:
        batches.append(cur)
    return batches


def load_frame(path):
    with open(path, newline="") as f:
        rows = [{"hash": r["hash"], "epoch_no": int(r["epoch_no"]),
                 "block_height": int(r["block_height"]), "tx_count": int(r["tx_count"])}
                for r in csv.DictReader(f)]
    if len({r["hash"] for r in rows}) != len(rows):
        raise ValueError("duplicate block in frame")
    return rows


def validate_rows(blocks, rows):
    expected = {b["hash"]: b for b in blocks}
    counts = {h: 0 for h in expected}
    seen = set()
    for r in rows:
        h = r["block_hash"]
        if h not in expected or r["tx_hash"] in seen:
            raise ValueError("unexpected block or duplicate transaction")
        seen.add(r["tx_hash"])
        b = expected[h]
        if int(r["epoch_no"]) != b["epoch_no"] or int(r["block_height"]) != b["block_height"]:
            raise ValueError("transaction identity differs from frame")
        raw = hex_of(r.get("cbor"))
        if not raw or not bytes.fromhex(raw):
            raise ValueError("null or empty transaction CBOR")
        r["cbor"] = raw
        counts[h] += 1
    if any(counts[h] != b["tx_count"] for h, b in expected.items()):
        raise ValueError("incomplete block transaction response")
    return rows


def hex_of(cbor):
    """Koios returns hex; strip a Postgres bytea prefix if one ever appears."""
    if cbor is None:
        return None
    return cbor[2:] if cbor.startswith("\\x") else cbor


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--frame", default="data/survey/sample_blocks.csv")
    ap.add_argument("--out", default="data/survey/tx_cbor")
    ap.add_argument("--reuse", action="append", default=[])
    ap.add_argument("--batch", type=int, default=BATCH)
    ap.add_argument("--max-rows", type=int, default=MAX_ROWS)
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        self_test(); return
    if not 1 <= args.batch <= BATCH or args.max_rows < 1 or args.workers < 1:
        ap.error("invalid batch, row cap or worker count")
    headers = koios_headers()
    headers["Content-Type"] = "application/json"
    out = Path(args.out); out.mkdir(parents=True, exist_ok=True)
    frame = load_frame(args.frame)
    config = {"frame_sha256": checksum(args.frame), "endpoint": KOIOS}
    cfg = out / "design.json"
    if cfg.exists() and json.loads(cfg.read_text()) != config:
        raise ValueError("frame changed: use a new output directory")
    atomic_json(cfg, config)
    by_epoch = {}
    for b in frame:
        by_epoch.setdefault(b["epoch_no"], []).append(b)

    def fetch_epoch(epoch):
        blocks = by_epoch[epoch]
        path = out / f"epoch_{epoch}.jsonl"
        if path.exists():
            with path.open() as f:
                rows = [json.loads(line) for line in f]
            validate_rows(blocks, rows)
        else:
            wanted = {b["hash"] for b in blocks}
            reused = {}
            for folder in args.reuse:
                old = Path(folder) / path.name
                if old.exists():
                    with old.open() as f:
                        for line in f:
                            r = json.loads(line)
                            if r["block_hash"] in wanted:
                                if r["tx_hash"] in reused and reused[r["tx_hash"]] != r:
                                    raise ValueError("conflicting cached transaction")
                                reused[r["tx_hash"]] = r
            rows = list(reused.values())
            have = {r["block_hash"] for r in rows}
            # Partial old blocks fail validation instead of being accepted.
            validate_rows([b for b in blocks if b["hash"] in have], rows)
            todo = [b for b in blocks if b["hash"] not in have and b["tx_count"]]
            for batch in make_batches(todo, args.batch, args.max_rows):
                fetched = fetch_batch([b["hash"] for b in batch], headers)
                rows.extend(validate_rows(batch, fetched))
            validate_rows(blocks, rows)
            rows.sort(key=lambda r: (int(r["block_height"]), r["tx_hash"]))
            tmp = path.with_suffix(".tmp")
            with tmp.open("w") as f:
                for r in rows:
                    f.write(json.dumps(r, separators=(",", ":")) + "\n")
            os.replace(tmp, path)
        return epoch, {"blocks":len(blocks), "txs":len(rows), "sha256":checksum(path)}

    results = {}
    with ThreadPoolExecutor(args.workers) as pool:
        for epoch, result in pool.map(fetch_epoch, sorted(by_epoch)):
            results[str(epoch)] = result
            print(f"epoch {epoch}: {result['blocks']} complete blocks, {result['txs']} txs", flush=True)
    atomic_json(out / "manifest.json", {**config, "epochs":results})


def self_test():
    blocks = [{"hash": f"h{i}", "epoch_no": 1, "tx_count": c} for i, c in enumerate([5, 500, 400, 1, 1, 900])]
    bs = make_batches(blocks, batch=3, max_rows=800)
    assert [[b["hash"] for b in x] for x in bs] == [["h0", "h1"], ["h2", "h3", "h4"], ["h5"]], bs
    assert len(make_batches([{"hash": str(i), "epoch_no": 1, "tx_count": 1} for i in range(150)])) == 3
    assert hex_of("\\x84a1") == "84a1" and hex_of("84a1") == "84a1" and hex_of(None) is None
    block = {"hash":"a", "epoch_no":1, "block_height":2, "tx_count":1}
    row = {"block_hash":"a", "epoch_no":1, "block_height":2, "tx_hash":"t", "cbor":"80"}
    validate_rows([block], [row.copy()])
    validate_rows([{**block, "tx_count":0}], [])
    for bad in ([], [row, row], [{**row, "cbor":None}], [{**row, "block_hash":"b"}]):
        try: validate_rows([block], bad)
        except ValueError: pass
        else: raise AssertionError("bad response accepted")
    print("self-test ok")


if __name__ == "__main__":
    main()
