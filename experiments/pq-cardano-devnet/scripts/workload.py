"""Independent, pre-signed payments for paired baseline/PQ measurements."""
from concurrent.futures import ThreadPoolExecutor
import json
import re
from pathlib import Path
import subprocess
import threading
import time


class Payments:
    def __init__(self, work, cli, config):
        self.work, self.cli, self.config = work, cli, config
        self.root = work / 'workload'
        self.root.mkdir(mode=0o700)
        self.key = work / 'genesis/utxo-keys/utxo1/utxo.skey'
        self.network = ['--testnet-magic', '164', '--socket-path', str(work / 'bp1/node.socket')]
        self.items, self.records = [], []
        self.halt = threading.Event()
        self.thread = None
        self.error = None

    def call(self, *parts, timeout=120):
        p = subprocess.run([self.cli, *map(str, parts)], capture_output=True, text=True, timeout=timeout)
        if p.returncode:
            raise RuntimeError(p.stderr.strip() or p.stdout.strip())
        return p.stdout.strip()

    def utxo(self, address):
        return json.loads(self.call('latest', 'query', 'utxo', *self.network,
                                    '--address', address, '--output-json'))

    def sign(self, name, txin, outputs, fee):
        body, signed = self.root / (name + '.body'), self.root / (name + '.signed')
        parts = ['latest', 'transaction', 'build-raw', '--tx-in', txin, '--fee', fee]
        for address, amount in outputs:
            parts += ['--tx-out', f'{address}+{amount}']
        self.call(*parts, '--out-file', body)
        self.call('latest', 'transaction', 'sign', '--tx-body-file', body,
                  '--signing-key-file', self.key, '--out-file', signed)
        txid = self.call('latest', 'transaction', 'txid', '--tx-file', signed, '--output-text')
        size = len(bytes.fromhex(json.loads(signed.read_text())['cborHex']))
        if size > self.max_tx_size:
            raise RuntimeError(f'{name}: signed transaction size {size} exceeds limit {self.max_tx_size}')
        return {'txid': txid, 'file': str(signed),
                'bytes': size}

    def submit(self, item):
        self.call('latest', 'transaction', 'submit', *self.network, '--tx-file', item['file'])

    def wait_outputs(self, expected):
        deadline, report = time.monotonic() + 600, 0
        while time.monotonic() < deadline:
            values = self.utxo(self.sender)
            if expected <= values.keys():
                return values
            if time.monotonic() >= report:
                print(f'WAIT funding outputs: {len(expected & values.keys())}/{len(expected)}', flush=True)
                report = time.monotonic() + 30
            time.sleep(2)
        raise RuntimeError('funding transactions did not confirm')

    def prepare(self):
        cfg = self.config
        self.max_tx_size = json.loads(self.call('latest', 'query', 'protocol-parameters',
                                               *self.network))['maxTxSize']
        self.sender = self.call('address', 'build', '--payment-verification-key-file',
                                self.key.with_suffix('.vkey'), '--testnet-magic', '164')
        self.call('address', 'key-gen', '--verification-key-file', self.root / 'recipient.vkey',
                  '--signing-key-file', self.root / 'recipient.skey')
        self.recipient = self.call('address', 'build', '--payment-verification-key-file',
                                   self.root / 'recipient.vkey', '--testnet-magic', '164')
        funds = self.utxo(self.sender)
        txin = max(funds, key=lambda k: funds[k]['value']['lovelace'])
        amount = funds[txin]['value']['lovelace']
        inputs, unit = self.fund_inputs(txin, amount)
        change = unit - cfg['fee'] - cfg['outputs_per_tx'] * cfg['lovelace_per_output']
        outputs = [(self.recipient, cfg['lovelace_per_output'])] * cfg['outputs_per_tx'] + [(self.sender, change)]
        print(f'PREPARE {len(inputs)} signed payments ({cfg["outputs_per_tx"]} outputs plus change)', flush=True)
        with ThreadPoolExecutor(max_workers=6) as pool:
            self.items = list(pool.map(lambda pair: self.sign(f'tx-{pair[0]:05}', pair[1], outputs, cfg['fee']), enumerate(inputs)))
        # Decode the actual witness using the same CLI used to sign it.
        view = json.loads(self.call('debug', 'transaction', 'view', '--tx-file', self.items[0]['file']))
        self.witness = {}
        for key, value in view['witnesses'][0].items():
            hex_value = re.search(r'"([0-9a-fA-F]+)"', value)
            self.witness[key] = {'type': value.split('"')[0].strip(),
                                 'bytes': len(hex_value.group(1)) // 2 if hex_value else None}
        (self.root / 'prepared.json').write_text(json.dumps(self.items, indent=2) + '\n')
        print(f'READY payments: {len(self.items)}, {self.items[0]["bytes"]} bytes each, {self.witness}', flush=True)

    def fund_inputs(self, txin, amount):
        """Split funds in bounded groups, then lanes, then payment inputs."""
        cfg = self.config
        groups, lanes, per_lane = cfg.get('groups', 1), cfg['lanes'], cfg['per_lane']
        if not (1 <= groups <= 64 and 1 <= lanes <= 64 and 1 <= per_lane <= 192):
            raise ValueError('funding supports 1..64 groups, 1..64 lanes and 1..192 payments per lane')
        group_amount = (amount - cfg['fee']) // groups if groups > 1 else amount
        lane_amount = (group_amount - cfg['fee']) // lanes
        unit = (lane_amount - cfg['fee']) // per_lane
        change = unit - cfg['fee'] - cfg['outputs_per_tx'] * cfg['lovelace_per_output']
        if change < 2000000:
            raise RuntimeError('insufficient genesis funds per payment')
        if groups > 1:
            root = self.sign('funding-groups', txin, [(self.sender, group_amount)] * groups,
                             amount - group_amount * groups)
            self.submit(root)
            group_inputs = [f'{root["txid"]}#{g}' for g in range(groups)]
            self.wait_outputs(set(group_inputs))
        else:
            group_inputs = [txin]
        inputs = []
        for g, group_input in enumerate(group_inputs):
            print(f'PREPARE funding group {g + 1}/{groups}', flush=True)
            split = self.sign(f'funding-{g}', group_input, [(self.sender, lane_amount)] * lanes,
                              group_amount - lane_amount * lanes)
            self.submit(split)
            self.wait_outputs({f'{split["txid"]}#{i}' for i in range(lanes)})

            def fund_lane(i):
                tx = self.sign(f'funding-{g}-{i}', f'{split["txid"]}#{i}',
                               [(self.sender, unit)] * per_lane, lane_amount - unit * per_lane)
                self.submit(tx)
                return tx

            with ThreadPoolExecutor(max_workers=4) as pool:
                funding = list(pool.map(fund_lane, range(lanes)))
            batch = [f'{tx["txid"]}#{j}' for tx in funding for j in range(per_lane)]
            self.wait_outputs(set(batch))
            inputs.extend(batch)
        return inputs, unit

    def start(self):
        self.start_time = time.time()
        self.thread = threading.Thread(target=self.feed)
        self.thread.start()

    def feed(self):
        rate = self.config['rate_per_second']
        futures = []
        started = time.monotonic()
        def send(record, item):
            record['attempted_at'] = time.time()
            try:
                self.submit(item)
                record['accepted_at'] = time.time()
            except Exception as error:
                record['error'] = str(error)
                record['failed_at'] = time.time()
        try:
            with ThreadPoolExecutor(max_workers=4) as pool:
                for i, item in enumerate(self.items):
                    if self.halt.wait(max(0, started + i / rate - time.monotonic())):
                        break
                    record = {'txid': item['txid'], 'scheduled_at': time.time()}
                    self.records.append(record)
                    futures.append(pool.submit(send, record, item))
                else:
                    self.error = 'prepared workload exhausted before measurement ended'
                for future in futures:
                    future.cancel()
        except Exception as error:
            self.error = repr(error)

    def stop(self):
        if self.thread:
            self.end_time = time.time()
            self.halt.set()
            self.thread.join()
            self.thread = None
            (self.root / 'submissions.json').write_text(json.dumps(self.records, indent=2) + '\n')

    def summary(self):
        outputs = self.utxo(self.recipient)
        included = {key.split('#')[0] for key in outputs}
        errors = [r for r in self.records if 'error' in r]
        if self.error:
            raise RuntimeError(self.error)
        return {'config': self.config, 'started_at': self.start_time, 'stopped_at': self.end_time,
                'prepared': len(self.items), 'scheduled': len(self.records),
                'accepted': sum('accepted_at' in r for r in self.records),
                'accepted_before_stop': sum(r.get('accepted_at', float('inf')) <= self.end_time for r in self.records),
                'included_at_end': len(included), 'failed': len(errors),
                'not_attempted': sum('attempted_at' not in r for r in self.records),
                'error_examples': errors[:3], 'transaction_bytes': sorted({i['bytes'] for i in self.items}),
                'witness': self.witness}
