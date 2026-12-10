#!/usr/bin/env python3
"""Build and measure locally; retain raw JSONL, metadata and round summaries."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
from datetime import datetime, timezone

HERE = Path(__file__).resolve().parent
REVISION = "18b6814bc81ebcdf1c6b7e033fe648d35005937d"
SOURCES = "codec common falcon fft fpr keygen rng shake sign vrfy".split()


def command(args, **kwargs):
    return subprocess.check_output(args, text=True, **kwargs).strip()


def snapshot():
    paths = [Path("/sys/devices/system/cpu/intel_pstate/no_turbo")]
    paths += list(Path("/sys/devices/system/cpu").glob("cpu[0-9]*/cpufreq/scaling_governor"))
    paths += list(Path("/sys/class/power_supply").glob("*/online"))
    paths += list(Path("/sys/class/power_supply").glob("*/status"))
    return {str(p): p.read_text().strip() for p in paths if p.exists()}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--falcon-source", type=Path, required=True,
                        help="Falcon-impl-20211101 in the pinned labrador checkout")
    parser.add_argument("--cpu", type=int, default=2)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    source = args.falcon_source.resolve()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    if args.cpu not in os.sched_getaffinity(0):
        raise SystemExit("requested CPU is unavailable")
    revision = command(["git", "-C", str(source), "rev-parse", "HEAD"])
    if revision != REVISION:
        raise SystemExit(f"Falcon source revision must be {REVISION}; found {revision}")
    if command(["git", "-C", str(source), "status", "--porcelain", "--untracked-files=no", "--", "."]):
        raise SystemExit("Falcon source directory has tracked modifications")
    repo = HERE.parent.parent
    sources = [HERE / "src/main.rs", HERE / "bench_falcon.c", HERE / "Cargo.toml",
               HERE / "Cargo.lock", HERE / "run.py"]
    repository_revision = command(["git", "-C", str(repo), "rev-parse", "HEAD"])
    # Keep the patch scoped to benchmark inputs, excluding unrelated local edits.
    with (out / "benchmark-source.diff").open("w") as log:
        subprocess.run(["git", "-C", str(repo), "diff", "--binary", "HEAD", "--",
                        *[str(p.relative_to(repo)) for p in sources]], stdout=log, check=True)
    build = HERE / "build"
    build.mkdir(exist_ok=True)
    flags = ["-O3", "-march=native", "-DFALCON_FPNATIVE=1", "-DFALCON_AVX2=1", "-DFALCON_FMA=0"]
    env = dict(os.environ, RUSTFLAGS="-C target-cpu=native")
    commands = [["cargo", "build", "--release", "--offline", "--locked", "--manifest-path", str(HERE / "Cargo.toml")]]
    subprocess.run(commands[-1], env=env, check=True)
    for logn in (9, 10):
        cmd = ["cc", *flags, f"-DLOGN={logn}", "-I", str(source), str(HERE / "bench_falcon.c")]
        cmd += [str(source / f"{s}.c") for s in SOURCES]
        cmd += ["-lm", "-o", str(build / f"falcon{1 << logn}")]
        commands.append(cmd)
        subprocess.run(cmd, check=True)
    # Run the vendor's correctness suite under the same compiler options.
    cmd = ["cc", *flags, "-I", str(source), str(source / "test_falcon.c")]
    cmd += [str(source / f"{s}.c") for s in SOURCES]
    cmd += ["-lm", "-o", str(build / "test_falcon")]
    commands.append(cmd)
    subprocess.run(cmd, check=True)
    with (out / "falcon-tests.txt").open("w") as log:
        subprocess.run(["taskset", "-c", str(args.cpu), str(build / "test_falcon")], stdout=log, stderr=subprocess.STDOUT, check=True)
    metadata = {
        "started_utc": datetime.now(timezone.utc).isoformat(),
        "cpu": command(["lscpu"]), "topology": command(["lscpu", "-e=CPU,CORE,MAXMHZ"]),
        "kernel": command(["uname", "-srmo"]), "pinned_cpu": args.cpu,
        "rustc": command(["rustc", "--version"]), "cc": command(["cc", "--version"]),
        "falcon_revision": REVISION, "build_commands": commands,
        "repository_revision": repository_revision,
        "rustflags": env["RUSTFLAGS"], "power_before": snapshot(),
        "sha256": {str(p): hashlib.sha256(p.read_bytes()).hexdigest()
                   for p in sources
                   + sorted(source.glob("*.c")) + sorted(source.glob("*.h"))},
    }
    (out / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
    jobs = [("ed25519", [str(HERE / "target/release/native-signatures"), "ed25519"]),
            ("mldsa44", [str(HERE / "target/release/native-signatures"), "mldsa44"]),
            ("mldsa87", [str(HERE / "target/release/native-signatures"), "mldsa87"]),
            ("falcon512", [str(build / "falcon512")]),
            ("falcon1024", [str(build / "falcon1024")])]
    summary = {}
    for name, cmd in jobs:
        print(f"Measuring {name} on CPU {args.cpu}", flush=True)
        with (out / f"{name}.jsonl").open("w") as log:
            subprocess.run(["taskset", "-c", str(args.cpu), *cmd], stdout=log, check=True)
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
        print(json.dumps(summary[name]), flush=True)
    metadata.update(finished_utc=datetime.now(timezone.utc).isoformat(), power_after=snapshot())
    (out / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    main()
