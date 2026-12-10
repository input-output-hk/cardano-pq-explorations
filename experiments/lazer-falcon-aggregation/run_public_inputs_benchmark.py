#!/usr/bin/env python3
"""Run sequential, pinned public-input aggregation trials and retain evidence."""

import argparse
import datetime
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time


TIMINGS = (
    "keygen_seconds",
    "signature_preparation_seconds",
    "prove_seconds",
    "hash_seconds",
    "statement_seconds",
    "proof_verify_seconds",
    "verify_total_seconds",
)
CASES = (("agg_sig", 500), ("agg_sig_dec_all", 500),
         ("agg_sig", 1000), ("agg_sig_dec_all", 1000))
PREFIX = "BENCHMARK_JSON "
PROOF_SIZE = re.compile(r"Estimated proof size:\s*([0-9]+(?:\.[0-9]+)?)\s*KB")


def utc_now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def file_sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def capture(command, cwd=None):
    result = subprocess.run(command, cwd=cwd, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, check=False,
                            env={**os.environ, "LC_ALL": "C"}, timeout=20)
    if result.returncode:
        raise RuntimeError("metadata command failed: " + repr(command))
    return result.stdout


def git_metadata(directory):
    """Hash tracked diffs without storing their potentially private contents."""
    prefix = ["git", "-C", str(directory)]
    try:
        commit = capture(prefix + ["rev-parse", "HEAD"]).decode().strip()
        status = capture(prefix + ["status", "--porcelain=v1",
                                   "--untracked-files=normal"])
        diff = capture(prefix + ["diff", "--no-ext-diff", "--binary", "HEAD"])
        return {
            "directory": str(directory),
            "commit": commit,
            "dirty": bool(status),
            "status": status.decode("utf-8", errors="replace").splitlines(),
            "tracked_diff_sha256": hashlib.sha256(diff).hexdigest(),
            "tracked_diff_bytes": len(diff),
            "status_sha256": hashlib.sha256(status).hexdigest(),
            "diff_command": prefix + ["diff", "--no-ext-diff", "--binary", "HEAD"],
        }
    except (OSError, RuntimeError, subprocess.TimeoutExpired) as exc:
        return {"directory": str(directory), "error": str(exc)}


def cpu_metadata():
    result = {"logical_cpu_count": os.cpu_count(),
              "runner_affinity": sorted(os.sched_getaffinity(0))}
    cpuinfo = Path("/proc/cpuinfo")
    if cpuinfo.exists():
        first = cpuinfo.read_text().split("\n\n", 1)[0]
        fields = dict(line.split(":", 1) for line in first.splitlines() if ":" in line)
        fields = {key.strip(): value.strip() for key, value in fields.items()}
        for key in ("vendor_id", "model name", "cpu family", "model", "stepping", "flags"):
            if key in fields:
                result[key.replace(" ", "_")] = fields[key]
    return result


def write_json(path, value):
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(json.dumps(value, indent=2, sort_keys=True,
                                    allow_nan=False) + "\n")
    temporary.replace(path)


def parse_log(log_path, controls_required):
    contents = log_path.read_text(encoding="utf-8", errors="replace")
    records = [line[len(PREFIX):] for line in contents.splitlines()
               if line.startswith(PREFIX)]
    if len(records) != 1:
        raise ValueError(f"expected one {PREFIX.strip()} record, found {len(records)}")
    record = json.loads(records[0])
    if not isinstance(record, dict) or record.get("ok") is not True:
        raise ValueError("benchmark did not report ok=true")
    timings = record.get("timings")
    if not isinstance(timings, dict):
        raise ValueError("missing timings object")
    for name in TIMINGS:
        value = timings.get(name)
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise ValueError(f"missing or nonnumeric timing: {name}")
        if not math.isfinite(value) or value < 0:
            raise ValueError(f"invalid timing: {name}")
    controls = record.get("controls")
    if not isinstance(controls, dict) or (controls_required and not controls):
        raise ValueError("missing controls object or required first-trial controls")
    if controls_required and any(controls.get(name) is not True for name in (
            "changed_message_rejected", "changed_salt_rejected", "changed_keys_rejected")):
        raise ValueError("a required negative control did not reject")
    if not isinstance(record.get("sources"), dict) or not record["sources"]:
        raise ValueError("missing source metadata")
    estimates = [float(value) for value in PROOF_SIZE.findall(contents)]
    if not estimates or len(set(estimates)) != 1 or estimates[0] <= 0:
        raise ValueError("missing, invalid or inconsistent estimated proof size")
    peak = re.findall(r"Maximum resident set size \(kbytes\):\s*(\d+)", contents)
    return record, estimates[0], int(peak[-1]) if peak else None


