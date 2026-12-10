#!/usr/bin/env python3
"""Validate and summarize paired XMSS subtree-height experiments."""
import json
import re
import statistics
import sys
from pathlib import Path

folder = Path(sys.argv[1])
assert (folder / "status.txt").read_text().strip() == "passed"
ops = {"keygen": 1, "sign_cached": 256, "sign_gap256": 128,
       "sign_gap4096": 128, "prepare": 128, "sign_prepared": 128,
       "verify_batch": 10}
all_rows = {}

def stats(values):
    return {"samples": len(values), "median": statistics.median(values),
            "mean": statistics.mean(values), "min": min(values), "max": max(values)}

result = {"revision": (folder / "revision.txt").read_text().strip(), "heights": {}}
assert result["revision"] == "b95e8945d4f946b127f2624a50b8f90d7e6adf50"
for height in (12, 10, 8):
    pooled, params, checks, rss = [], [], [], []
    for trial in (1, 2, 3):
        rows = [json.loads(x) for x in (folder / f"h{height}-trial{trial}.jsonl").read_text().splitlines()]
        all_rows[height, trial] = rows
        for op, count in ops.items():
            assert sum(r["op"] == op for r in rows) == count, (height, trial, op)
        p = next(r for r in rows if r["op"] == "parameters")
        c = next(r for r in rows if r["op"] == "checks")
        assert p["height"] == height and p["trial"] == trial
        assert p["threads"] == 32 and p["slots"] == 8294400 and p["signature_bytes"] == 1208
        assert p["start"] == 3000000000 and p["end"] == 3008294399
        expected_misses = {"sign_cached": 0, "sign_gap256": {12: 8, 10: 32, 8: 128}[height],
                           "sign_gap4096": 128, "sign_prepared": 0}
        for op, expected in expected_misses.items():
            assert sum(r["cache_miss"] for r in rows if r["op"] == op) == expected
        assert c["status"] == "passed" and c["signatures"] == 650
        assert c["tamper_rejections"] == 2600 and c["out_of_range_rejections"] == 2
        timed = (folder / f"h{height}-trial{trial}.time").read_text()
        assert "Exit status: 0" in timed
        rss.append(int(re.search(r"Maximum resident set size \(kbytes\): (\d+)", timed)[1]))
        params.append(p)
        checks.append(c)
        pooled.extend(rows)
    data = {"parameters": params, "checks": checks, "peak_process_rss_kib": rss}
    for op in ops:
        rows = [r for r in pooled if r["op"] == op]
        divisor = 1000 if op == "verify_batch" else 1_000_000
        data[op + ("_us" if op == "verify_batch" else "_ms")] = stats(
            [r["ns"] / r.get("calls", 1) / divisor for r in rows])
        if op.startswith("sign_"):
            data[op + "_cache_misses"] = sum(r["cache_miss"] for r in rows)
    result["heights"][str(height)] = data

# Same deterministic public key for each trial across all cache splits.
# Same signed epochs make workload comparisons independent of slot choice.
for trial in (1, 2, 3):
    keys = [next(r["public_key"] for r in all_rows[h, trial] if r["op"] == "parameters") for h in (12, 10, 8)]
    assert keys[0] == keys[1] == keys[2]
    for op in ops:
        if op == "verify_batch":
            continue
        epochs = [[r["epoch"] for r in all_rows[h, trial] if r["op"] == op] for h in (12, 10, 8)]
        assert epochs[0] == epochs[1] == epochs[2]
result["paired_public_keys_and_epochs_match"] = True
result["checked_signatures"] = 650 * 9
result["tamper_rejections"] = 2600 * 9
result["timed_verification_calls"] = 640 * 10 * 9
(folder / "summary.json").write_text(json.dumps(result, indent=2) + "\n")
for h, d in result["heights"].items():
    p = d["parameters"][0]
    print(f"h={h}: top={p['top_hash_bytes']/1024:.2f} KiB, cache={p['cached_subtree_hash_bytes']/1024:.2f} KiB")
    for op in ops:
        key = op + ("_us" if op == "verify_batch" else "_ms")
        print(f"  {key}: median={d[key]['median']:.4f}, mean={d[key]['mean']:.4f}")
