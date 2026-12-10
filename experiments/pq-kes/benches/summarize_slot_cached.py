#!/usr/bin/env python3
"""Summarize raw timing CSVs without third-party dependencies."""
import csv
import json
import re
import statistics
import sys
from collections import defaultdict
from pathlib import Path

root = Path(sys.argv[1])
groups = defaultdict(list)
for name in ('sweep.csv', 'composition.csv', 'evolution.csv', 'upper.csv'):
    if not (root / name).exists():
        continue
    with (root / name).open() as source:
        for row in csv.reader(source):
            if len(row) != 3 or row[0] != 'time':
                continue
            label = re.sub(r'/sample=\d+|/window=\d+|/slot=\d+', '', row[1])
            if row[1].startswith('upper-'):
                label = re.sub(r'/period=\d+', '', label)
            groups[label].append(float(row[2]))
result = {}
for label, values in groups.items():
    ordered = sorted(values)
    result[label] = {
        'samples': len(values),
        'median_ms': statistics.median(values),
        'mean_ms': statistics.mean(values),
        'p95_ms': ordered[(95 * len(ordered) + 99) // 100 - 1],
        'min_ms': min(values), 'max_ms': max(values),
    }
print(json.dumps(result, indent=2, sort_keys=True))
