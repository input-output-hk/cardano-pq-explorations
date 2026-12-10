#!/usr/bin/env python3
"""Validate the completed run and summarize measured trials, excluding warmups."""
import argparse
import collections
import json
from pathlib import Path
import statistics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('results', type=Path)
    args = parser.parse_args()
    root = args.results
    assert (root/'DONE').is_file(), 'Run is incomplete'
    metadata = json.loads((root/'metadata.json').read_text())
    trials = [json.loads(line) for line in (root/'trials.jsonl').read_text().splitlines()]
    expected = {tuple(case) for case in json.loads((root/'cases.json').read_text())}
    groups = collections.defaultdict(list)
    for trial in trials:
        assert (root/(trial['label']+'.exit')).read_text().strip() == '0'
        if metadata.get('backend') == 'avx2':
            assert trial['provenance']['simd_backend'] == 'small_signed_dot=avx2;key_unpack=avx2'
            assert trial['provenance']['keccak_backend'] == 'avx2'
        groups[(trial['degree'], trial['records'], trial['threads'])].append(trial)
    assert set(groups) == expected
    assert (root/'message-binding-controls.exit').read_text().strip() == '0'
    controls = (root/'message-binding-controls.stdout').read_text()
    assert '1 passed; 0 failed' in controls, 'Rejection control did not pass'
    result = []
    for (degree, records, threads), rows in sorted(groups.items()):
        assert sorted(row['trial'] for row in rows) == list(range(1, 8))
        metrics = {}
        for metric in rows[0]['metrics']:
            if metric in ['commit_groups_ms', 'records']:
                continue
            values = [float(row['metrics'][metric]) for row in rows]
            metrics[metric] = {'median': statistics.median(values),
                               'min': min(values), 'max': max(values)}
        result.append({'degree': degree, 'records': records, 'threads': threads,
                       'trials': len(rows), 'metrics': metrics,
                       'peak_rss_mib_max': max(row['peak_rss_kib'] for row in rows)/1024})
    (root/'summary.json').write_text(json.dumps(result, indent=2) + '\n')
    print('| Falcon | Signatures | Workers | Prove (ms) | Verify, 1 worker (ms) | Verify, all workers (ms) | Wire (KiB) | Peak RSS (MiB) |')
    print('|---|---:|---:|---:|---:|---:|---:|---:|')
    for row in result:
        m = row['metrics']
        print(f"| {row['degree']} | {row['records']} | {row['threads']} | "
              f"{m['prove_ms']['median']:.1f} | {m['verify_single_thread_ms']['median']:.1f} | "
              f"{m['verify_parallel_ms']['median']:.1f} | {m['envelope_bytes']['median']/1024:.2f} | "
              f"{row['peak_rss_mib_max']:.1f} |")
    print(f'Validated {len(trials)} trials and the changed-message rejection control for both parameter sets.')


if __name__ == '__main__':
    main()
