#!/usr/bin/env python3
"""Benchmark the Squirrels-V v1.0 signing and verification paths using published keys."""
import argparse
import binascii
import hashlib
import json
import os
from pathlib import Path
import statistics
import struct
import subprocess
import tempfile
from datetime import datetime, timezone
from zipfile import ZipFile

from run import HERE, command, snapshot

SUBMISSION = "c4fd2a961f177a2f49970ca1758bde1a676a2fd7b3e62ea0e0c0593955902ab7"
# Digest of the .rsp in the authors' KAT_Check/KAT-Squirrels-V-50725632.sha256.
RESPONSE = "124b25f975e84177fbe2fac8d4c46aad5c2493598f5baa3b57910a189bc9f38b"
SOURCES = "nist codec common param sampler shake sign vector".split()


def sha256(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def prepare_keys(archive, dest):
    digest = hashlib.sha256()
    count = 0
    with ZipFile(archive) as z, z.open("KAT-Squirrels-V-50725632.rsp") as rsp, dest.open("wb") as out:
        record = {}
        for line in rsp:
            digest.update(line)
            field, sep, data = line.partition(b" = ")
            if not sep:
                continue
            if field in (b"pk", b"sk", b"msg", b"sm"):
                record[field] = binascii.unhexlify(data.rstrip())
            if field == b"sm":
                pk, sk, msg, sm = (record[k] for k in (b"pk", b"sk", b"msg", b"sm"))
                out.write(struct.pack("=II", len(msg), len(sm)))
                for item in (pk, sk, msg, sm):
                    out.write(item)
                record.clear()
                count += 1
    if count != 10 or digest.hexdigest() != RESPONSE:
        raise ValueError("Unexpected Squirrels-V response file")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--submission", required=True, type=Path)
    parser.add_argument("--kat", required=True, type=Path)
    parser.add_argument("--include", action="append", type=Path, default=[],
                        help="extra development-header directory (repeatable)")
    parser.add_argument("--cpu", type=int, default=2)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if sha256(args.submission) != SUBMISSION or args.cpu not in os.sched_getaffinity(0):
        parser.error("Check submission checksum and CPU affinity")
    output = args.output.resolve()
    harness = HERE / "bench_squirrels.c"
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        with ZipFile(args.submission) as z:
            names = [f"Optimized_Implementation/squirrels-V/{s}.c" for s in SOURCES]
            names += [f"Optimized_Implementation/squirrels-V/{h}.h" for h in ("api", "inner", "param", "fpr")]
            names += ["KAT/generator/katrng.c", "KAT/generator/katrng.h"]
            for name in names:
                (work / Path(name).name).write_bytes(z.read(name))
        # Only key generation requires linking FLINT; the shared header uses its types.
        flags = ["-O3", "-march=native", "-DSQUIRRELS_LEVEL=5", "-ffunction-sections",
                 "-fdata-sections", "-I.", "-I/usr/include/flint"]
        flags += [f"-I{p.resolve()}" for p in args.include]
        build = ["gcc", *flags, str(harness), *(s + ".c" for s in SOURCES),
                 "katrng.c", "-Wl,--gc-sections", "-lm", "-o", "bench"]
        subprocess.run(build, cwd=work, check=True)
        keys = work / "test-keys.bin"
        prepare_keys(args.kat, keys)
        output.mkdir(parents=True, exist_ok=False)
        metadata = {
            "submission_sha256": SUBMISSION, "kat_response_sha256": RESPONSE,
            "driver_sha256": sha256(Path(__file__)), "harness_sha256": sha256(harness),
            "binary_sha256": sha256(work / "bench"), "build_command": build,
            "compiler": command(["gcc", "--version"]), "kernel": command(["uname", "-srmo"]),
            "cpu": command(["lscpu"]), "topology": command(["lscpu", "-e=CPU,CORE,MAXMHZ"]),
            "pinned_cpu": args.cpu, "power_before": snapshot(),
            "started_utc": datetime.now(timezone.utc).isoformat(),
        }
        raw = output / "squirrels-v.jsonl"
        with keys.open("rb") as inputs, raw.open("w") as log:
            subprocess.run(["taskset", "-c", str(args.cpu), str(work / "bench")],
                           stdin=inputs, stdout=log, check=True)
        metadata.update(power_after=snapshot(), finished_utc=datetime.now(timezone.utc).isoformat())
        (output / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")

    rows = [json.loads(line) for line in raw.read_text().splitlines()]
    settings, rounds = rows[0], rows[1:-1]
    if rows[-1] != {"type": "complete", "ok": True} or len(rounds) != settings["rounds"]:
        raise ValueError("Incomplete run")
    summary = {}
    for op, count in (("sign", "signatures_per_round"), ("verify", "verifications_per_round")):
        values = [r[f"{op}_total_ns"] / settings[count] / 1000 for r in rounds]
        summary[op] = dict(median_round_mean_us=statistics.median(values),
                           min_round_mean_us=min(values), max_round_mean_us=max(values))
    summary["signature_bytes"] = dict(min=min(r["signature_min_bytes"] for r in rounds),
                                      max=max(r["signature_max_bytes"] for r in rounds),
                                      mean=sum(r["signature_total_bytes"] for r in rounds) /
                                      (len(rounds) * settings["signatures_per_round"]))
    (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
