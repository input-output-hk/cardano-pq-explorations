#!/usr/bin/env python3
"""Summarise the measured block/receiver pairs without treating them as independent trials."""
import argparse
import json
from pathlib import Path
import random
import statistics


def percentile(values, p):
    xs = sorted(values)
    k = (len(xs) - 1) * p
    low = int(k)
    return xs[low] + (xs[min(low + 1, len(xs) - 1)] - xs[low]) * (k - low)


def block_bootstrap_difference(left, right):
    # Resample whole blocks, keeping their receiver observations together.
    def groups(rows):
        result = {}
        for row in rows:
            if row['adopted_ms'] is not None:
                result.setdefault(row['block'], []).append(row['adopted_ms'])
        return list(result.values())
    a, b = groups(left), groups(right)
    rng = random.Random(20261005)
    differences = []
    for _ in range(2000):
        aa = [v for group in rng.choices(a, k=len(a)) for v in group]
        bb = [v for group in rng.choices(b, k=len(b)) for v in group]
        differences.append(statistics.median(bb) - statistics.median(aa))
    return [round(percentile(differences, p), 2) for p in (.025, .975)]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('results', type=Path)
    args = ap.parse_args()
    summary, data = {}, {}
    for name in ['A', 'A1', 'B', 'C', 'D', 'E']:
        d = json.loads((args.results / (name + '.json')).read_text())
        m = json.loads((args.results / (name + '.manifest.json')).read_text())
        data[name] = d
        sizes = [b['size'] for b in d['blocks'] if b['size'] is not None]
        record = {'blocks': len(d['blocks']), 'pairs': len(d['rows']),
                  'max_block_body_bytes': m['protocol_parameters']['maxBlockBodySize'],
                  'block_bytes': {'min': min(sizes), 'median': statistics.median(sizes),
                                  'mean': statistics.mean(sizes), 'max': max(sizes)},
                  'failures': d['failures'], 'workload': m.get('workload')}
        network = m['configuration']['network']
        slot_length = float(network['SLOT_LENGTH'])
        slots = sorted(b['slot'] for b in d['blocks'])
        record['production'] = {
            'slot_length_seconds': slot_length,
            'active_slots_coefficient': float(network['ACTIVE_SLOTS']),
            'nominal_interval_seconds': slot_length / float(network['ACTIVE_SLOTS']),
            'measured_mean_interval_seconds':
                (slots[-1] - slots[0]) * slot_length / (len(slots) - 1) if len(slots) > 1 else None}
        for metric in ['header', 'body', 'adopted']:
            values = [r[metric + '_ms'] for r in d['rows'] if r[metric + '_ms'] is not None]
            record[metric] = {'p50_ms': round(percentile(values, .5), 4),
                              'p95_ms': round(percentile(values, .95), 4),
                              'missing': len(d['rows']) - len(values)}
        summary[name] = record
    for name, baseline in [('B', 'A'), ('C', 'A'), ('D', 'A'), ('E', 'A1')]:
        summary[name]['comparison'] = {'baseline': baseline,
            'adopted_p50_difference_ms': round(summary[name]['adopted']['p50_ms'] - summary[baseline]['adopted']['p50_ms'], 2),
            'block_bootstrap_95_percent_interval_ms': block_bootstrap_difference(data[baseline]['rows'], data[name]['rows'])}
    for name, empty in [('A1', 'A'), ('E', 'C')]:
        s = summary[name]
        s['estimated_body_occupancy_percent'] = round(100 * (s['block_bytes']['mean'] - summary[empty]['block_bytes']['median'] + 48) / s['max_block_body_bytes'], 1)
    (args.results / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    print('| Run | Block bytes, median | Header p50 / p95 (ms) | Adoption p50 / p95 (ms) |')
    print('|---|---:|---:|---:|')
    for name, s in summary.items():
        print(f'| {name} | {s["block_bytes"]["median"]:,.0f} | {s["header"]["p50_ms"]:.1f} / {s["header"]["p95_ms"]:.1f} | {s["adopted"]["p50_ms"]:.1f} / {s["adopted"]["p95_ms"]:.1f} |')


if __name__ == '__main__':
    main()
