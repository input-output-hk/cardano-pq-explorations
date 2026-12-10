"""Count SHA-256 builtin calls on the table's standalone verification vectors.

Run after `aiken build`; source and execution-cost measurements are unchanged.
Instrumentation runs in a temporary copy and its execution units are discarded.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


CASES = {
    ("slhdsa/fips_test", "slhdsa_fips_verify_valid"): "SLH-DSA-SHA2-128s",
    ("fd24/verify_test", "b10_verify_valid"): "B-10",
    ("fd24/verify_test", "e2_verify_valid"): "E-2",
    ("fd24/verify_test", "e6_verify_valid"): "E-6",
    ("fd24/verify_test", "h5_verify_valid"): "H-5",
    ("fd24/verify_test", "h5_verify_valid_2"): "H-5 (vector 2)",
    ("fd24/verify_test", "i12_verify_valid"): "I-12",
    ("fd24/verify_test", "i12_verify_valid_2"): "I-12 (vector 2)",
    ("wcfc/verify_test", "wcfc_verify_valid"): "SPHINCS+C",
    ("porsfp/verify_test", "porsfp_verify_valid"): "PORS+FP",
    ("lmots_test", "lmots_verify_valid"): "LM-OTS N32/W4",
    ("wots/rfc_test", "wots_rfc_verify_valid"): "WOTS+ SHA-256 w=16",
    ("lms_test", "lms_verify_valid"): "LMS height 10, LM-OTS N32/W4",
    ("xmss/rfc_test", "xmss_rfc_verify_valid"): "XMSS-SHA2_10_256",
}


def check_sha256_syntax(source, path):
    # Ignore comments and strings when checking how the builtin is referenced.
    code = re.sub(r'"(?:\\.|[^"\\])*"|//[^\n]*', ' ', source)
    if (re.search(r"\.\s*sha2_256\b", code)
            or re.search(r"\bsha2_256\s+as\b", code)):
        raise RuntimeError(
            f"Cannot instrument {path}: qualified or aliased SHA-256 references "
            "are unsupported; import sha2_256 directly from aiken/builtin"
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    sources = sorted((root / "lib").rglob("*.ak")) + [
        root / "aiken.toml", root / "aiken.lock", Path(__file__).resolve()
    ]
    hashes = {
        str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).hexdigest()
        for p in sources
    }
    with tempfile.TemporaryDirectory(prefix="plutus-hash-count-") as temp:
        target = Path(temp)
        for name in ["aiken.toml", "aiken.lock"]:
            shutil.copy2(root / name, target / name)
        for name in ["lib", "validators", "build/packages"]:
            shutil.copytree(root / name, target / name)
        for path in (target / "lib").rglob("*.ak"):
            source = path.read_text()
            check_sha256_syntax(source, path)
            if not re.search(r"\bsha2_256\s*\(", source):
                continue
            source, matches = re.subn(
                r"(use aiken/builtin\.\{)(.*?)(\})",
                lambda m: m[1] + re.sub(r"\bsha2_256\s*,?", "", m[2]) + m[3],
                source, flags=re.S,
            )
            if not matches:
                raise RuntimeError(f"Cannot instrument {path}")
            path.write_text("use hash_counter.{sha2_256}\n" + source)
        (target / "lib/hash_counter.ak").write_text(
            'use aiken/builtin\n\n'
            'pub fn sha2_256(input: ByteArray) -> ByteArray {\n'
            '  trace @"SHA256_CALL"\n'
            '  builtin.sha2_256(input)\n}\n'
        )
        command = ["aiken", "check", "--exact-match"]
        for module, test in CASES:
            command.extend(["-m", f"{module}.{{{test}}}"])
        run = subprocess.run(
            command, cwd=target, check=True, capture_output=True,
            text=True, timeout=180,
        )
        data = json.loads(run.stdout)
    assert data["summary"]["total"] == data["summary"]["passed"] == len(CASES)
    results = []
    for module in data["modules"]:
        for test in module["tests"]:
            traces = test.get("traces", [])
            assert traces and all(t == "SHA256_CALL" for t in traces)
            results.append({
                "scheme": CASES[(module["name"], test["title"])],
                "module": module["name"], "test": test["title"],
                "sha256_calls": len(traces), "status": test["status"],
            })
    result = {
        "method": "One trace per SHA-256 builtin call in a temporary source copy",
        "scope": "Standalone verification of the selected valid signatures; excludes vault logic",
        "unit": "Complete SHA-256 calls, not compression-function rounds or chain steps",
        "aiken": subprocess.check_output(["aiken", "--version"], text=True).strip(),
        "source_sha256": hashes,
        "results": results,
    }
    encoded = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.write_text(encoded)
    else:
        print(encoded, end="")


if __name__ == "__main__":
    main()
