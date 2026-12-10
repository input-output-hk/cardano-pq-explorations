#!/usr/bin/env python3
"""Validate and summarize the two-by-250 XMSS rate sweep."""

import json
import sys
from pathlib import Path

from summarize_sphincs_rates import read_run


def main():
    bundle = Path(sys.argv[1])
    leaves = {
        str(rate): read_run(bundle / f"leaf-r{rate}.log")
        for rate in range(1, 5)
    }
    combinations = []
    for leaf in range(1, 5):
        for root in range(1, 5):
            run = read_run(bundle / f"rec-leaf{leaf}-root{root}.log")
            run.update(leaf_log_inv_rate=leaf, root_log_inv_rate=root)
            leaf_run = leaves[str(leaf)]
            run["estimated_sequential_prove_s"] = round(
                2 * leaf_run["prove_mean_s"] + run["prove_mean_s"], 3
            )
            run["ideal_parallel_prove_s_unmeasured"] = round(
                leaf_run["prove_mean_s"] + run["prove_mean_s"], 3
            )
            run["peak_across_runs_GiB"] = max(
                leaf_run["peak_process_GiB"], run["peak_process_GiB"]
            )
            combinations.append(run)
    minimum = min(run["proof_KiB"] for run in combinations)
    smallest = [run for run in combinations if run["proof_KiB"] == minimum]
    summary = {
        "scheme": "XMSS",
        "workers": 32,
        "signatures_per_leaf": 250,
        "number_of_leaves": 2,
        "leaves": leaves,
        "combinations": combinations,
        "single500_rate_1_16_control": read_run(bundle / "single500-r4.log"),
        "minimum_reported_proof_KiB": minimum,
        "smallest_combinations": smallest,
        "fastest_combination": min(
            combinations, key=lambda run: run["estimated_sequential_prove_s"]
        ),
        "note": (
            "Sizes use CLI precision (0.1 KiB). All runs use one proving "
            "warmup and three measured passes, then verify the final proof "
            "three times. Sequential totals estimate two separately timed "
            "leaves plus the root. Parallel estimates assume separate equally "
            "fast machines and exclude transfer and coordination; parallel "
            "proving was not measured. Process RSS includes leaf construction."
        ),
    }
    (bundle / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps({"minimum_KiB": minimum, "smallest": smallest}, indent=2))


if __name__ == "__main__":
    main()
