#!/usr/bin/env python3
"""Re-derive the link latencies of the v4 mainnet topology.

The shipped topology-v4-mainnet.yaml (ouroboros-leios PR #908) keeps the
real pools, stakes and blockperf edges but its latencies have three defects
compared with the v1 to v3 generator notebooks:

1. RIPE Atlas round-trip times are used as one-way latencies (the v1 to v3
   notebooks halve them);
2. samples are floored at a constant 0.5 ms instead of the pair's measured
   minimum, so 9,047 links sit at exactly 0.5 ms and 2,656 of 2,685 nodes
   form one component joined by sub-millisecond links;
3. two thirds of the node coordinates are a placeholder near 10E 49.7N, so
   distance-based checks and floors cannot be applied.

This script keeps the file unchanged except for every `latency-ms:` value,
which it redraws with the v2 notebook's rule: a normal sample from the ASN
pair's RIPE Atlas statistics, clamped to that pair's measured [min, max] and
halved. Pairs without an ASN row fall back to the country pair, then to a
generic distribution, as in the notebook. Because the RIPE minima are zero
for noisy pairs, the floor is geographic instead: for links between two
known countries, the great-circle distance between the country centroids
(table below) over 200 km/ms, the one-way speed of light in fibre; 1 ms for
links within one country or with an unresolved endpoint. Runs with a fixed
seed.

usage: fix-topology-v4.py [--in topologies/raw/topology-v4-mainnet.yaml]
                          [--out topologies/raw/topology-v4-mainnet-fixed.yaml]
Inputs (meta.json, asn_rtt_stat.csv.gz, country_rtt_stat.csv.gz) are
downloaded into the input file's directory from the pinned ouroboros-leios
commit when missing. fetch-topologies.sh runs this script and then applies
the bandwidth rewrite; it is not normally run by hand.
"""
import argparse
import collections
import csv
import gzip
import json
import os
import random
import re
import subprocess
import sys

import math

# Approximate country centroids (lat, lon) for the 58 country codes in the
# v4 metadata. Only used to bound cross-country latency from below.
CENTROID = {
    "US": (39.8, -98.6), "DE": (51.2, 10.4), "FR": (46.6, 2.3), "JP": (36.2, 138.3),
    "CA": (56.1, -106.3), "NL": (52.1, 5.3), "GB": (54.0, -2.5), "AT": (47.5, 14.6),
    "KR": (36.5, 127.9), "AU": (-25.3, 133.8), "IE": (53.4, -8.2), "SG": (1.35, 103.8),
    "CH": (46.8, 8.2), "SE": (60.1, 18.6), "IN": (20.6, 79.0), "IT": (41.9, 12.6),
    "BE": (50.5, 4.5), "CZ": (49.8, 15.5), "RO": (45.9, 24.9), "ZA": (-30.6, 22.9),
    "VN": (14.1, 108.3), "PL": (51.9, 19.1), "NZ": (-40.9, 174.9), "HK": (22.3, 114.2),
    "LT": (55.2, 23.9), "FI": (61.9, 25.7), "TW": (23.7, 121.0), "ES": (40.5, -3.7),
    "CY": (35.1, 33.4), "SI": (46.2, 14.6), "CN": (35.9, 104.2), "NO": (60.5, 8.5),
    "AR": (-38.4, -63.6), "CL": (-35.7, -71.5), "MY": (4.2, 101.9), "AE": (23.4, 53.8),
    "HU": (47.2, 19.5), "GR": (39.1, 21.8), "ID": (-0.8, 113.9), "BR": (-14.2, -51.9),
    "PT": (39.4, -8.2), "LV": (56.9, 24.6), "IL": (31.0, 34.9), "BG": (42.7, 25.5),
    "RU": (55.8, 37.6), "LI": (47.2, 9.6), "TH": (15.9, 100.9), "MX": (23.6, -102.6),
    "SK": (48.7, 19.7), "DK": (56.3, 9.5), "NC": (-20.9, 165.6), "TR": (39.0, 35.2),
    "UY": (-32.5, -55.8), "IR": (32.4, 53.7), "HR": (45.1, 15.2), "CW": (12.2, -69.0),
    "UA": (48.4, 31.2), "EE": (58.6, 25.0),
}


def geo_floor_ms(cc1, cc2):
    """One-way speed-of-light-in-fibre bound between two country centroids."""
    if cc1 == cc2 or cc1 not in CENTROID or cc2 not in CENTROID:
        return 1.0
    (lat1, lon1), (lat2, lon2) = CENTROID[cc1], CENTROID[cc2]
    p = math.pi / 180
    d = math.sin((lat2 - lat1) * p / 2) ** 2 + math.cos(lat1 * p) * math.cos(lat2 * p) * math.sin((lon2 - lon1) * p / 2) ** 2
    km = 2 * 6371 * math.asin(math.sqrt(min(1.0, d)))
    return max(1.0, km / 200.0)


