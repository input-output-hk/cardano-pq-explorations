#!/usr/bin/env python3
"""Compare PQ block-size runs using observed sizes and forge-to-adoption times."""
import argparse
import csv
import json
from pathlib import Path
import statistics

from header_sizes import uint_size
from summarise import percentile

ROOT = Path(__file__).resolve().parents[1]


def load(directory, name):
    return (json.loads((directory / f'{name}.json').read_text()),
            json.loads((directory / f'{name}.manifest.json').read_text()))


def body_size(block, fixed):
    base = fixed + uint_size(block['blockNo']) + uint_size(block['slot'])
    candidates = []
    for width in (1, 2, 3, 5, 9):
        body = block['size'] - 10 - base - width
        if body >= 0 and uint_size(body) == width:
            candidates.append(body)
    if len(candidates) != 1:
        raise ValueError(f'Ambiguous encoded body size for {block["block"]}')
    return candidates[0]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('results', type=Path)
    ap.add_argument('--baseline', type=Path,
                    default=ROOT / 'results/100-blocks-mainnet-interval')
    args = ap.parse_args()
    empty, empty_manifest = load(args.baseline, 'C')
    fixed_sizes = {b['size'] - 10 - 4 - uint_size(b['blockNo'])
                   - uint_size(b['slot']) - uint_size(4) for b in empty['blocks']}
    if len(fixed_sizes) != 1:
        raise ValueError('Unexpected header variation in empty PQ baseline')
    fixed = fixed_sizes.pop()
    empty_p95 = percentile([r['adopted_ms'] for r in empty['rows']
                            if r['adopted_ms'] is not None], .95)
    empty_size = statistics.median(b['size'] for b in empty['blocks'])
    records = []
    for directory, name in [(args.baseline, 'E')] + [(args.results, f'E{s}') for s in (180, 360, 460)]:
        data, manifest = load(directory, name)
        if manifest['status'] != 'passed' or data['failures']:
            raise ValueError(f'{name}: unsuccessful run or operational failures')
        if manifest['binary_sha256'] != empty_manifest['binary_sha256']:
            raise ValueError(f'{name}: binary differs from PQ baseline')
        blocks, workload = data['blocks'], manifest['workload']
        limit = manifest['protocol_parameters']['maxBlockBodySize']
        sizes = [b['size'] for b in blocks]
        bodies = [body_size(b, fixed) for b in blocks]
        slots = sorted(b['slot'] for b in blocks)
        duration = workload['stopped_at'] - workload['started_at']
        row = {'run': name, 'body_limit_bytes': limit, 'blocks': len(blocks),
               'possible_observations': len(data['rows']),
               'median_block_bytes': statistics.median(sizes),
               'mean_block_bytes': statistics.mean(sizes),
               'median_body_bytes': statistics.median(bodies),
               'mean_body_occupancy_percent': 100 * statistics.mean(bodies) / limit,
               'blocks_at_least_90_percent_full': sum(b >= .9 * limit for b in bodies),
               'mean_block_interval_seconds': (slots[-1] - slots[0]) * float(manifest['configuration']['network']['SLOT_LENGTH']) / (len(slots) - 1),
               'offered_tx_per_second': workload['config']['rate_per_second'],
               'accepted_tx_per_second': workload['accepted_before_stop'] / duration,
               'workload_duration_seconds': duration,
               'submission_failures': workload['failed'],
               'included_at_end': workload['included_at_end']}
        for metric in ('header', 'body', 'adopted'):
            values = [r[f'{metric}_ms'] for r in data['rows'] if r[f'{metric}_ms'] is not None]
            row[f'{metric}_p50_ms'] = percentile(values, .5)
            row[f'{metric}_p95_ms'] = percentile(values, .95)
            row[f'{metric}_missing'] = len(data['rows']) - len(values)
        row['added_p95_ms_per_kB_from_empty'] = (row['adopted_p95_ms'] - empty_p95) / ((row['median_block_bytes'] - empty_size) / 1000)
        row['added_p95_ms_per_kB_from_previous'] = None
        if records:
            prev = records[-1]
            row['added_p95_ms_per_kB_from_previous'] = (row['adopted_p95_ms'] - prev['adopted_p95_ms']) / ((row['median_block_bytes'] - prev['median_block_bytes']) / 1000)
        records.append(row)
    summary = {'empty_PQ_baseline': {'run': 'C', 'median_block_bytes': empty_size,
                                    'adopted_p95_ms': empty_p95},
               'method': 'Pooled recorded block/receiver timings. Added p95 delay divided by the difference in median traced block size, using decimal kB. Body sizes derived from the recorded steady-state header encoding. Each run is a separate random block-production sample.',
               'runs': records}
    (args.results / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    with (args.results / 'comparison.csv').open('w', newline='') as out:
        writer = csv.DictWriter(out, fieldnames=list(records[0]))
        writer.writeheader()
        writer.writerows(records)
    print('| Body limit | Median block | Mean body occupancy | Adoption p50 / p95 | Added p95 ms/kB from empty | Added p95 ms/kB from previous size |')
    print('|---:|---:|---:|---:|---:|---:|')
    for r in records:
        step = r['added_p95_ms_per_kB_from_previous']
        print(f'| {r["body_limit_bytes"]/1000:g} kB | {r["median_block_bytes"]/1000:.1f} kB | {r["mean_body_occupancy_percent"]:.1f}% | {r["adopted_p50_ms"]:.1f} / {r["adopted_p95_ms"]:.1f} ms | {r["added_p95_ms_per_kB_from_empty"]:.2f} | ' + (f'{step:.2f}' if step is not None else 'n/a') + ' |')


if __name__ == '__main__':
    main()
