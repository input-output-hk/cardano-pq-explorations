#!/usr/bin/env python3
"""Run the ML-DSA twelve-node devnet through rotation and restart.

Set CARDANO_NODE, CARDANO_CLI and LD_LIBRARY_PATH to the matching build.
WORKING_DIR must not exist. RESULT_PREFIX selects the output file prefix.
Requires the same namespace permissions as the devnet harness.
"""
import concurrent.futures
import datetime
import hashlib
import json
import os
import pathlib
import subprocess
import time
ROOT = pathlib.Path(__file__).resolve().parents[3]
W = pathlib.Path(os.environ.get('WORKING_DIR', '/tmp/pq-auth-devnet-I'))
R = ROOT / 'experiments/pq-cardano-devnet/dozen-devnet/run.sh'
PREFIX = pathlib.Path(os.environ.get('RESULT_PREFIX', str(ROOT / 'experiments/pq-cardano-devnet/results/container-tc-I-50ms')))
PREFIX.parent.mkdir(parents=True, exist_ok=True)
NODES = ['bp1', 'bp2', 'bp3'] + [f'relay{g}{r}' for g in range(1, 4) for r in range(1, 4)]
env = dict(os.environ, CARDANO_NODE=os.environ['CARDANO_NODE'], CARDANO_CLI=os.environ['CARDANO_CLI'], TC='1', DELAY='50ms', RATE='50mbit', MAX_BH_SIZE='9000', START_DELAY='30', NODE_RTS='-N1', WORKING_DIR=str(W))
evidence = {'working_dir': str(W), 'checks': [], 'started': datetime.datetime.now(datetime.timezone.utc).isoformat()}

def run(*args):
    subprocess.run(['bash', str(R), *args], env=env, check=True, stdout=log, stderr=subprocess.STDOUT, timeout=90)

def events(node):
    p = W / node / 'node.log'
    if not p.exists():
        return []
    result = []
    for line in p.read_text(errors='replace').splitlines():
        try:
            result.append(json.loads(line))
        except json.JSONDecodeError:
            pass
    return result

def forged(node):
    return [e for e in events(node) if e.get('ns') == 'Forge.Loop.ForgedBlock']

def baseline_ready():
    blocks = [e for n in NODES[:3] for e in forged(n)]
    if not blocks:
        return False
    first = min(e['data']['slot'] for e in blocks)
    return (sum(e['data']['slot'] >= first + 30 for e in blocks) >= 30
            and all(len(forged(n)) >= 3 for n in NODES[:3]))

def wait(label, predicate, timeout=600):
    start = time.monotonic()
    report = 0
    while time.monotonic() - start < timeout:
        value = predicate()
        if value:
            print('PASS', label, flush=True)
            return value
        if time.monotonic() - report > 30:
            print('WAIT', label, 'forged', {n: len(forged(n)) for n in NODES[:3]}, flush=True)
            report = time.monotonic()
        time.sleep(3)
    raise RuntimeError('Timed out: ' + label)

def query(node):
    p = subprocess.run([env['CARDANO_CLI'], 'latest', 'query', 'tip', '--testnet-magic', '164', '--socket-path', str(W / node / 'node.socket')], env=env, capture_output=True, text=True, timeout=15)
    if p.returncode:
        return None
    return json.loads(p.stdout)

def tips():
    try:
        with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
            result = dict(zip(NODES, pool.map(query, NODES)))
        hashes = {v.get('hash') for v in result.values() if v}
        return result if all(result.values()) and len(hashes) == 1 and (None not in hashes) else None
    except (subprocess.TimeoutExpired, json.JSONDecodeError):
        return None

def record(label):
    result = wait(label, tips)
    evidence['checks'].append({'check': label, 'tips': result, 'at': datetime.datetime.now(datetime.timezone.utc).isoformat()})
    return result

def sizes(node, selected):
    wanted = {e['data']['block'] for e in selected}
    return [{'block': e['data']['blockHash'], 'size': e['data']['blockSize']} for e in events(node) if e.get('ns') == 'Forge.Loop.AdoptedBlock' and e['data'].get('blockHash') in wanted]
if W.exists():
    raise SystemExit(f"Working directory already exists: {W}")
existing = subprocess.run(['sudo', '-n', 'ip', 'netns', 'list'],
                          capture_output=True, text=True, check=True).stdout
namespace_prefix = env.get('NS_PREFIX', 'pq-devnet') + ':'
if any(line.startswith(namespace_prefix) for line in existing.splitlines()):
    raise SystemExit(f"Namespaces already exist for {namespace_prefix}")
