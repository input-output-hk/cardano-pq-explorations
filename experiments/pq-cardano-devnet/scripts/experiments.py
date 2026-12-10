#!/usr/bin/env python3
"""Build and measure the reproducible PQ diffusion matrix."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import hashlib
import json
import math
import os
import platform
import re
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
REPO = ROOT.parents[1]
HARNESS = ROOT / 'dozen-devnet'
NODES = ['bp1', 'bp2', 'bp3'] + [f'relay{g}{r}' for g in range(1, 4) for r in range(1, 4)]


def stamp():
    return datetime.now(timezone.utc).isoformat()


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + '\n')


def command(args, **kw):
    return subprocess.run(list(map(str, args)), check=True, **kw)


def output(args):
    return command(args, capture_output=True, text=True, timeout=120).stdout.strip()


def sha(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()


def source_revisions(node_dir, build_dir):
    """Read the checkouts used by the build, not unrelated submodule directories."""
    revisions = {'cardano-node': output(['git', '-C', node_dir, 'rev-parse', 'HEAD'])}
    for checkout in sorted((build_dir / 'dist-newstyle/src').iterdir()):
        if not (checkout / '.git').exists():
            continue
        remote = output(['git', '-C', checkout, 'remote', 'get-url', 'origin'])
        name = remote.rstrip('/').rsplit('/', 1)[-1].removesuffix('.git')
        revisions[name] = output(['git', '-C', checkout, 'rev-parse', 'HEAD'])
    expected = {'cardano-node', 'cardano-base', 'cardano-ledger', 'kes-agent',
                'ouroboros-consensus', 'ouroboros-network'}
    if not expected <= revisions.keys():
        raise RuntimeError(f'missing build source revisions: {sorted(expected - revisions.keys())}')
    return revisions


def build(args, cfg):
    variants = {cfg['runs'][r]['build']: cfg['runs'][r]['variant'] for r in args.runs}
    for name, variant in variants.items():
        dest = args.build_root / name
        dest.mkdir(parents=True, exist_ok=True)
        source = (args.node_dir / 'cabal.project').read_text()
        lines, packages = [], False
        for line in source.splitlines():
            if line == 'packages:':
                packages = True
            elif packages and line.strip() and not line.startswith(' '):
                packages = False
            elif packages and line.strip() and not line.lstrip().startswith('--'):
                line = '  ' + str(args.node_dir / line.strip())
            lines.append(line)
        project = dest / 'cabal.project'
        project.write_text('\n'.join(lines) + '\n')
        (dest / 'cabal.project.local').write_text(
            (ROOT / 'variants/common.project.local').read_text() +
            (ROOT / 'variants' / variant).read_text())
        cabal = ['cabal', '--project-dir=' + str(dest), '--project-file=cabal.project',
                 '--builddir=' + str(dest / 'dist-newstyle')]
        # Cabal command precedes project options.
        def call(action, *targets):
            return [cabal[0], action, *cabal[1:], *targets]
        print(f'BUILD {name}; log {dest / "build.log"}', flush=True)
        with (dest / 'build.log').open('w') as log:
            command(call('build', '-j' + str(args.jobs), 'cardano-node', 'cardano-cli'), stdout=log, stderr=subprocess.STDOUT)
        binaries = {n: output(call('list-bin', n)).splitlines()[-1] for n in ['cardano-node', 'cardano-cli']}
        for p in binaries.values():
            if not os.access(p, os.X_OK):
                raise RuntimeError(f'not executable: {p}')
        write(dest / 'binaries.json', binaries)
        print(f'BUILT {name}', flush=True)


def events(work, node):
    p = work / node / 'node.log'
    result = []
    if p.exists():
        for line in p.read_text(errors='replace').splitlines():
            if line.startswith('{'):
                try:
                    result.append(json.loads(line))
                except json.JSONDecodeError:
                    pass
    return result


def forged(work):
    return sorted([e for n in NODES[:3] for e in events(work, n)
                   if e.get('ns') == 'Forge.Loop.ForgedBlock'], key=lambda e: e['data']['slot'])


def wait(label, check, seconds=900):
    deadline, report = time.monotonic() + seconds, 0
    while time.monotonic() < deadline:
        value = check()
        if value:
            return value
        if time.monotonic() >= report:
            print('WAIT', label, flush=True)
            report = time.monotonic() + 30
        time.sleep(2)
    raise RuntimeError('timed out: ' + label)


def run(args, cfg):
    # A single shaped network at a time. Never tear down someone else's run.
    if output(['sudo', '-n', 'ip', 'netns', 'list']).strip():
        raise RuntimeError('network namespaces already exist; stop the existing devnet first')
    from workload import Payments
    for name in args.runs:
        spec = cfg['runs'][name]
        build_dir = args.build_root / spec['build']
        binaries = json.loads((build_dir / 'binaries.json').read_text())
        work = args.run_root / name
        if work.exists():
            raise RuntimeError(f'run exists: {work}; choose a fresh --run-root')
        work.parent.mkdir(parents=True, exist_ok=True)
        args.results.mkdir(parents=True, exist_ok=True)
        if any((args.results / (name + suffix)).exists() for suffix in ['.json', '.txt', '.manifest.json']):
            raise RuntimeError('results already exist for ' + name + '; choose a fresh --results directory')
        env = dict(os.environ, **cfg['network'], WORKING_DIR=str(work),
                   CARDANO_NODE=binaries['cardano-node'], CARDANO_CLI=binaries['cardano-cli'])
        evidence = {'run': name, 'working_dir': str(work), 'started': stamp(), 'configuration': cfg, 'status': 'running',
                    'binary_sha256': {n: sha(p) for n, p in binaries.items()},
                    'node_project_sha256': sha(build_dir / 'cabal.project'),
                    'platform': platform.platform(), 'cpu_count': os.cpu_count(),
                    'versions': {n: output([p, '--version']) for n, p in binaries.items()},
                    'script_sha256': {str(p.relative_to(ROOT)): sha(p) for p in
                        [Path(__file__), ROOT / 'scripts/workload.py', HARNESS / 'run.sh', HARNESS / 'scripts/analyse.py']},
                    'build_settings': (build_dir / 'cabal.project.local').read_text(),
                    'source_revisions': source_revisions(args.node_dir, build_dir)}
        log = (work.parent / (name + '.commands.log')).open('w')
        started = False
        payments = None
        def harness(*parts):
            command(['bash', HARNESS / 'run.sh', *parts], env=env, stdout=log, stderr=subprocess.STDOUT, timeout=180)
        try:
            print('START', name, flush=True)
            harness('init')
            genesis = json.loads((work / 'genesis/shelley-genesis.json').read_text())
            evidence['genesis_parameters'] = {key: genesis[key] for key in
                ['slotLength', 'activeSlotsCoeff', 'epochLength', 'securityParam']}
            for key, setting in [('slotLength', 'SLOT_LENGTH'), ('activeSlotsCoeff', 'ACTIVE_SLOTS'),
                                 ('epochLength', 'EPOCH_LENGTH'), ('securityParam', 'SECURITY_PARAM')]:
                if float(genesis[key]) != float(cfg['network'][setting]):
                    raise RuntimeError(f'generated genesis {key} does not match {setting}')
            evidence['key_types'] = {label: json.loads((work / 'genesis' / path).read_text())['type']
                for label, path in [('payment', 'utxo-keys/utxo1/utxo.vkey'),
                                    ('kes', 'pools-keys/pool1/kes.vkey')]}
            expected_payment = 'mldsa44' if spec['build'] in ['C', 'D'] else 'ed25519'
            expected_kes = 'ed25519' if spec['build'] == 'A' else 'mldsa44'
            if expected_payment not in evidence['key_types']['payment'] or expected_kes not in evidence['key_types']['kes']:
                raise RuntimeError('built algorithms do not match the selected experiment')
            # Save exactly what Cabal resolved, independently of submodule working trees.
            shutil.copyfile(build_dir / 'cabal.project', work / 'build.project')
            started = True
            harness('netns-up')
            harness('start')
            cli = binaries['cardano-cli']
            def query(node, what, *extra):
                return json.loads(output([cli, 'latest', 'query', what, '--testnet-magic', '164',
                                          '--socket-path', work / node / 'node.socket', *extra]))
            def ready():
                try:
                    tip = query('bp1', 'tip')
                    return tip if tip.get('block', -1) >= 2 and all(
                        any(e.get('ns') == 'Forge.Loop.AdoptedBlock' for e in events(work, n))
                        for n in NODES[:3]) else None
                except (subprocess.CalledProcessError, json.JSONDecodeError):
                    return None
            wait('chain startup ' + name, ready)
            evidence['first_producer_blocks'] = {n: next(
                e['data'] for e in events(work, n) if e.get('ns') == 'Forge.Loop.AdoptedBlock')
                for n in NODES[:3]}
            # Record actual shaping, rather than relying only on requested settings.
            evidence['tc'] = output(['sudo', '-n', 'ip', 'netns', 'exec', 'pq-devnet:bp1',
                                     'tc', '-j', 'qdisc', 'show'])
            evidence['tc_classes'] = output(['sudo', '-n', 'ip', 'netns', 'exec', 'pq-devnet:bp1',
                                             'tc', 'class', 'show', 'dev', 'p-bp1'])
            requested = cfg['network']['RATE'].lower()
            if f'rate {requested} ' not in evidence['tc_classes'].lower():
                raise RuntimeError('installed tc rate does not match the requested bit rate')
            evidence['protocol_parameters'] = query('bp1', 'protocol-parameters')
            if spec['transactions']:
                payments = Payments(work, cli, cfg['transactions'])
                payments.prepare()
                payments.start()
            start_slot = query('bp1', 'tip')['slot']
            minimum = start_slot + cfg['measurement']['warmup_slots']
            evidence['measurement_start_slot'] = minimum
            previous_count = -1
            def enough():
                nonlocal previous_count
                sample = [e for e in forged(work) if e['data']['slot'] >= minimum]
                if len(sample) != previous_count:
                    print(f'PROGRESS {name}: {len(sample)}/{cfg["measurement"]["blocks"]} measured blocks', flush=True)
                    previous_count = len(sample)
                return sample[:cfg['measurement']['blocks']] if len(sample) >= cfg['measurement']['blocks'] else None
            sample = wait(f'{name}: {cfg["measurement"]["blocks"]} measured blocks from slot {minimum}', enough,
                          cfg['measurement']['timeout_seconds'])
            maximum = sample[-1]['data']['slot']
            evidence['measurement_end_slot'] = maximum
            if payments:
                payments.stop()
            time.sleep(5)  # let the last selected block reach all receivers
            def common_tip():
                with ThreadPoolExecutor(max_workers=12) as pool:
                    tips = dict(zip(NODES, pool.map(lambda n: query(n, 'tip'), NODES)))
                return tips if len({t.get('hash') for t in tips.values()}) == 1 else None
            evidence['tips'] = wait('all nodes agree ' + name, common_tip, 60)
            if payments:
                evidence['workload'] = payments.summary()
                if evidence['workload']['included_at_end'] == 0:
                    raise RuntimeError('no workload transactions were included')
            evidence['run_metadata'] = json.loads((work / 'run.json').read_text())
            evidence['status'] = 'passed'
        except BaseException as error:
            evidence.update(status='failed', error=repr(error))
            raise
        finally:
            if payments:
                payments.stop()
            if started:
                harness('down')
            log.close()
            evidence['finished'] = stamp()
            write(args.results / (name + '.manifest.json'), evidence)
        with (args.results / (name + '.txt')).open('w') as f:
            command([sys.executable, HARNESS / 'scripts/analyse.py', work, '--skip-slots', '0',
                     '--from-slot', minimum, '--to-slot', maximum, '--max-blocks', cfg['measurement']['blocks'],
                     '--json', args.results / (name + '.json')], stdout=f)
        print('DONE', name, flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('action', choices=['build', 'run'])
    ap.add_argument('--runs', nargs='+', default=['A', 'A1', 'B', 'C', 'D', 'E'])
    ap.add_argument('--config', type=Path, default=ROOT / 'experiments.json')
    ap.add_argument('--build-root', type=Path, default=ROOT / 'builds')
    ap.add_argument('--run-root', type=Path, default=ROOT / 'runs' / datetime.now().strftime('%Y%m%d-%H%M%S'))
    ap.add_argument('--results', type=Path, default=ROOT / 'results/current')
    ap.add_argument('--node-dir', type=Path, default=REPO / 'external/cardano-node')
    ap.add_argument('--jobs', type=int, default=6)
    ap.add_argument('--blocks', type=int, help='measured blocks per run (default: measurement.blocks in config)')
    args = ap.parse_args()
    for key in ['build_root', 'run_root', 'results', 'node_dir']:
        setattr(args, key, getattr(args, key).resolve())
    cfg = json.loads(args.config.read_text())
    if args.blocks is not None:
        if args.blocks < 1:
            ap.error('--blocks must be positive')
        measurement = cfg['measurement']
        warmup_seconds = measurement['warmup_slots'] * float(cfg['network']['SLOT_LENGTH'])
        measurement['timeout_seconds'] = max(1, round(warmup_seconds +
            max(0, measurement['timeout_seconds'] - warmup_seconds)
            * args.blocks / measurement['blocks']))
        measurement['blocks'] = args.blocks
    for name in args.runs:
        if name not in cfg['runs']:
            ap.error('unknown run: ' + name)
    if args.action == 'run':
        tx = cfg['transactions']
        if not (1 <= tx['lanes'] <= 64 and 1 <= tx['per_lane'] <= 192):
            ap.error('funding requires 1..64 lanes and 1..192 payments per lane')
        # Size all scenarios identically, including when runs are selected separately.
        required = math.ceil(tx['rate_per_second'] * (cfg['measurement']['timeout_seconds'] + 60))
        tx['groups'] = max(1, math.ceil(required / (tx['lanes'] * tx['per_lane'])))
        if tx['groups'] > 64:
            ap.error('requested duration exceeds the funding capacity of 64 groups')
        cfg['network']['TOTAL_SUPPLY'] = str(10000000000000 * tx['groups'])
        cfg['network']['DELEGATED_SUPPLY'] = str(6000000000000 * tx['groups'])
    (build if args.action == 'build' else run)(args, cfg)


if __name__ == '__main__':
    main()
