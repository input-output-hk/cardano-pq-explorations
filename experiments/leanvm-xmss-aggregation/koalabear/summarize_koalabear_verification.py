#!/usr/bin/env python3
"""Validate and summarize the KoalaBear verification benchmark bundle."""

import json
import math
import re
import statistics
import sys
from pathlib import Path


def main():
    bundle = Path(sys.argv[1])
    expected = [f"xmss{n}-r{r}" for n in (500, 1000) for r in range(1, 5)]
    expected += ["rec2x500-r1", "rec2x500-r3"]
    assert (bundle / "status").read_text().strip() == "complete"
    assert (bundle / "completed").read_text().splitlines() == [
        f"{name} 0" for name in expected
    ]
    rows = []
    for name in expected:
        report = json.loads((bundle / f"{name}.json").read_text())
        log = (bundle / f"{name}.log").read_text()
        assert "Exit status: 0" in log, name
        samples = report["verification_secs"]
        assert len(samples) == 30 and all(math.isfinite(t) and t > 0 for t in samples), name
        roots = [node["stats"] for node in report["nodes"] if node["path"] == []]
        assert len(roots) == 1 and all(node["stats"]["samples"] == 3 for node in report["nodes"]), name
        root = roots[0]
        rss = re.search(r"Maximum resident set size \(kbytes\): (\d+)", log)
        assert rss, name
        rows.append({
            "run": name,
            "verify_mean_ms": statistics.mean(samples) * 1000,
            "verify_median_ms": statistics.median(samples) * 1000,
            "verification_calls": len(samples),
            "estimated_proof_KiB": root["proof_kib"],
            "root_prove_mean_s": root["time_secs"],
            "peak_process_GiB": int(rss.group(1)) / 1024**2,
        })
    result = {"verification": "30 warm calls on final root proof, setup and decoding excluded", "runs": rows}
    (bundle / "summary.json").write_text(json.dumps(result, indent=2) + "\n")
    for row in rows:
        print(f"{row['run']}: mean {row['verify_mean_ms']:.3f} ms, median {row['verify_median_ms']:.3f} ms")


if __name__ == "__main__":
    main()