def distribution(values):
    return {"median": statistics.median(values), "min": min(values), "max": max(values)}


def make_summary(metadata, runs, failures, complete):
    groups = []
    cases = metadata.get("cases", [(demo, n, "individual") for demo, n in CASES])
    for demo, signers, salt_mode in cases:
        selected = [run for run in runs if run["demo"] == demo and run["signers"] == signers
                    and run.get("salt_mode", "individual") == salt_mode]
        group = {"demo": demo, "signers": signers, "salt_mode": salt_mode,
                 "successful_trials": len(selected)}
        if selected:
            group["timings"] = {
                name: distribution([run["record"]["timings"][name] for run in selected])
                for name in TIMINGS
            }
            group["estimated_proof_kib"] = distribution(
                [run["estimated_proof_kib"] for run in selected])
            group["estimated_proof_plus_salt_kib"] = distribution(
                [run["estimated_proof_kib"] + run["record"]["salt_total_bytes"] / 1024
                 for run in selected])
            peaks = [run["max_rss_kib"] for run in selected if run["max_rss_kib"] is not None]
            if peaks:
                group["max_rss_kib"] = distribution(peaks)
        groups.append(group)
    return {
        "schema_version": 2,
        "complete": complete,
        "ok": complete and not failures,
        "started_at": metadata["started_at"],
        "updated_at": utc_now(),
        "expected_trials": metadata["expected_trials"],
        "successful_trials": len(runs),
        "metadata_file": "metadata.json",
        "proof_size_note": "LaBRADOR labels these estimates KB but divides bits by 8192; units are KiB. Salts and framing are excluded.",
        "groups": groups,
        "runs": runs,
        "failures": failures,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lazer-dir", type=Path, required=True)
    parser.add_argument("--helper", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--trials", type=int, default=10)
    parser.add_argument("--cpu", type=int, default=2)
    parser.add_argument("--salt-modes", nargs="+", choices=["individual", "common"],
                        default=["individual"])
    parser.add_argument("--demos", nargs="+", choices=["agg_sig", "agg_sig_dec_all"],
                        default=["agg_sig", "agg_sig_dec_all"])
    parser.add_argument("--signers", nargs="+", type=int, choices=[8, 500, 1000], default=[500, 1000])
    parser.add_argument("--paired-inputs", action="store_true",
                        help="Reuse synthetic keys and a message across modes within each trial")
    args = parser.parse_args()
    if args.trials < 1:
        parser.error("--trials must be positive")
    if args.cpu not in os.sched_getaffinity(0):
        parser.error("--cpu is outside this process's available CPU affinity")
    args.lazer_dir = args.lazer_dir.resolve()
    args.helper = args.helper.resolve()
    args.output_dir = args.output_dir.resolve()
    driver = Path(__file__).resolve().with_name("bench_falcon_public_inputs.py")
    for path in (driver, args.helper):
        if not path.is_file():
            parser.error(f"required file does not exist: {path}")
    if not (args.lazer_dir / "python" / "labrados.py").is_file():
        parser.error("--lazer-dir does not contain python/labrados.py")
    taskset = shutil.which("taskset")
    timeout = shutil.which("timeout")
    if not taskset or not timeout or not Path("/usr/bin/time").is_file():
        parser.error("taskset, timeout and /usr/bin/time are required")
    if args.output_dir.exists() and (not args.output_dir.is_dir() or any(args.output_dir.iterdir())):
        parser.error("--output-dir must be new or empty; refusing to overwrite existing results")
    args.output_dir.mkdir(parents=True, exist_ok=True)

    cases = [(demo, n, mode) for n in dict.fromkeys(args.signers)
             for demo in dict.fromkeys(args.demos) for mode in dict.fromkeys(args.salt_modes)]
    schedule = []
    for trial in range(1, args.trials + 1):
        offset = (trial - 1) % len(cases)
        for demo, signers, salt_mode in cases[offset:] + cases[:offset]:
            command = [taskset, "-c", str(args.cpu), "/usr/bin/time", "-v",
                       timeout, "--kill-after=10s", "180s", sys.executable, "-u", str(driver),
                       "--lazer-dir", str(args.lazer_dir), "--helper", str(args.helper),
                       "--demo", demo, "--signers", str(signers), "--trial", str(trial),
                       "--salt-mode", salt_mode]
            if args.paired_inputs:
                command += ["--fixture", str(args.output_dir / "fixtures" / f"n{signers}-trial{trial:02d}.json")]
            if trial == 1:
                command.append("--controls")
            schedule.append({"demo": demo, "signers": signers, "trial": trial, "salt_mode": salt_mode,
                             "controls_requested": trial == 1, "command": command,
                             "log": f"{demo}-{signers}-{salt_mode}-cpu{args.cpu}-{trial:02d}.log"})

    metadata = {
        "schema_version": 2,
        "started_at": utc_now(),
        "invocation": [sys.executable, *sys.argv],
        "cwd": str(Path.cwd()),
        "python_version": sys.version,
        "python_executable": sys.executable,
        "platform": platform.platform(),
        "cpu": cpu_metadata(),
        "benchmark_cpu": args.cpu,
        "trial_count_per_case": args.trials,
        "expected_trials": len(schedule),
        "cases": cases, "paired_inputs": args.paired_inputs,
        "schedule_note": "Rotating the first case each trial; sequential child processes pinned to one CPU.",
        "lazer": git_metadata(args.lazer_dir),
        "labrador": git_metadata(args.lazer_dir / "src" / "labrados"),
        "files": {str(path): {"sha256": file_sha256(path), "bytes": path.stat().st_size}
                  for path in (Path(__file__).resolve(), driver, args.helper)},
        "build_artifacts": {str(path): file_sha256(path) for path in
                            [args.lazer_dir / "liblazer.so", args.lazer_dir / "liblabrador38.so",
                             *sorted((args.lazer_dir / "python").glob("_lazer_cffi*.so"))]},
        "child_environment": {"LC_ALL": "C", "PYTHONUNBUFFERED": "1",
                              "PYTHONPATH": os.environ.get("PYTHONPATH", ""),
                              "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH", "")},
        "schedule": schedule,
    }
    write_json(args.output_dir / "metadata.json", metadata)
    runs, failures = [], []
    write_json(args.output_dir / "summary.json", make_summary(metadata, runs, failures, False))
    environment = {**os.environ, "LC_ALL": "C", "PYTHONUNBUFFERED": "1"}
    paired_records = {}
    for index, item in enumerate(schedule, 1):
        attempt = {**item, "started_at": utc_now()}
        start = time.perf_counter()
        print(f"[{index}/{len(schedule)}] {item['log']}", flush=True)
        try:
            log_path = args.output_dir / item["log"]
            with log_path.open("x", encoding="utf-8") as log:
                process = subprocess.run(item["command"], stdout=log, stderr=subprocess.STDOUT,
                                         env=environment, check=False)
            attempt["returncode"] = process.returncode
            attempt["elapsed_seconds"] = time.perf_counter() - start
            attempt["finished_at"] = utc_now()
            if process.returncode:
                raise ValueError(f"child exited with status {process.returncode}")
            record, proof_kib, max_rss = parse_log(log_path, item["controls_requested"])
            for name in ("demo", "signers", "trial", "salt_mode"):
                if name in record and record[name] != item[name]:
                    raise ValueError(f"child record has mismatched {name}")
            expected_salts = 1 if item["salt_mode"] == "common" else item["signers"]
            for name in ("distinct_salts", "distinct_targets", "hash_to_point_calls"):
                if record[name] != expected_salts:
                    raise ValueError(f"Incorrect {name} for {item['salt_mode']}")
            if record["salt_total_bytes"] != 40 * expected_salts:
                raise ValueError("Incorrect salt payload accounting")
            if (item["salt_mode"] == "common" and item["controls_requested"]
                    and record["controls"].get("mixed_salts_rejected") is not True):
                raise ValueError("Common-salt validation did not reject mixed salts")
            if args.paired_inputs:
                pair = item["signers"], item["trial"]
                identity = record["public_inputs_sha256"], record["fixture_sha256"]
                if paired_records.setdefault(pair, identity) != identity:
                    raise ValueError("Paired keys, message or fixture changed")
            attempt.update(record=record, estimated_proof_kib=proof_kib, max_rss_kib=max_rss)
            runs.append(attempt)
        except (OSError, ValueError, KeyboardInterrupt) as exc:
            attempt.update(error=str(exc) or type(exc).__name__, finished_at=utc_now(),
                           elapsed_seconds=time.perf_counter() - start)
            failures.append(attempt)
            write_json(args.output_dir / "summary.json", make_summary(metadata, runs, failures, False))
            print(f"Stopped: {attempt['error']}; partial results saved in {args.output_dir}", file=sys.stderr)
            return 1
        write_json(args.output_dir / "summary.json",
                   make_summary(metadata, runs, failures, False))
    for path, digest in metadata["build_artifacts"].items():
        if file_sha256(Path(path)) != digest:
            raise RuntimeError(f"Build artifact changed during the run: {path}")
    for path, entry in metadata["files"].items():
        if file_sha256(Path(path)) != entry["sha256"]:
            raise RuntimeError(f"Benchmark input changed during the run: {path}")
    write_json(args.output_dir / "summary.json", make_summary(metadata, runs, failures, True))
    print(f"All {len(runs)} trials succeeded; results: {args.output_dir / 'summary.json'}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