log = open(str(PREFIX) + '.commands.log', 'w')
try:
    run('init')
    for n in NODES:
        p = W / n / 'config.yaml'
        config = p.read_text().replace('SnapshotInterval: 600',
            'SnapshotInterval: 20\n  RateLimit: 1\n  MinDelay: 0\n  MaxDelay: 0')
        config = config.replace('ChainDB.LedgerEvent:\n    severity: Silence',
                                'ChainDB.LedgerEvent:\n    severity: Info')
        config = config.replace('ChainDB.ReplayBlock.LedgerReplay:\n    severity: Silence',
                                'ChainDB.ReplayBlock.LedgerReplay:\n    severity: Info')
        p.write_text(config)
    run('netns-up')
    run('start')
    wait('30 forged blocks after warm-up', baseline_ready)
    record('all twelve nodes agree before rotation')
    time.sleep(3)
    with open(str(PREFIX) + '.txt', 'w') as f:
        subprocess.run(['python3', str(R.parent / 'scripts/analyse.py'), str(W), '--skip-slots', '30', '--json', str(PREFIX) + '.json'], stdout=f, check=True)
    pathlib.Path(str(PREFIX) + '.run.json').write_text((W / 'run.json').read_text())
    evidence['initial_sizes'] = {n: sizes(n, forged(n)) for n in NODES[:3]}
    for n, rows in evidence['initial_sizes'].items():
        assert rows and rows[0]['size'] > 7000 and any((r['size'] < 5000 for r in rows[1:])), (n, rows)
    before = len(forged('bp1'))
    evidence['rotation_db_files_before'] = [str(p.relative_to(W / 'bp1')) for p in (W / 'bp1/db').rglob('*') if p.is_file()]
    run('rotate', 'bp1')
    wait('producer forges three blocks after rotation', lambda: len(forged('bp1')) >= before + 3)
    record('all twelve nodes agree after rotation')
    evidence['rotation_sizes'] = sizes('bp1', forged('bp1')[before:])
    assert evidence['rotation_sizes'][0]['size'] > 7000 and any((r['size'] < 5000 for r in evidence['rotation_sizes'][1:]))
    snapshots = {n: [str(p.relative_to(W / n)) for p in (W / n / 'db/ledger').rglob('*') if p.is_file()] for n in NODES}
    evidence['snapshot_files_before_restart'] = snapshots
    assert all(snapshots.values()), snapshots
    evidence['restart_log_offsets'] = {n: (W / n / 'node.log').stat().st_size for n in NODES}
    restart_counts = {n: len(forged(n)) for n in NODES[:3]}
    beforeRestart = sum(restart_counts.values())
    run('stop')
    time.sleep(3)
    run('start')
    wait('six blocks forged after full restart', lambda: sum(len(forged(n)) for n in NODES[:3]) >= beforeRestart + 6 and all(len(forged(n)) > restart_counts[n] for n in NODES[:3]))
    record('all twelve nodes agree after full restart')
    evidence['restart_sizes'] = {n: sizes(n, forged(n)[restart_counts[n]:]) for n in NODES[:3]}
    assert all(rows and all(row['size'] < 5000 for row in rows) for rows in evidence['restart_sizes'].values())
    failures = {}
    words = ['NoOCertForIssuerOCERT', 'StoredOCertMismatch', 'IssueNoMismatchOCERT', 'InvalidSignatureOCERT', 'InvalidKesSignatureOCERT', 'HeaderSizeTooLarge', 'IngressQueueOverRun', 'IssuerKeyMismatchOCERT', 'CounterTooSmallOCERT', 'CounterOverIncrementedOCERT', 'KESBeforeStartOCERT', 'KESAfterEndOCERT', 'TraceForgedInvalidBlock']
    for n in NODES:
        text = (W / n / 'node.log').read_text(errors='replace')
        counts = {word: text.count(word) for word in words if word in text}
        if counts:
            failures[n] = counts
    evidence['validation_failures'] = failures
    assert not failures, failures
    evidence['restart_replay_events'] = {}
    for n in NODES:
        with open(W / n / 'node.log', 'rb') as f:
            f.seek(evidence['restart_log_offsets'][n])
            tail = f.read().decode(errors='replace')
        evidence['restart_replay_events'][n] = [json.loads(line) for line in tail.splitlines() if line.startswith('{') and any((w in line for w in ['ReplayedBlock', 'Replaying', 'ReplayFrom', 'Snapshot', 'LedgerReplay']))]
    assert all(any(e.get('data', {}).get('kind') == 'ReplayFromSnapshot' for e in events)
               for events in evidence['restart_replay_events'].values())
    evidence['status'] = 'passed'
except BaseException as exc:
    evidence['status'] = 'failed'
    evidence['error'] = repr(exc)
    raise
finally:
    try:
        run('down')
    except Exception as exc:
        evidence['cleanup_error'] = repr(exc)
    evidence['finished'] = datetime.datetime.now(datetime.timezone.utc).isoformat()
    for binary in ['cardano-node', 'cardano-cli']:
        p = pathlib.Path(env['CARDANO_NODE' if binary == 'cardano-node' else 'CARDANO_CLI'])
        if p.exists():
            evidence[binary + '_sha256'] = hashlib.sha256(p.read_bytes()).hexdigest()
    pathlib.Path(str(PREFIX) + '.checks.json').write_text(json.dumps(evidence, indent=2) + '\n')
    log.close()
    print('RESULT', evidence['status'], flush=True)
