#!/usr/bin/env python3
"""Run the unmodified upstream Aerie benchmark with recorded provenance."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

REVISION = '49b6c212c209286c536196f53618823ffdf0e899'
AKITA = 'e023b6a46143f7b23199ccecb2684192baf7b640'


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('checkout', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--backend', choices=['native', 'avx2'], default='native')
    parser.add_argument('--resume-controls', action='store_true',
                        help='Retry final controls after all measured trials completed')
    args = parser.parse_args()
    checkout, output = args.checkout.resolve(), args.output.resolve()
    if args.resume_controls:
        trials = [json.loads(line) for line in (output / 'trials.jsonl').read_text().splitlines()]
        assert len(trials) == 84, 'All measured trials must be complete'
    else:
        assert not (output / 'trials.jsonl').exists(), 'Use a fresh results directory'
    output.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env['RUSTFLAGS'] = '-C target-cpu=native' if args.backend == 'native' else '-C target-cpu=haswell'
    cargo = ['cargo']
    if args.backend == 'avx2':
        assert (output / 'vendor-config.toml').is_file(), 'Run prepare-avx2.py first'
        env.update(AERIE_SIMD_BACKEND='avx2', AERIE_KECCAK_BACKEND='avx2',
                   AKITA_AVX512_NTT='0', AKITA_SCALAR_NTT='0',
                   GLIBC_TUNABLES='glibc.cpu.hwcaps=-AVX512F,-AVX512VL,-AVX512BW,-AVX512DQ',
                   CARGO_TARGET_DIR=str(output / 'target'))
        cargo += ['--config', str(output / 'vendor-config.toml'), '--offline']
    env['AERIE_HONEST_FIXTURE_DIR'] = str(output / 'fixtures')
    env['RAYON_NUM_THREADS'] = '16'

    def capture(command):
        return subprocess.check_output(command, cwd=checkout, env=env, text=True).strip()

    assert capture(['git', 'rev-parse', 'HEAD']) == REVISION
    assert not capture(['git', 'status', '--porcelain']), 'Checkout has local changes'
    artifacts = [json.loads(line) for line in (output / 'build.jsonl').read_text().splitlines()]
    binaries = [a['executable'] for a in artifacts
                if a.get('reason') == 'compiler-artifact' and a.get('executable')
                and a['target']['name'] == 'falcon' and 'bench' in a['target']['kind']]
    assert len(binaries) == 1, binaries
    binary = Path(binaries[0])
    metadata = {
        'revision': REVISION, 'akita_revision': AKITA,
        'rustc': capture(['rustc', '-Vv']), 'cargo': capture(['cargo', '-V']),
        'uname': capture(['uname', '-a']), 'lscpu': capture(['lscpu']),
        'cpu_topology': capture(['lscpu', '-e=CPU,CORE,SOCKET,NODE']),
        'rustflags': env['RUSTFLAGS'], 'binary': str(binary),
        'binary_sha256': sha256(binary), 'lockfile_sha256': sha256(checkout / 'Cargo.lock'),
        'trials_per_case': 7, 'warmup_rows_per_process': 1,
        'salt_mode': 'per-record', 'fixture_directory': env['AERIE_HONEST_FIXTURE_DIR'],
        'backend': args.backend,
        'backend_environment': {k: v for k, v in env.items()
                                if k.startswith(('AERIE_', 'AKITA_', 'CARGO_TARGET_DIR', 'GLIBC_TUNABLES'))},
    }
    if args.resume_controls:
        assert json.loads((output / 'metadata.json').read_text()) == metadata, 'Build or environment changed'
    else:
        (output / 'metadata.json').write_text(json.dumps(metadata, indent=2) + '\n')
    subprocess.run(['git', 'archive', '--format=tar.gz', '-o', str(output/'source.tar.gz'),
                    'HEAD'], cwd=checkout, check=True)

    def execute(command, label, threads=16):
        run_env = dict(env, RAYON_NUM_THREADS=str(threads))
        with (output / (label + '.stdout')).open('w') as stdout, \
             (output / (label + '.stderr')).open('w') as stderr:
            result = subprocess.run(command, cwd=checkout, env=run_env, stdout=stdout,
                                    stderr=stderr, timeout=1200)
        (output / (label + '.exit')).write_text(str(result.returncode) + '\n')
        if result.returncode:
            raise RuntimeError(f'{label}: exit {result.returncode}')

    for degree in [512, 1024]:
        (output/'status.txt').write_text(f'Generating Falcon-{degree} fixtures\n')
        execute(['taskset', '-c', '0-15', str(binary), '8', '500', '1000', '1024',
                 f'--degree={degree}', '--generate-honest-fixtures-only'], f'fixtures-{degree}')
        execute(['taskset', '-c', '0-15', str(binary), '8', f'--degree={degree}'],
                f'smoke-{degree}')

    cases = [(degree, size, threads) for degree in [512, 1024]
             for size in [500, 1000] for threads in [16, 32]]
    cases += [(degree, 1024, 16) for degree in [512, 1024]]
    cases += [(512, size, 1) for size in [500, 1000]]
    (output/'cases.json').write_text(json.dumps(cases) + '\n')
    for trial in range(1, 1 if args.resume_controls else 8):
        # Rotate the case order to avoid confounding a case with elapsed time.
        ordered = cases[trial-1:] + cases[:trial-1]
        for degree, size, threads in ordered:
            label = f'f{degree}-n{size}-t{threads}-trial{trial}'
            (output/'status.txt').write_text(label + '\n')
            affinity = '2' if threads == 1 else ('0-15' if threads == 16 else '0-31')
            command = ['/usr/bin/time', '-v', '-o', str(output/(label+'.time')),
                       'taskset', '-c', affinity, str(binary), str(size), str(size),
                       f'--degree={degree}']
            execute(command, label, threads)
            lines = (output/(label+'.stdout')).read_text().splitlines()
            headers = [line.split('\t') for line in lines if line.startswith('records\t')]
            data = [line.split('\t') for line in lines if line[:1].isdigit()]
            assert len(headers) == 1 and len(data) == 2, label
            assert len(headers[0]) == len(data[1]), label
            meta = dict(line[2:].split('\t', 1) for line in lines
                        if line.startswith('# ') and '\t' in line)
            assert meta['salt_mode'] == 'per-record'
            assert int(meta['rayon_threads']) == threads
            assert meta['akita_rev'] == AKITA
            assert meta['git_revision'] == REVISION
            assert meta['parameter_set'] == f'Falcon-{degree}'
            assert meta['profiled'] == 'false' and meta['heap_profile'] == 'none'
            if args.backend == 'avx2':
                assert meta['simd_backend'] == 'small_signed_dot=avx2;key_unpack=avx2', meta
                assert meta['keccak_backend'] == 'avx2', meta
            values = dict(zip(headers[0], data[1]))
            assert int(values['records']) == size
            time_text = (output/(label+'.time')).read_text()
            rss = int(next(line.split(':', 1)[1] for line in time_text.splitlines()
                           if 'Maximum resident set size (kbytes)' in line))
            record = {'label': label, 'degree': degree, 'records': size,
                      'threads': threads, 'trial': trial, 'affinity': affinity,
                      'peak_rss_kib': rss, 'metrics': values, 'provenance': meta,
                      'command': command}
            with (output/'trials.jsonl').open('a') as f:
                f.write(json.dumps(record) + '\n')
            print(label, values['prove_ms'], values['verify_single_thread_ms'],
                  values['envelope_bytes'], flush=True)
            time.sleep(0.25)
    (output/'status.txt').write_text('Running changed-message rejection controls\n')
    control_command = cargo + ['test', '--locked', '--release', '-p', 'aerie-invariants']
    if args.backend == 'avx2':
        control_command += ['-p', 'aerie-simd', '-p', 'aerie-keccak', '--features',
                            'aerie-simd/backend-override,aerie-keccak/backend-override']
    execute(control_command + [
             '--test', 'invariants',
             'a_proof_does_not_verify_when_only_the_external_message_changes',
             '--', '--test-threads=1'], 'message-binding-controls')
    fixture_hashes = {str(p.relative_to(output)): sha256(p)
                      for p in sorted((output/'fixtures').rglob('*')) if p.is_file()}
    (output/'fixture-hashes.json').write_text(json.dumps(fixture_hashes, indent=2) + '\n')
    assert not capture(['git', 'status', '--porcelain'])
    assert sha256(binary) == metadata['binary_sha256']
    (output/'DONE').write_text('84 measured trials; one discarded warmup per trial\n')
    (output/'status.txt').write_text('Complete\n')


if __name__ == '__main__':
    main()
