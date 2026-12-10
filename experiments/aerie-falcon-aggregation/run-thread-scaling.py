#!/usr/bin/env python3
"""Measure thread scaling with a recorded native or AVX2 Aerie build."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import random
import shutil
import subprocess
import time

from run import AKITA, REVISION, sha256


AFFINITIES = {1: '2', 2: '2-3', 4: '0-3', 8: '0-7', 16: '0-15', 32: '0-31'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('checkout', type=Path)
    parser.add_argument('reference_run', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--backend', choices=['native', 'avx2'], default='native')
    args = parser.parse_args()
    checkout, reference, output = (
        path.resolve() for path in (args.checkout, args.reference_run, args.output)
    )
    assert output != reference and not (output / 'metadata.json').exists(), 'Use a fresh output directory'
    output.mkdir(parents=True, exist_ok=True)
    baseline = json.loads((reference / 'metadata.json').read_text())
    assert (reference / 'DONE').is_file()
    assert baseline['revision'] == REVISION and baseline['akita_revision'] == AKITA
    assert baseline.get('backend', 'native') == args.backend
    rustflags = '-C target-cpu=native' if args.backend == 'native' else '-C target-cpu=haswell'
    assert baseline['rustflags'] == rustflags
    binary = Path(baseline['binary'])
    assert sha256(binary) == baseline['binary_sha256'], 'Original benchmark binary changed'
    assert sha256(checkout / 'Cargo.lock') == baseline['lockfile_sha256']
    expected_fixtures = json.loads((reference / 'fixture-hashes.json').read_text())
    assert all(sha256(reference / name) == digest for name, digest in expected_fixtures.items())
    expected_sizes = {}
    for line in (reference / 'trials.jsonl').read_text().splitlines():
        row = json.loads(line)
        key = row['degree'], row['records']
        size = int(row['metrics']['envelope_bytes'])
        assert expected_sizes.setdefault(key, size) == size

    env = os.environ.copy()
    for key in list(env):
        if key.startswith(('AERIE_', 'AKITA_')) or key in ('GLIBC_TUNABLES', 'CARGO_TARGET_DIR'):
            del env[key]
    cargo = ['cargo']
    dispatch_changes = []
    if args.backend == 'avx2':
        required_environment = dict(
            AERIE_SIMD_BACKEND='avx2', AERIE_KECCAK_BACKEND='avx2',
            AKITA_AVX512_NTT='0', AKITA_SCALAR_NTT='0',
            GLIBC_TUNABLES='glibc.cpu.hwcaps=-AVX512F,-AVX512VL,-AVX512BW,-AVX512DQ',
            CARGO_TARGET_DIR=str(reference / 'target'),
        )
        assert all(baseline['backend_environment'].get(key) == value
                   for key, value in required_environment.items()), 'AVX2 environment changed'
        env.update(required_environment)
        assert (reference / 'vendor-config.toml').is_file()
        assert 'avx512' not in (reference / 'target-cfg.txt').read_text()
        dispatch_changes = json.loads((reference / 'dispatch-changes.json').read_text())
        assert dispatch_changes, 'Missing runtime-dispatch patch evidence'
        assert all(sha256(reference / 'vendor' / entry['file']) == entry['sha256']
                   for entry in dispatch_changes), 'Patched dependencies changed'
        cargo += ['--config', str(reference / 'vendor-config.toml')]
    cargo += ['--offline']
    env.update(
        PATH=str(Path.home() / '.cargo/bin') + ':' + env.get('PATH', ''),
        RUSTFLAGS=rustflags,
        AERIE_HONEST_FIXTURE_DIR=str(reference / 'fixtures'),
        RAYON_NUM_THREADS='16',
    )

    def capture(command):
        return subprocess.check_output(command, cwd=checkout, env=env, text=True).strip()

    assert capture(['git', 'rev-parse', 'HEAD']) == REVISION
    assert not capture(['git', 'status', '--porcelain']), 'Checkout has local changes'
    topology = capture(['lscpu', '-e=CPU,CORE,SOCKET,NODE'])
    assert topology == baseline['cpu_topology'], 'CPU affinities require the original topology'
    metadata = dict(baseline)
    metadata.update(
        experiment=f'{args.backend}-thread-scaling', backend=args.backend,
        reference_run=str(reference), fixture_directory=str(reference / 'fixtures'),
        binary_sha256=sha256(binary), rustc=capture(['rustc', '-Vv']),
        cargo=capture(['cargo', '-V']), uname=capture(['uname', '-a']),
        lscpu=capture(['lscpu']), cpu_topology=topology,
        started_utc=datetime.now(timezone.utc).isoformat(),
        load_average_start=list(os.getloadavg()), trials_per_case=7,
        warmup_rows_per_process=1, case_order_seed=20261021,
        cpu_affinities=AFFINITIES,
        runner_sha256=sha256(Path(__file__)),
        backend_environment={key: value for key, value in env.items()
                             if key.startswith(('AERIE_', 'AKITA_')) or key in
                             ('RUSTFLAGS', 'RAYON_NUM_THREADS', 'GLIBC_TUNABLES', 'CARGO_TARGET_DIR')},
    )
    (output / 'metadata.json').write_text(json.dumps(metadata, indent=2) + '\n')
    (output / 'fixture-hashes.json').write_text(json.dumps(expected_fixtures, indent=2) + '\n')
    shutil.copy2(reference / 'build.jsonl', output / 'reference-build.jsonl')
    if args.backend == 'avx2':
        for name in ('target-cfg.txt', 'dispatch-changes.json', 'disable-avx512.patch',
                     'vendor-config.toml'):
            shutil.copy2(reference / name, output / ('reference-' + name))
        # Earlier build comparisons recorded this additional validation summary.
        if (reference / 'build-validation.json').is_file():
            shutil.copy2(reference / 'build-validation.json',
                         output / 'reference-build-validation.json')

    def execute(command, label, threads):
        with (output / (label + '.stdout')).open('w') as stdout, \
             (output / (label + '.stderr')).open('w') as stderr:
            result = subprocess.run(command, cwd=checkout,
                                    env=dict(env, RAYON_NUM_THREADS=str(threads)),
                                    stdout=stdout, stderr=stderr, timeout=1200)
        (output / (label + '.exit')).write_text(str(result.returncode) + '\n')
        assert result.returncode == 0, f'{label}: exit {result.returncode}'

    cases = [(degree, size, threads) for degree in (512, 1024)
             for size in (500, 1000) for threads in AFFINITIES]
    (output / 'cases.json').write_text(json.dumps(cases) + '\n')
    rng = random.Random(metadata['case_order_seed'])
    sequence = []
    for trial in range(1, 8):
        ordered = list(cases)
        rng.shuffle(ordered)
        sequence.extend((degree, size, threads, trial) for degree, size, threads in ordered)
    (output / 'execution-order.json').write_text(json.dumps(sequence) + '\n')

    for number, (degree, size, threads, trial) in enumerate(sequence, 1):
        label = f'f{degree}-n{size}-t{threads}-trial{trial}'
        (output / 'status.txt').write_text(f'{number}/{len(sequence)} {label}\n')
        affinity = AFFINITIES[threads]
        command = ['/usr/bin/time', '-v', '-o', str(output / (label + '.time')),
                   'taskset', '-c', affinity, str(binary), str(size), str(size),
                   f'--degree={degree}']
        started = datetime.now(timezone.utc).isoformat()
        execute(command, label, threads)
        lines = (output / (label + '.stdout')).read_text().splitlines()
        headers = [line.split('\t') for line in lines if line.startswith('records\t')]
        data = [line.split('\t') for line in lines if line[:1].isdigit()]
        assert len(headers) == 1 and len(data) == 2, label
        provenance = dict(line[2:].split('\t', 1) for line in lines
                          if line.startswith('# ') and '\t' in line)
        simd = 'avx2' if args.backend == 'avx2' else 'avx512'
        expected = {'salt_mode': 'per-record', 'rayon_threads': str(threads),
                    'akita_rev': AKITA, 'git_revision': REVISION,
                    'parameter_set': f'Falcon-{degree}', 'profiled': 'false',
                    'heap_profile': 'none', 'keccak_backend': simd,
                    'simd_backend': f'small_signed_dot={simd};key_unpack={simd}'}
        assert all(provenance[key] == value for key, value in expected.items()), provenance
        stderr = (output / (label + '.stderr')).read_text()
        assert stderr.count(f'# honest inputs: records={size} source=canonical-cache ') == 2
        for values in data:
            assert len(headers[0]) == len(values), label
            row = dict(zip(headers[0], values))
            assert int(row['records']) == size
            assert int(row['envelope_bytes']) == expected_sizes[degree, size]
        metrics = dict(zip(headers[0], data[1]))
        usage = dict(line.strip().split(': ', 1) for line in
                     (output / (label + '.time')).read_text().splitlines() if ': ' in line)
        record = dict(label=label, degree=degree, records=size, threads=threads,
                      trial=trial, affinity=affinity, started_utc=started,
                      peak_rss_kib=int(usage['Maximum resident set size (kbytes)']),
                      process_user_seconds=float(usage['User time (seconds)']),
                      process_system_seconds=float(usage['System time (seconds)']),
                      metrics=metrics, provenance=provenance, command=command)
        with (output / 'trials.jsonl').open('a') as file:
            file.write(json.dumps(record) + '\n')
        print(f"{number}/{len(sequence)} {label} prove={metrics['prove_ms']} ms "
              f"verify1={metrics['verify_single_thread_ms']} ms", flush=True)
        time.sleep(0.25)

    (output / 'status.txt').write_text('Running changed-message rejection controls\n')
    control_command = cargo + ['test', '--locked', '--release', '-p', 'aerie-invariants']
    if args.backend == 'avx2':
        control_command += ['-p', 'aerie-simd', '-p', 'aerie-keccak', '--features',
                            'aerie-simd/backend-override,aerie-keccak/backend-override']
    execute(['taskset', '-c', '0-15'] + control_command + ['--test', 'invariants',
             'a_proof_does_not_verify_when_only_the_external_message_changes',
             '--', '--test-threads=1'], 'message-binding-controls', 16)
    assert '1 passed; 0 failed' in (output / 'message-binding-controls.stdout').read_text()
    assert sha256(binary) == metadata['binary_sha256']
    assert sha256(checkout / 'Cargo.lock') == baseline['lockfile_sha256']
    assert not capture(['git', 'status', '--porcelain'])
    assert all(sha256(reference / name) == digest for name, digest in expected_fixtures.items())
    assert all(sha256(reference / 'vendor' / entry['file']) == entry['sha256']
               for entry in dispatch_changes), 'Patched dependencies changed'
    (output / 'completion.json').write_text(json.dumps({
        'finished_utc': datetime.now(timezone.utc).isoformat(),
        'load_average_end': list(os.getloadavg()),
        'measured_trials': len(sequence), 'warmups': len(sequence),
        'binary_and_fixtures_unchanged': True,
        'patched_dependencies_unchanged': True if args.backend == 'avx2' else None,
    }, indent=2) + '\n')
    (output / 'DONE').write_text(f'{len(sequence)} measured trials; one discarded warmup per trial\n')
    (output / 'status.txt').write_text('Complete\n')


if __name__ == '__main__':
    main()