COMMIT = "2aa9f7edbc09601f74bb55fa610927266e75c972"
BASE = f"https://raw.githubusercontent.com/input-output-hk/ouroboros-leios/{COMMIT}/data/simulation/pseudo-mainnet"


def fetch(path):
    if not os.path.exists(path):
        subprocess.run(["curl", "-fsSL", f"{BASE}/{os.path.basename(path)}", "-o", path], check=True)
    return path


def load_asn(path):
    rows = {}
    with gzip.open(path, "rt") as f:
        for r in csv.DictReader(f):
            rows[(int(r["asn1"]), int(r["asn2"]))] = r
    return rows


def load_country(path):
    rows = {}
    with gzip.open(path, "rt") as f:
        for r in csv.DictReader(f):
            rows[(r["cty1"], r["cty2"])] = r
    return rows


def lookup(rows, a, b):
    return rows.get((a, b)) or rows.get((b, a))


def main():
    ap = argparse.ArgumentParser()
    here = os.path.dirname(os.path.abspath(__file__))
    ap.add_argument("--in", dest="inp", default=os.path.join(here, "topologies/raw/topology-v4-mainnet.yaml"))
    ap.add_argument("--out", default=os.path.join(here, "topologies/raw/topology-v4-mainnet-fixed.yaml"))
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    topodir = os.path.dirname(args.inp)

    meta = json.load(open(fetch(os.path.join(topodir, "topology-v4-mainnet.yaml.meta.json"))))
    asn = load_asn(fetch(os.path.join(topodir, "asn_rtt_stat.csv.gz")))
    country = load_country(fetch(os.path.join(topodir, "country_rtt_stat.csv.gz")))
    # Generic fallback, as in the v2 notebook: mean of the per-pair means.
    g_avg = sum(float(r["rtt_avg"]) for r in asn.values()) / len(asn)
    g_std = sum(float(r["rtt_std"]) for r in asn.values() if r["rtt_std"]) / sum(1 for r in asn.values() if r["rtt_std"])

    rng = random.Random(args.seed)

    def draw(r, lo_cap=None):
        avg, mn, mx = float(r["rtt_avg"]), float(r["rtt_min"]), float(r["rtt_max"])
        std = float(r["rtt_std"]) if r.get("rtt_std") else None
        avg, mx = min(avg, 1000.0), min(mx, 1000.0)
        rtt = avg if std is None else max(mn, min(mx, rng.gauss(avg, std)))
        return rtt / 2.0  # one way

    src = {"asn": 0, "country": 0, "generic": 0, "floored": 0}

    def latency(a, b):
        A, B = meta[a], meta[b]
        # Unresolved ASNs appear as 0 in the RIPE table, as in the notebooks.
        r = lookup(asn, A["asn"] or 0, B["asn"] or 0)
        if r:
            lat = draw(r); src["asn"] += 1
        else:
            rc = lookup(country, A["cc"], B["cc"]) if (A["cc"] and B["cc"]) else None
            if rc:
                lat = draw(rc); src["country"] += 1
            else:
                lat = max(50.0, min(1000.0, rng.gauss(g_avg, g_std))) / 2.0; src["generic"] += 1
        floor = geo_floor_ms(A["cc"], B["cc"])
        if lat < floor:
            lat = floor; src["floored"] += 1
        return lat

    out = []
    cur = peer = None
    n_links = 0
    lats = []
    with open(args.inp) as f:
        for line in f:
            m = re.match(r"^  (\S+):\s*$", line)
            if m:
                cur = m.group(1)
            m = re.match(r"^      (\S+):\s*$", line)
            if m:
                peer = m.group(1)
            m = re.match(r"^(\s+latency-ms: )([0-9.]+)\s*$", line)
            if m:
                lat = latency(cur, peer)
                lats.append(lat); n_links += 1
                line = f"{m.group(1)}{lat:.4f}\n"
            out.append(line)
    with open(args.out, "w") as f:
        f.writelines(out)

    lats.sort()
    print(f"wrote {args.out}: {n_links} links; latency source asn {src['asn']}, country {src['country']}, "
          f"generic {src['generic']}; floored {src['floored']}")
    print(f"latency ms: min {lats[0]:.2f} p10 {lats[len(lats)//10]:.1f} p50 {lats[len(lats)//2]:.1f} "
          f"p90 {lats[9*len(lats)//10]:.1f} max {lats[-1]:.1f}; sub-ms links {sum(1 for l in lats if l < 1)}")


if __name__ == "__main__":
    main()
