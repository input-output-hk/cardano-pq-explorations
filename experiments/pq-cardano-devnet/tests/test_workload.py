"""Check funding conservation and capacity without starting a devnet."""
import contextlib
import io
from pathlib import Path
import sys
import threading
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))
import experiments
from workload import Payments


class FundingTests(unittest.TestCase):
    def configuration(self, blocks):
        with patch.object(sys, 'argv', ['experiments.py', 'run', '--blocks', str(blocks)]), \
                patch.object(experiments, 'run') as run:
            experiments.main()
        return run.call_args.args[1]

    def test_long_run_has_enough_independent_funded_inputs(self):
        for blocks, groups in [(100, 2), (1000, 17)]:
            cfg = self.configuration(blocks)
            tx = cfg['transactions']
            self.assertEqual(tx['groups'], groups)
            payments = Payments.__new__(Payments)
            payments.config, payments.sender = tx, 'sender'
            amount = int(cfg['network']['TOTAL_SUPPLY']) - int(cfg['network']['DELEGATED_SUPPLY'])
            ledger = {'genesis#0': amount}
            signed = {}
            fees = []
            lock = threading.Lock()

            def sign(name, txin, outputs, fee):
                with lock:
                    self.assertNotIn(name, signed)
                    self.assertLessEqual(len(outputs), 192)
                    signed[name] = (txin, outputs, fee)
                return {'txid': name}

            def submit(item):
                with lock:
                    name = item['txid']
                    txin, outputs, fee = signed[name]
                    self.assertEqual(ledger.pop(txin), sum(n for _, n in outputs) + fee)
                    self.assertGreaterEqual(fee, tx['fee'])
                    fees.append(fee)
                    ledger.update({f'{name}#{i}': n for i, (_, n) in enumerate(outputs)})

            payments.sign, payments.submit = sign, submit
            payments.wait_outputs = lambda expected: self.assertTrue(expected <= ledger.keys())
            with contextlib.redirect_stdout(io.StringIO()):
                inputs, unit = payments.fund_inputs('genesis#0', amount)
            self.assertEqual(len(inputs), len(set(inputs)))
            self.assertEqual(set(inputs), set(ledger))
            self.assertGreaterEqual(len(inputs), tx['rate_per_second'] * cfg['measurement']['timeout_seconds'])
            self.assertGreaterEqual(unit, tx['outputs_per_tx'] * tx['lovelace_per_output'] + tx['fee'] + 2000000)
            self.assertEqual(sum(ledger.values()) + sum(fees), amount)

    def test_insufficient_funds_fail_before_submission(self):
        p = Payments.__new__(Payments)
        p.config = self.configuration(1000)['transactions']
        p.sender = 'sender'
        with patch.object(p, 'submit') as submit:
            with self.assertRaisesRegex(RuntimeError, 'insufficient genesis funds'):
                p.fund_inputs('genesis#0', 1000000)
            submit.assert_not_called()


if __name__ == '__main__':
    unittest.main()
