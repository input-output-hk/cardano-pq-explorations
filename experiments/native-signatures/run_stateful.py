#!/usr/bin/env python3
"""Measure the standalone SHA-256 LMS/XMSS prototypes on this machine."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess

from run import HERE, command, snapshot


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cpu", type=int, default=2)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.cpu not in os.sched_getaffinity(0):
        raise SystemExit("requested CPU is unavailable")
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    repo = HERE.parent.parent
    env = dict(os.environ, RUSTFLAGS="-C target-cpu=native")
    build = ["cargo", "build", "--release", "--offline", "--locked", "--manifest-path", str(HERE / "Cargo.toml"), "--bin", "stateful"]
    subprocess.run(build, env=env, check=True)
    binary = HERE / "target/release/stateful"
    sources = [HERE / "src/bin/stateful.rs", HERE / "Cargo.toml", HERE / "Cargo.lock", HERE / "run_stateful.py", HERE / "run.py"]
    for crate in ("pq-kes", "pq-sphincs"):
        base = HERE.parent / crate
        sources += [base / "Cargo.toml"] + sorted((base / "src").rglob("*.rs"))
    vectors = HERE.parent / "hash-sigs-plutus/lib"
    sources += [vectors / "vectors_lms_reference.ak", vectors / "xmss/vectors_reference.ak"]
    meta = {
        "started_utc": datetime.now(timezone.utc).isoformat(), "cpu": command(["lscpu"]),
        "topology": command(["lscpu", "-e=CPU,CORE,MAXMHZ"]), "kernel": command(["uname", "-srmo"]),
        "pinned_cpu": args.cpu, "rustc": command(["rustc", "--version"]),
        "build_command": build, "rustflags": env["RUSTFLAGS"],
        "repository_revision": command(["git", "-C", str(repo), "rev-parse", "HEAD"]),
        "power_before": snapshot(),
        "sha256": {str(p.relative_to(repo)): hashlib.sha256(p.read_bytes()).hexdigest() for p in sources},
    }
    # Preserve any local changes to the library sources alongside their hashes.
    diff = command(["git", "-C", str(repo), "diff", "HEAD", "--", "experiments/pq-kes/src", "experiments/pq-kes/Cargo.toml", "experiments/pq-sphincs/src", "experiments/pq-sphincs/Cargo.toml"])
    (out / "library-source.diff").write_text(diff)
    (out / "metadata.json").write_text(json.dumps(meta, indent=2)+"\n")
    with (out / "conformance.jsonl").open("w") as log:
        subprocess.run(["taskset", "-c", str(args.cpu), str(binary), "check"], stdout=log, check=True)
    summary = {}
    for name in ("lms", "xmss"):
        print(f"Measuring {name} on CPU {args.cpu}", flush=True)
        with (out / f"{name}.jsonl").open("w") as log:
            subprocess.run(["taskset", "-c", str(args.cpu), str(binary), name], stdout=log, check=True)
        rows = [json.loads(line) for line in (out / f"{name}.jsonl").read_text().splitlines()]
        if not rows or rows[-1] != {"type": "complete", "ok": True}:
            raise SystemExit(f"{name}: benchmark output is missing a successful completion record")
        rounds = [row for row in rows if row["type"] == "round"]
        if len(rounds) != 10:
            raise SystemExit(f"{name}: expected 10 benchmark rounds; found {len(rounds)}")
        summary[name] = {}
        for op in ("sign", "verify"):
            values = [row[f"{op}_mean_us"] for row in rounds]
            summary[name][op] = {"median_round_mean_us": statistics.median(values),
                                 "min_round_mean_us": min(values), "max_round_mean_us": max(values)}
        summary[name]["keygen_median_ms"] = statistics.median(row["keygen_ns"] for row in rounds)/1e6
        print(json.dumps(summary[name]), flush=True)
    meta.update(finished_utc=datetime.now(timezone.utc).isoformat(), power_after=snapshot())
    (out / "metadata.json").write_text(json.dumps(meta, indent=2)+"\n")
    (out / "summary.json").write_text(json.dumps(summary, indent=2)+"\n")


if __name__ == "__main__":
    main()
