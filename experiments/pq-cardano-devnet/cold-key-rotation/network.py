#!/usr/bin/env python3
"""Functional cold-key rotation on the research repository's twelve-node devnet."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

EXPERIMENT = Path(__file__).resolve().parent
HARNESS = EXPERIMENT.parent / 'dozen-devnet/run.sh'


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--node', required=True, type=Path)
    ap.add_argument('--cli', required=True, type=Path)
    ap.add_argument('--tool', required=True, type=Path)
    ap.add_argument('--run-dir', type=Path)
    ap.add_argument('--cold-scheme', choices=('ed25519', 'mldsa44'), default='ed25519')
    args = ap.parse_args()
    root = args.run_dir
    if root:
        root.mkdir(parents=True, exist_ok=False)
    else:
        parent = EXPERIMENT / 'runs'
        parent.mkdir(parents=True, exist_ok=True)
        root = Path(tempfile.mkdtemp(prefix='run-', dir=parent))
    root = root.resolve()
    work = root / 'devnet'
    wrapper = root / 'node-wrapper.sh'
    wrapper.write_text('''#!/usr/bin/env bash
set -euo pipefail
extra=()
if [[ "${1:-}" == run && -f keys/pool-id.vkey ]]; then
  extra=(--pool-id-verification-key-file keys/pool-id.vkey)
fi
exec "$ROTATION_NODE" "$@" "${extra[@]}"
''')
    wrapper.chmod(0o700)
    env = dict(os.environ, CARDANO_NODE=str(wrapper), ROTATION_NODE=str(args.node.resolve()),
               CARDANO_CLI=str(args.cli.resolve()), WORKING_DIR=str(work), TC='0',
               SLOT_LENGTH='0.2', EPOCH_LENGTH='300', SECURITY_PARAM='40', ACTIVE_SLOTS='0.5',
               START_DELAY='15', MAX_BH_SIZE='20000', NODE_RTS='-N1')
    results = []
    log = (root / 'commands.log').open('w')

    def call(command, ok=True):
        p = subprocess.run(list(map(str, command)), env=env, text=True, capture_output=True, timeout=120)
        log.write(json.dumps({'command': list(map(str, command)), 'returncode': p.returncode,
                              'stdout': p.stdout, 'stderr': p.stderr}) + '\n')
        log.flush()
        if ok and p.returncode:
            raise RuntimeError(p.stderr or p.stdout)
        return p

    def cli(*command, ok=True):
        return call([args.cli, *command], ok=ok)

    def net(node='bp2'):
        return ['--testnet-magic', '164', '--socket-path', work / node / 'node.socket']

    def query(kind, *rest, node='bp2'):
        return json.loads(cli('conway', 'query', kind, *net(node), *rest).stdout)

    def check(label, predicate, seconds=120):
        until = time.monotonic() + seconds
        last = None
        while time.monotonic() < until:
            try:
                if predicate():
                    results.append(label)
                    print('PASS ' + label, flush=True)
                    return
            except (RuntimeError, json.JSONDecodeError, OSError) as exc:
                last = str(exc)
            time.sleep(1)
        raise RuntimeError(f'{label}: timed out ({last})')

    counter = 0
    try:
        call(['bash', HARNESS, 'init'])
        for config in work.glob('*/config.yaml'):
            config.write_text(config.read_text().replace(
                'Forge.Loop:\n    severity: Info', 'Forge.Loop:\n    severity: Debug'))
        # A timer waking just before genesis can trigger consensus's 60-second
        # unknown-slot backoff, beyond this accelerated devnet's safe zone.
        # Launch just after genesis instead of relying on that initial timer.
        genesis = json.loads((work / 'genesis/shelley-genesis.json').read_text())
        start = datetime.fromisoformat(genesis['systemStart']).timestamp()
        time.sleep(max(0, start + 0.25 - time.time()))
        call(['bash', HARNESS, 'start'])
        check('initial chain produces blocks', lambda: query('tip').get('block', 0) >= 8)
        def common_tip():
            tips = [query('tip', node=n).get('hash') for n in ('bp1', 'bp2', 'bp3')]
            return tips[0] is not None and len(set(tips)) == 1
        check('all producers agree on initial chain', common_tip)
        pool = work / 'genesis/pools-keys/pool1'
        funding = work / 'genesis/utxo-keys/utxo1/utxo.skey'
        address = cli('address', 'build', '--payment-verification-key-file', funding.with_suffix('.vkey'),
                      '--testnet-magic', '164').stdout.strip()
        pool_id = cli('conway', 'stake-pool', 'id', '--cold-verification-key-file', pool / 'cold.vkey',
                      '--output-hex').stdout.strip()
        delegator_addresses = [cli('conway', 'stake-address', 'build', '--stake-verification-key-file',
                                  work / f'genesis/stake-delegators/delegator{i}/staking.vkey',
                                  '--testnet-magic', '164').stdout.strip() for i in (1, 2, 3)]
        def delegations():
            return {addr: query('stake-address-info', '--address', addr)[0]['stakeDelegation']
                    for addr in delegator_addresses}
        initial_delegations = delegations()
        initial_distribution = query('stake-distribution')
        (root / 'initial-stake.json').write_text(json.dumps(initial_distribution, indent=2))
        min_cost = query('protocol-parameters')['minPoolCost']
        registration = root / 'registration.cert'
        cli('conway', 'stake-pool', 'registration-certificate',
            '--cold-verification-key-file', pool / 'cold.vkey',
            '--vrf-verification-key-file', pool / 'vrf.vkey', '--pool-pledge', '0',
            '--pool-cost', min_cost, '--pool-margin', '0',
            '--pool-reward-account-verification-key-file', pool / 'staking-reward.vkey',
            '--pool-owner-stake-verification-key-file', pool / 'staking-reward.vkey',
            '--testnet-magic', '164', '--out-file', registration)

        def transact(cert, signers, accepted=True):
            nonlocal counter
            counter += 1
            stem = root / f'tx-{counter}'
            funds = query('utxo', '--address', address, '--output-json')
            txin = max(funds, key=lambda k: funds[k]['value']['lovelace'])
            amount = funds[txin]['value']['lovelace']
            cli('conway', 'transaction', 'build-raw', '--tx-in', txin,
                '--tx-out', f'{address}+{amount - 2000000}', '--fee', '2000000',
                '--certificate-file', cert, '--out-file', str(stem) + '.body')
            pq_signers = [key for key in signers if json.loads(Path(key).read_text())['type'] == 'PoolColdSigningKey_MLDSA44']
            flags = [x for key in [funding, *signers] if key not in pq_signers
                     for x in ['--signing-key-file', key]]
            cli('conway', 'transaction', 'sign', '--tx-body-file', str(stem) + '.body',
                *flags, '--out-file', str(stem) + '.signed')
            for key in pq_signers:
                call([args.tool, 'sign-cold-tx', str(stem) + '.signed', key, str(stem) + '.signed'])
            result = cli('conway', 'transaction', 'submit', *net(), '--tx-file', str(stem) + '.signed', ok=accepted)
            if not accepted:
                if result.returncode == 0 or not any(name in result.stderr + result.stdout for name in ('MissingVKeyWitnessesUTXOW', 'InvalidColdWitnessesUTXOW')):
                    raise RuntimeError('Expected a missing-key-witness rejection: ' + result.stdout + result.stderr)
                return
            txid = cli('conway', 'transaction', 'txid', '--tx-file', str(stem) + '.signed', '--output-text').stdout.strip()
            last_submit = time.monotonic()
            seen_block = None
            def confirmed():
                nonlocal last_submit, seen_block
                if txid + '#0' in query('utxo', '--address', address, '--output-json'):
                    height = query('tip')['block']
                    if seen_block is None:
                        seen_block = height
                    # Wait beyond the rollback bound before using the accepted
                    # request's epoch or spending its output in the next test.
                    return height > seen_block + int(env['SECURITY_PARAM'])
                seen_block = None
                # A short rollback can remove an included transaction without
                # returning it to the mempool. Resubmit the same signed bytes.
                if time.monotonic() - last_submit >= 5:
                    retry = cli('conway', 'transaction', 'submit', *net(),
                                '--tx-file', str(stem) + '.signed', ok=False)
                    if retry.returncode and 'BadInputsUTxO' not in retry.stderr:
                        raise RuntimeError(retry.stderr)
                    last_submit = time.monotonic()
                return False
            check(f'transaction {counter} confirmed', confirmed)

        current_key = pool / 'cold.skey'
        for generation in (1, 2):
            keybase = root / f'cold-{generation}'
            if args.cold_scheme == 'mldsa44':
                call([args.tool, 'key-gen-mldsa', str(keybase) + '.skey', str(keybase) + '.vkey'])
            else:
                cli('node', 'key-gen', '--cold-verification-key-file', str(keybase) + '.vkey',
                    '--cold-signing-key-file', str(keybase) + '.skey',
                    '--operational-certificate-issue-counter-file', str(keybase) + '.counter')
            certificate = root / f'rotation-{generation}.cert'
            call([args.tool, 'rotation-certificate', registration, str(keybase) + '.vkey', generation - 1, certificate])
            owner = pool / 'staking-reward.skey'
            transact(certificate, [current_key, owner], accepted=False)
            results.append(f'rotation {generation} rejects missing replacement witness')
            transact(certificate, [current_key, owner, str(keybase) + '.skey'])
            # Query the accepted state for its actual activation epoch, avoiding
            # assumptions about which epoch included the transaction.
            state_file = root / f'ledger-{generation}.json'
            cli('conway', 'query', 'ledger-state', *net(), '--out-file', state_file)
            state = json.loads(state_file.read_text())

            def cold_record(value):
                if isinstance(value, dict):
                    records = value.get('coldKeys', {})
                    if pool_id in records:
                        return records[pool_id]
                    for child in value.values():
                        found = cold_record(child)
                        if found is not None:
                            return found
                return None

            record = cold_record(state)
            if record is None:
                raise RuntimeError('Pool authority missing from ledger query')
            expected_scheme = 'ColdMLDSA44' if args.cold_scheme == 'mldsa44' else 'ColdEd25519'
            if record['ckaPending']['pckScheme'] != expected_scheme:
                raise RuntimeError('Wrong pending cold-key scheme')
            results.append(f'rotation {generation} records the selected scheme')
            activation = record['ckaPending']['pckActivation']
            check(f'rotation {generation} reaches activation epoch', lambda: query('tip')['epoch'] >= activation, seconds=180)
            transact(registration, [current_key, owner], accepted=False)
            results.append(f'rotation {generation} revokes previous cold key')
            call(['bash', HARNESS, 'stop', 'bp1'])
            time.sleep(3)
            opcert = root / f'cold-{generation}.opcert'
            call([args.tool, 'issue-opcert', str(keybase) + '.skey', pool / 'cold.vkey', pool / 'kes.vkey',
                  generation, '0', '0', opcert])
            target = work / 'bp1/keys/opcert.cert'
            target.chmod(0o600)
            shutil.copyfile(opcert, target)
            shutil.copyfile(pool / 'cold.vkey', work / 'bp1/keys/pool-id.vkey')
            old_size = (work / 'bp1/node.log').stat().st_size
            call(['bash', HARNESS, 'start', 'bp1'])

            def forged_and_adopted():
                hashes = set()
                with (work / 'bp1/node.log').open() as f:
                    f.seek(old_size)
                    for line in f:
                        try:
                            event = json.loads(line)
                        except json.JSONDecodeError:
                            continue
                        if event.get('ns') == 'Forge.Loop.ForgedBlock':
                            hashes.add(event['data']['block'])
                if not hashes:
                    return False
                # A local forge trace alone does not establish peer acceptance.
                for peer in ('bp2', 'bp3'):
                    adopted = set()
                    for line in (work / peer / 'node.log').read_text().splitlines():
                        try:
                            event = json.loads(line)
                        except json.JSONDecodeError:
                            continue
                        if event.get('ns') in ('ChainDB.AddBlockEvent.AddedToCurrentChain',
                                               'ChainDB.AddBlockEvent.SwitchedToAFork'):
                            adopted.add(event['data'].get('newtip', '').split('@')[0])
                    hashes &= adopted
                return bool(hashes)

            check(f'rotation {generation} block adopted by both other producers', forged_and_adopted)
            current_key = Path(str(keybase) + '.skey')
            transact(registration, [current_key, owner])
            results.append(f'rotation {generation} permits new-key management')
        tip_before_restart = query('tip')['block']
        log_before_restart = (work / 'bp1/node.log').stat().st_size
        call(['bash', HARNESS, 'stop'])
        time.sleep(3)
        call(['bash', HARNESS, 'start'])
        check('restart replays rotation state and produces blocks', lambda: query('tip')['block'] >= tip_before_restart + 8)
        old_size = log_before_restart
        check('rotated producer block adopted by peers after restart', forged_and_adopted)
        check('all producers agree after restart', common_tip)
        current_distribution = query('stake-distribution')
        (root / 'final-stake.json').write_text(json.dumps(current_distribution, indent=2))
        if set(current_distribution) != set(initial_distribution):
            raise RuntimeError('Pool identities changed in stake distribution')
        results.append('stake distribution preserves pool identities')
        if delegations() != initial_delegations:
            raise RuntimeError('Delegations changed across cold-key rotation')
        results.append('existing delegators retain their pool without redelegation')
        (root / 'results.json').write_text(json.dumps({'passed': results, 'cold_scheme': args.cold_scheme, 'run_directory': str(root), 'pool_id': pool_id}, indent=2) + '\n')
        print('Results: ' + str(root), flush=True)
    finally:
        call(['bash', HARNESS, 'stop'], ok=False)
        log.close()


if __name__ == '__main__':
    main()
