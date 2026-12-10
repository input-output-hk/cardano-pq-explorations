#!/usr/bin/env python3
"""Validate and summarize the 500+500 SPHINCS rate sweep's CLI logs."""

import json
import re
import sys
from pathlib import Path


def read_run(path):
    log = path.read_text()
    assert "Exit status: 0" in log, f"Run failed: {path}"

    def number(pattern):
        match = re.search(pattern, log)
        assert match, f"Missing {pattern!r} in {path}"
        return float(match.group(1))

    passes = re.search(r"passes\s*:\s*([^\n]+)", log)
    assert passes, f"Missing proving passes: {path}"
    times = [float(x) for x in re.findall(r"([\d.]+) s", passes.group(1))]
    assert len(times) == 3, f"Expected three proving passes: {path}"
    return {
        "proof_KiB": number(r"proof size\s*:\s*([\d.]+) KiB"),
        "prove_mean_s": number(r"proving time\s*:\s*([\d.]+) s"),
        "prove_passes_s_rounded": times,
        "verify_mean_ms": number(r"verifying\s*:\s*([\d.]+) ms"),
        "peak_process_GiB": number(r"peak memory\s*([\d.]+) GiB"),
        "log": path.name,
    }


def main():
    bundle = Path(sys.argv[1])
    leaves = {
        str(leaf): read_run(bundle / f"leaf-r{leaf}.log")
        for leaf in range(1, 5)
    }
    combinations = []
    for leaf in range(1, 5):
        for root in range(1, 5):
            run = read_run(bundle / f"rec-leaf{leaf}-root{root}.log")
            run.update(leaf_log_inv_rate=leaf, root_log_inv_rate=root)
            run["estimated_sequential_prove_s"] = round(
                2 * leaves[str(leaf)]["prove_mean_s"] + run["prove_mean_s"], 3
            )
            combinations.append(run)
    minimum = min(run["proof_KiB"] for run in combinations)
    smallest = [run for run in combinations if run["proof_KiB"] == minimum]
    preferred = min(smallest, key=lambda run: run["estimated_sequential_prove_s"])
    summary = {
        "workers": 32,
        "signatures_per_leaf": 500,
        "number_of_leaves": 2,
        "proving_warmups_per_run": 1,
        "measured_proving_passes_per_run": 3,
        "verification_calls_on_final_proof_per_run": 3,
        "leaves": leaves,
        "combinations": combinations,
        "minimum_reported_proof_KiB": minimum,
        "smallest_combinations": smallest,
        "preferred_among_smallest": preferred,
        "note": (
            "Sizes use CLI precision (0.1 KiB). Sequential totals use the "
            "separately measured leaf mean twice plus the parent mean; "
            "they are estimates, not end-to-end latency measurements. "
            "Peak process RSS includes leaf proving. Each run verifies "
            "its final proof three times, not every discarded proof."
        ),
    }
    (bundle / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps({"minimum_KiB": minimum, "preferred": preferred}, indent=2))


if __name__ == "__main__":
    main()
