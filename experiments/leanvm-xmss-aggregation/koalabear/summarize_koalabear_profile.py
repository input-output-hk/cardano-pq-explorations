#!/usr/bin/env python3
"""Validate staged verifier timings and summarize exclusive perf samples."""

import gzip
import hashlib
import json
import math
import re
import statistics
import sys
from pathlib import Path


def main():
    bundle = Path(sys.argv[1])
    names = ["xmss1000-r1", "xmss1000-r4", "rec2x500-r3"]
    assert (bundle / "status").read_text().strip() == "complete"
    assert (bundle / "completed").read_text().splitlines() == [f"{n} 0" for n in names]
    results = []
    for name in names:
        run = bundle / name
        ordinary = json.loads((run / "benchmark.json").read_text())["verification_secs"]
        stages = json.loads((run / "stages.json").read_text())
        profiled = json.loads((run / "profile-verification.json").read_text())
        assert len(ordinary) == len(stages) == 30 and len(profiled) == 300
        assert all(len(row) == 4 for row in stages)
        assert all(math.isfinite(t) and t > 0 for t in ordinary + profiled + sum(stages, []))
        report = (run / "perf-flat.txt").read_text()
        assert "Total Lost Samples: 0" in report
        entries = []
        for line in report.splitlines():
            match = re.match(r"^\s*([\d.]+)%\s+\[.\]\s+(.*)", line)
            if match:
                # perf may append IPC columns; retain the original symbol text.
                entries.append((float(match[1]), match[2].rstrip()))
        assert entries
        hashes = [(p, s) for p, s in entries if
                  "poseidon1_koalabear_16::Poseidon1KoalaBear16 as " in s
                  and ("::permute_mut" in s or "::compress_mut" in s)]
        polynomial = [(p, s) for p, s in entries if
                      s.startswith("poly::evals::eval_multilinear_sequential")]
        assert hashes and polynomial
        raw = run / "perf.data"
        digest = hashlib.sha256()
        opener = raw.open if raw.exists() else lambda mode: gzip.open(str(raw) + ".gz", mode)
        with opener("rb") as stream:
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
        assert digest.hexdigest() == (run / "perf-data.sha256").read_text().split()[0]
        means = [statistics.mean(column) * 1000 for column in zip(*stages)]
        result = {
            "run": name,
            "ordinary_verify_mean_ms": statistics.mean(ordinary) * 1000,
            "stages_mean_ms": dict(zip(["key_checks", "public_inputs", "proof_clone", "inner_verifier"], means)),
            "profiled_verify_mean_ms": statistics.mean(profiled) * 1000,
            "poseidon1_self_cpu_percent": round(sum(p for p, _ in hashes), 2),
            "multilinear_sequential_self_cpu_percent": round(sum(p for p, _ in polynomial), 2),
            "ordinary_calls": len(ordinary),
            "staged_calls": len(stages),
            "profiled_calls": len(profiled),
            "hash_symbols": [{"percent": p, "symbol": s} for p, s in hashes],
        }
        results.append(result)
        print(f"{name}: {result['ordinary_verify_mean_ms']:.2f} ms; "
              f"Poseidon1 {result['poseidon1_self_cpu_percent']:.2f}% CPU; stages {means}")
    (bundle / "summary.json").write_text(json.dumps({
        "method": "Exclusive user CPU samples at 499 Hz during 300 warm API calls; stage timings collected separately without perf",
        "runs": results,
    }, indent=2) + "\n")


if __name__ == "__main__":
    main()
