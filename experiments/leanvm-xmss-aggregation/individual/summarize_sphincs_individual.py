#!/usr/bin/env python3
"""Summarize leanSPHINCS timings after validating all trial controls."""
import json
import math
import re
import statistics
import sys
from pathlib import Path

folder = Path(sys.argv[1])
rows = []
for trial in (1, 2, 3):
    data = [json.loads(line) for line in (folder / f"trial-{trial}.jsonl").read_text().splitlines()]
    checks = [r for r in data if r["op"] == "checks"]
    assert len(checks) == 1 and checks[0]["status"] == "passed"
    assert checks[0]["positive_signatures"] == 1024
    assert checks[0]["serialization_roundtrips"] == 1024
    assert checks[0]["negative_verifications"] == 5120
    assert checks[0]["deterministic_repeat"]
    params = next(r for r in data if r["op"] == "parameters")
    assert params["budget"] == 16777216 and params["workers"] == 32
    assert params["signature_bytes"] == 4924 and params["public_key_bytes"] == 32
    assert len([r for r in data if r["op"] == "sign"]) == 1024
    assert len([r for r in data if r["op"] == "verify_batch"]) == 10
    assert "Exit status: 0" in (folder / f"trial-{trial}.time").read_text()
    rows.extend(data)

def stats(values):
    values = sorted(values)
    return {"samples": len(values), "mean": statistics.mean(values),
            "median": statistics.median(values), "p95": values[math.ceil(.95 * len(values)) - 1],
            "min": values[0], "max": values[-1]}

summary = {"parameters": [r for r in rows if r["op"] == "parameters"],
           "checks": [r for r in rows if r["op"] == "checks"]}
for op in ("keygen", "sign"):
    summary[op + "_seconds"] = stats([r["ns"] / 1e9 for r in rows if r["op"] == op])
summary["verify_seconds_per_call"] = stats([r["ns"] / r["calls"] / 1e9 for r in rows if r["op"] == "verify_batch"])
summary["timed_verify_calls"] = sum(r["calls"] for r in rows if r["op"] == "verify_batch")
summary["peak_process_rss_kib"] = [int(re.search(r"Maximum resident set size \(kbytes\): (\d+)",
    (folder / f"trial-{trial}.time").read_text()).group(1)) for trial in (1, 2, 3)]
(folder / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
print(json.dumps(summary, indent=2))
