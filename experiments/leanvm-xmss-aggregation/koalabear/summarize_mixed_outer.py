#!/usr/bin/env python3
"""Validate and summarize the terminal BLAKE2s-root experiment's JSONL logs."""
import argparse
import hashlib
import json
import re
import statistics
from pathlib import Path


def summarize(folder):
    assert (folder / 'DONE').read_text().strip() == 'done'
    labels = [f'n{n}-r{rate}-{mode}' for n in (250, 500)
              for rate in (1, 3) for mode in ('poseidon', 'blake2s')]
    assert (folder / 'completed.tsv').read_text().splitlines() == [f'{x}\tok' for x in labels]
    assert '1 passed; 0 failed' in (folder / 'hash-tests.log').read_text()
    rows = []
    hashes = {}
    for label in labels + ['smoke']:
        log = folder / f'{label}.jsonl'
        events = [json.loads(line) for line in log.read_text().splitlines()]
        leaf = [e for e in events if e['event'] == 'leaf']
        root = [e for e in events if e['event'] == 'root']
        verify = [e for e in events if e['event'] == 'verify']
        checks = [e for e in events if e['event'] == 'checks']
        assert len(leaf) == 2 and [e['index'] for e in leaf] == [0, 1]
        assert [e['trial'] for e in root] == list(range(2 if label == 'smoke' else 4))
        assert [e['trial'] for e in verify] == list(range(30))
        assert all(e['verified'] for e in leaf + root)
        assert len(checks) == 1 and all(v is True for k, v in checks[0].items() if k != 'event')
        timing = (folder / f'{label}.time').read_text()
        assert 'Exit status: 0' in timing
        rss = int(re.search(r'Maximum resident set size \(kbytes\): (\d+)', timing)[1])
        for file in (log, folder / f'{label}.time'):
            hashes[file.name] = hashlib.sha256(file.read_bytes()).hexdigest()
        if label == 'smoke':
            continue
        n, rate, mode = re.fullmatch(r'n(\d+)-r(\d+)-(.*)', label).groups()
        assert all(e['mode'] == mode for e in root)
        assert all(e['votes'] == int(n) for e in leaf)
        root_mean = statistics.mean(e['seconds'] for e in root[1:])
        # One timed call per leaf, not a multi-trial leaf median.
        leaf_sum = sum(e['seconds'] for e in leaf)
        rows.append(dict(label=label, votes=2*int(n), leaf_votes=int(n), rate=f'1/{2**int(rate)}',
            root_hash=mode, root_prove_mean_s=root_mean,
            leaf_prove_sum_s=leaf_sum, sequential_estimate_s=leaf_sum+root_mean,
            verify_mean_ms=statistics.mean(e['ms'] for e in verify),
            verify_median_ms=statistics.median(e['ms'] for e in verify),
            estimated_proof_bytes=root[-1]['estimated_proof_bytes'],
            serialized_without_keys_bytes=root[-1]['serialized_without_keys_bytes'],
            peak_rss_gib=rss/(1024**2), negative_controls_passed=True))
    return dict(base_commit='159465781266ae0fe582bb54e7b8b189e3ca74f7',
                root_proving_samples=3, verification_samples=30,
                leaf_proving_samples_per_leaf=1, rows=rows, sha256=hashes)

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('folder', type=Path)
    args = parser.parse_args()
    result = summarize(args.folder)
    (args.folder / 'summary.json').write_text(json.dumps(result, indent=2)+'\n')
    for r in result['rows']:
        print(f"{r['votes']:4} {r['rate']:4} {r['root_hash']:8} root {r['root_prove_mean_s']:.3f}s; "
              f"verify {r['verify_mean_ms']:.2f}ms; estimate {r['estimated_proof_bytes']/1024:.1f}KiB; "
              f"encoded {r['serialized_without_keys_bytes']/1024:.1f}KiB; peak {r['peak_rss_gib']:.2f}GiB")
