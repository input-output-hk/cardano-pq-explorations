#!/usr/bin/env python3
"""Submit sequential devnet payments and check inclusion on every node."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import fcntl
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

NODES = ['bp1', 'bp2', 'bp3'] + [f'relay{g}{r}' for g in range(1, 4) for r in range(1, 4)]


def positive(value):
    number = int(value)
    if number <= 0:
        raise argparse.ArgumentTypeError('must be positive')
    return number


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('working_dir', type=Path)
    parser.add_argument('--cli', default=os.environ.get('CARDANO_CLI', 'cardano-cli'))
    parser.add_argument('--count', type=positive, default=10)
    parser.add_argument('--timeout', type=positive, default=300, help='seconds per confirmation/readiness wait')
    args = parser.parse_args()
    work = args.working_dir.resolve()
    magic = str(json.loads((work / 'run.json').read_text())['magic'])
    keys = work / 'genesis/utxo-keys/utxo1'
    for filename in ('utxo.skey', 'utxo.vkey'):
        if not (keys / filename).is_file():
            parser.error(f'missing genesis funding key: {keys / filename}')
    # Prevent two invocations spending the same funding output concurrently.
    lock = (work / 'transactions.lock').open('w')
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        parser.error('another transaction submission is running in this devnet')
    output = Path(tempfile.mkdtemp(prefix='transactions-', dir=work))
    output.chmod(0o700)
    summary = {'status': 'running', 'requested': args.count, 'transactions': [],
               'started': datetime.now(timezone.utc).isoformat()}

    def save():
        (output / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')

    def cli(*parts):
        result = subprocess.run([args.cli, *map(str, parts)], text=True,
                                capture_output=True, timeout=30)
        if result.returncode:
            raise RuntimeError(result.stderr.strip() or result.stdout.strip())
        return result.stdout.strip()

    def connection(node):
        return ['--testnet-magic', magic, '--socket-path', str(work / node / 'node.socket')]

    def utxo(node, *selection):
        return json.loads(cli('latest', 'query', 'utxo', *connection(node),
                              *selection, '--output-json'))

    def wait_for(description, check):
        deadline = time.monotonic() + args.timeout
        report = 0
        last = ''
        while time.monotonic() < deadline:
            try:
                result = check()
                if result:
                    return result
            except (RuntimeError, subprocess.TimeoutExpired) as error:
                last = str(error)
            if time.monotonic() >= report:
                print(f'WAIT {description}', flush=True)
                report = time.monotonic() + 15
            time.sleep(2)
        raise RuntimeError(f'timed out waiting for {description}. {last}')

    print(f'Transaction artifacts: {output}', flush=True)
    save()
    try:
        summary['cli'] = cli('--version')
        summary['funding_key_type'] = json.loads((keys / 'utxo.vkey').read_text())['type']
        sender = cli('address', 'build', '--payment-verification-key-file', keys / 'utxo.vkey',
                     '--testnet-magic', magic)
        cli('address', 'key-gen', '--verification-key-file', output / 'recipient.vkey',
            '--signing-key-file', output / 'recipient.skey')
        (output / 'recipient.skey').chmod(0o600)
        recipient = cli('address', 'build', '--payment-verification-key-file', output / 'recipient.vkey',
                        '--testnet-magic', magic)
        summary.update(sender=sender, recipient=recipient)
        wait_for('funded genesis output on bp1', lambda: utxo('bp1', '--address', sender))
        with ThreadPoolExecutor(max_workers=12) as pool:
            for index in range(1, args.count + 1):
                funds = utxo('bp1', '--address', sender)
                txin = max(funds, key=lambda k: funds[k]['value'].get('lovelace', 0))
                body, signed = output / f'{index}.body', output / f'{index}.signed'
                cli('latest', 'transaction', 'build', *connection('bp1'), '--tx-in', txin,
                    '--tx-out', f'{recipient}+2000000', '--change-address', sender,
                    '--out-file', body)
                cli('latest', 'transaction', 'sign', '--tx-body-file', body,
                    '--signing-key-file', keys / 'utxo.skey', '--testnet-magic', magic,
                    '--out-file', signed)
                txid = cli('latest', 'transaction', 'txid', '--tx-file', signed, '--output-text')
                entry = {'txid': txid, 'bytes': len(bytes.fromhex(json.loads(signed.read_text())['cborHex']))}
                summary['transactions'].append(entry)
                save()
                cli('latest', 'transaction', 'submit', *connection('bp1'), '--tx-file', signed)
                entry['submitted'] = datetime.now(timezone.utc).isoformat()
                save()
                print(f'SUBMITTED {index}/{args.count} {txid} ({entry["bytes"]} bytes)', flush=True)

                def included(node):
                    outputs = utxo(node, '--tx-in', f'{txid}#0')
                    return any(v['address'] == recipient and v['value'].get('lovelace') == 2000000
                               for v in outputs.values())

                wait_for(f'{txid} on all 12 nodes', lambda: all(list(pool.map(included, NODES))))
                entry['confirmed_on'] = NODES
                entry['confirmed'] = datetime.now(timezone.utc).isoformat()
                save()
                print(f'CONFIRMED {index}/{args.count} on all 12 nodes', flush=True)
            expected = {f'{entry["txid"]}#0' for entry in summary['transactions']}

            def all_payments(node):
                outputs = utxo(node, '--address', recipient)
                return expected <= outputs.keys()

            wait_for('all payment outputs together on every node',
                     lambda: all(list(pool.map(all_payments, NODES))))
        summary['status'] = 'passed'
    except BaseException as error:
        summary.update(status='failed', error=str(error))
        raise
    finally:
        summary['finished'] = datetime.now(timezone.utc).isoformat()
        save()
    print(f'PASS {args.count} transactions included on all 12 nodes; {output / "summary.json"}', flush=True)


if __name__ == '__main__':
    main()
