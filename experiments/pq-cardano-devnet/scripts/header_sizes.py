#!/usr/bin/env python3
"""Derive header sizes for the saved 100-block runs; see README.md.

Applies to the recorded source revisions and steady-state OpCert format.
The trace reports header + body + 10, with a four-byte empty Conway body.
Only the encoded block number, slot number and body-size integers vary
within a run. A1 shares A's header format, and E shares C's.
"""
import argparse
import json
from pathlib import Path
from statistics import median

RESULTS = Path(__file__).resolve().parents[1] / "results" / "100-blocks-mainnet-interval"


def uint_size(value):
    for limit, width in ((24, 1), (256, 2), (65536, 3), (2**32, 5), (2**64, 9)):
        if 0 <= value < limit:
            return width
    raise ValueError(f"Not a CBOR uint64: {value}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('results', nargs='?', type=Path, default=RESULTS)
    args = parser.parse_args()
    runs = {
        name: json.loads((args.results / f"{name}.json").read_text())["blocks"]
        for name in ("A", "A1", "B", "C", "D", "E")
    }
    fixed = {}
    for name in ("A", "B", "C", "D"):
        sizes = {
            b["size"] - 10 - 4 - uint_size(b["blockNo"])
            - uint_size(b["slot"]) - uint_size(4)
            for b in runs[name]
        }
        if len(sizes) != 1:
            raise ValueError(f"Unexpected variable header fields in run {name}")
        fixed[name] = sizes.pop()

    print("run,header_min_bytes,header_median_bytes,header_max_bytes")
    for name, reference in (("A", "A"), ("A1", "A"), ("B", "B"),
                            ("C", "C"), ("D", "D"), ("E", "C")):
        headers = []
        for b in runs[name]:
            base = fixed[reference] + uint_size(b["blockNo"]) + uint_size(b["slot"])
            candidates = []
            for width in (1, 2, 3, 5, 9):
                header = base + width
                body = b["size"] - 10 - header
                if body >= 0 and uint_size(body) == width:
                    candidates.append((header, body))
            if len(candidates) != 1:
                raise ValueError(f"Ambiguous header size: {name}, {b['block']}")
            header, body = candidates[0]
            if name in fixed and body != 4:
                raise ValueError(f"Nonempty body in run {name}")
            headers.append(header)
        print(f"{name},{min(headers)},{median(headers):g},{max(headers)}")


if __name__ == "__main__":
    main()
