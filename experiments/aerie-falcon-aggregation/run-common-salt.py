#!/usr/bin/env python3
"""Compare common and individual salts using a recorded native or AVX2 build."""
import argparse
from collections import defaultdict
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import random
import statistics
import subprocess

from run import AKITA, REVISION, sha256


def summarize(output):
    assert (output / 'DONE').is_file(), 'Run is incomplete'
    groups = defaultdict(list)
    for line in (output / 'trials.jsonl').read_text().splitlines():
        row = json.loads(line)
        assert (output / (row['label'] + '.exit')).read_text().strip() == '0'
        groups[row['degree'], row['records'], row['salt_mode']].append(row)
    expected = {(d, n, mode) for d in (512, 1024) for n in (500, 1000)
                for mode in ('common', 'per-record')}
    assert set(groups) == expected
    assert (output / 'salt-binding-controls.exit').read_text().strip() == '0'
    assert '1 passed; 0 failed' in (output / 'salt-binding-controls.stdout').read_text()
    summary = []
    for (degree, records, mode), rows in sorted(groups.items()):
        assert sorted(row['trial'] for row in rows) == list(range(1, 8))
        metrics = {}
        for name in rows[0]['metrics']:
            if name in ('records', 'commit_groups_ms'):
                continue
            values = [float(row['metrics'][name]) for row in rows]
            metrics[name] = dict(median=statistics.median(values), min=min(values), max=max(values))
        summary.append(dict(degree=degree, records=records, salt_mode=mode, trials=len(rows),
                            metrics=metrics,
                            peak_rss_mib_max=max(row['peak_rss_kib'] for row in rows) / 1024))
    (output / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    lines = ['| Falcon | Signatures | Salt mode | Prove (ms) | Verify, 1 thread (ms) | Aggregate (KiB) | Peak RSS (MiB) |',
             '|---|---:|---|---:|---:|---:|---:|']
    for row in summary:
        m = row['metrics']
        lines.append(f"| {row['degree']} | {row['records']} | {row['salt_mode']} | "
                     f"{m['prove_ms']['median']:.1f} | {m['verify_single_thread_ms']['median']:.1f} | "
                     f"{m['envelope_bytes']['median'] / 1024:.2f} | {row['peak_rss_mib_max']:.1f} |")
    (output / 'summary.md').write_text('\n'.join(lines) + '\n')
    print('\n'.join(lines))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('checkout', type=Path)
    parser.add_argument('reference_run', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--backend', choices=['native', 'avx2'],
                        help='Defaults to the reference run\'s backend')
    parser.add_argument('--summarize-only', action='store_true')
    args = parser.parse_args()
    checkout, reference, output = (p.resolve() for p in
                                   (args.checkout, args.reference_run, args.output))
    if args.summarize_only:
        summarize(output)
        return
    assert output != reference and not (output / 'metadata.json').exists(), 'Use a fresh directory'
    output.mkdir(parents=True, exist_ok=True)
    baseline = json.loads((reference / 'metadata.json').read_text())
    assert (reference / 'DONE').is_file()
    backend = args.backend or baseline.get('backend', 'native')
    assert baseline.get('backend', 'native') == backend, 'Reference backend differs'
    rustflags = '-C target-cpu=native' if backend == 'native' else '-C target-cpu=haswell'
    assert baseline['rustflags'] == rustflags
    assert baseline['revision'] == REVISION and baseline['akita_revision'] == AKITA
    binary = Path(baseline['binary'])
    assert sha256(binary) == baseline['binary_sha256']
    assert sha256(checkout / 'Cargo.lock') == baseline['lockfile_sha256']
    old_fixtures = json.loads((reference / 'fixture-hashes.json').read_text())
    assert all(sha256(reference / name) == digest for name, digest in old_fixtures.items())
    expected_sizes = {}
    expected_dispatch = None
    for line in (reference / 'trials.jsonl').read_text().splitlines():
        row = json.loads(line)
        key = row['degree'], row['records']
        size = int(row['metrics']['envelope_bytes'])
        assert expected_sizes.setdefault(key, size) == size
        dispatch = {key: row['provenance'][key]
                    for key in ('keccak_backend', 'simd_backend')}
        if expected_dispatch is None:
            expected_dispatch = dispatch
        assert dispatch == expected_dispatch, 'Reference dispatch is inconsistent'
    assert expected_dispatch is not None, 'Reference run has no measured trials'

    env = os.environ.copy()
    for key in list(env):
        if key.startswith(('AERIE_', 'AKITA_')) or key in ('GLIBC_TUNABLES', 'CARGO_TARGET_DIR'):
            del env[key]
    env.pop('CARGO_ENCODED_RUSTFLAGS', None)
    env.update(baseline.get('backend_environment', {}))
    env.update(PATH=str(Path.home() / '.cargo/bin') + ':' + env.get('PATH', ''),
               RUSTFLAGS=baseline['rustflags'], RAYON_NUM_THREADS='16')

    def capture(command):
        return subprocess.check_output(command, cwd=checkout, env=env, text=True).strip()

    assert capture(['git', 'rev-parse', 'HEAD']) == REVISION
    assert not capture(['git', 'status', '--porcelain'])
    assert capture(['lscpu', '-e=CPU,CORE,SOCKET,NODE']) == baseline['cpu_topology']
    metadata = dict(baseline)
    metadata.update(experiment=f'common-salt-{backend}', backend=backend,
                    salt_modes=['common', 'per-record'],
                    salt_mode='mixed', reference_run=str(reference),
                    fixture_directories={'common': str(output / 'fixtures'),
                                         'per-record': str(reference / 'fixtures')},
                    started_utc=datetime.now(timezone.utc).isoformat(),
                    load_average_start=list(os.getloadavg()), case_order_seed=20261021,
                    affinity='0-15', proving_threads=16, verification_threads=1,
                    runner_sha256=sha256(Path(__file__)),
                    rustc=capture(['rustc', '-Vv']), uname=capture(['uname', '-a']))
    metadata.pop('fixture_directory', None)
    (output / 'metadata.json').write_text(json.dumps(metadata, indent=2) + '\n')

    def execute(command, label, mode='common'):
        run_env = dict(env, AERIE_HONEST_FIXTURE_DIR=metadata['fixture_directories'][mode])
        with (output / 'commands.jsonl').open('a') as log:
            log.write(json.dumps(dict(label=label, command=command, salt_mode=mode,
                                      fixture_directory=run_env['AERIE_HONEST_FIXTURE_DIR'],
                                      started_utc=datetime.now(timezone.utc).isoformat())) + '\n')
        with (output / (label + '.stdout')).open('w') as stdout, \
             (output / (label + '.stderr')).open('w') as stderr:
            result = subprocess.run(command, cwd=checkout, env=run_env,
                                    stdout=stdout, stderr=stderr, timeout=1200)
        (output / (label + '.exit')).write_text(str(result.returncode) + '\n')
        assert result.returncode == 0, f'{label}: exit {result.returncode}'

    paired = []
    for degree in (512, 1024):
        (output / 'status.txt').write_text(f'Generating Falcon-{degree} common-salt fixtures\n')
        execute(['taskset', '-c', '0-15', str(binary), '500', '1000', f'--degree={degree}',
                 '--common-salt', '--generate-honest-fixtures-only'], f'fixtures-{degree}')
        for size in (500, 1000):
            common, = (output / 'fixtures').glob(f'*-falcon{degree}-common-salt-{size}-*.bin')
            original = reference / 'fixtures' / common.name.replace('-common-salt', '')
            def statement(path):
                data = path.read_bytes()
                end = 12 + int.from_bytes(data[4:12], 'little')
                assert 12 < end <= len(data)
                return data[:end]
            assert statement(common) == statement(original), 'Public keys or messages differ'
            paired.append(dict(degree=degree, records=size, common_fixture=common.name,
                               per_record_fixture=original.name, statements_identical=True))
    (output / 'paired-fixtures.json').write_text(json.dumps(paired, indent=2) + '\n')
    new_fixtures = {str(p.relative_to(output)): sha256(p)
                    for p in sorted((output / 'fixtures').glob('*.bin'))}
    (output / 'fixture-hashes.json').write_text(json.dumps(new_fixtures, indent=2) + '\n')
    (output / 'reference-fixture-hashes.json').write_text(json.dumps(old_fixtures, indent=2) + '\n')

    cases = [(d, n, mode) for d in (512, 1024) for n in (500, 1000)
             for mode in ('common', 'per-record')]
    rng = random.Random(metadata['case_order_seed'])
    sequence = []
    for trial in range(1, 8):
        ordered = list(cases)
        rng.shuffle(ordered)
        sequence.extend((*case, trial) for case in ordered)
    (output / 'execution-order.json').write_text(json.dumps(sequence) + '\n')
    for number, (degree, size, mode, trial) in enumerate(sequence, 1):
        label = f'f{degree}-n{size}-{mode}-trial{trial}'
        (output / 'status.txt').write_text(f'{number}/{len(sequence)} {label}\n')
        command = ['/usr/bin/time', '-v', '-o', str(output / (label + '.time')),
                   'taskset', '-c', '0-15', str(binary), str(size), str(size), f'--degree={degree}']
        if mode == 'common':
            command.append('--common-salt')
        execute(command, label, mode)
        lines = (output / (label + '.stdout')).read_text().splitlines()
        headers = [line.split('\t') for line in lines if line.startswith('records\t')]
        data = [line.split('\t') for line in lines if line[:1].isdigit()]
        assert len(headers) == 1 and len(data) == 2
        provenance = dict(line[2:].split('\t', 1) for line in lines
                          if line.startswith('# ') and '\t' in line)
        expected = dict(salt_mode=mode, rayon_threads='16', akita_rev=AKITA,
                        git_revision=REVISION, parameter_set=f'Falcon-{degree}',
                        profiled='false', heap_profile='none', **expected_dispatch)
        assert all(provenance[key] == value for key, value in expected.items()), provenance
        stderr = (output / (label + '.stderr')).read_text()
        assert stderr.count(f'# honest inputs: records={size} source=canonical-cache ') == 2
        for values in data:
            assert len(headers[0]) == len(values)
            metrics = dict(zip(headers[0], values))
            assert int(metrics['records']) == size
            if mode == 'per-record':
                assert int(metrics['envelope_bytes']) == expected_sizes[degree, size]
        usage = (output / (label + '.time')).read_text().splitlines()
        rss = int(next(line.split(':', 1)[1] for line in usage
                       if 'Maximum resident set size (kbytes)' in line))
        row = dict(label=label, degree=degree, records=size, salt_mode=mode, trial=trial,
                   threads=16, affinity='0-15', metrics=metrics, provenance=provenance,
                   peak_rss_kib=rss, command=command)
        with (output / 'trials.jsonl').open('a') as log:
            log.write(json.dumps(row) + '\n')
        print(f"{number}/{len(sequence)} {label}: verify1={metrics['verify_single_thread_ms']} ms; "
              f"bytes={metrics['envelope_bytes']}", flush=True)

    (output / 'status.txt').write_text('Running salt and mode binding control\n')
    cargo = ['cargo']
    if backend == 'avx2':
        cargo += ['--config', str(reference / 'vendor-config.toml')]
    cargo += ['--offline', 'test', '--locked', '--release', '-p', 'aerie-prover']
    if backend == 'avx2':
        cargo += ['-p', 'aerie-simd', '-p', 'aerie-keccak', '--features',
                  'aerie-simd/backend-override,aerie-keccak/backend-override']
    execute(['taskset', '-c', '0-15', *cargo, '--lib',
             'common_salt_roundtrip_binds_mode_and_salt', '--', '--test-threads=1'],
            'salt-binding-controls')
    assert '1 passed; 0 failed' in (output / 'salt-binding-controls.stdout').read_text()
    assert sha256(binary) == baseline['binary_sha256']
    assert sha256(checkout / 'Cargo.lock') == baseline['lockfile_sha256']
    assert capture(['git', 'rev-parse', 'HEAD']) == REVISION
    assert not capture(['git', 'status', '--porcelain'])
    assert all(sha256(reference / name) == digest for name, digest in old_fixtures.items())
    assert all(sha256(output / name) == digest for name, digest in new_fixtures.items())
    (output / 'completion.json').write_text(json.dumps(dict(
        finished_utc=datetime.now(timezone.utc).isoformat(), measured_trials=len(sequence),
        warmups=len(sequence), binary_and_fixtures_unchanged=True), indent=2) + '\n')
    (output / 'DONE').write_text('56 measured trials; one discarded warmup per trial\n')
    summarize(output)
    (output / 'status.txt').write_text('Complete\n')


if __name__ == '__main__':
    main()
