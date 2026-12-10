"""Regression checks for offline shutdown-error reporting; no nodes required."""
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

HARNESS = pathlib.Path(__file__).resolve().parents[1] / 'dozen-devnet'


class ShutdownAnalysisTests(unittest.TestCase):
    def analyse(self, lifecycle=None):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            def event(second, ns, data):
                return {'at': f'2026-10-05T12:00:{second:02d}.000000000Z',
                        'ns': ns, 'data': data}
            producer = [event(0, 'Forge.Loop.ForgedBlock',
                              {'block': 'abc', 'slot': 0, 'blockNo': 0})]
            receiver = [event(1, 'ChainSync.Client.DownloadedHeader', {'block': 'abc'}),
                        event(2, 'BlockFetch.Client.CompletedBlockFetch', {'block': 'abc'}),
                        event(3, 'ChainDB.AddBlockEvent.AddedToCurrentChain', {'newtip': 'abc@0'})]
            for second in (4, 6, 9):
                receiver.append(event(second, 'Net.Mux.Remote', {'kind': 'MuxErrored'}))
            receiver.append(event(6, 'Net.Mux.Remote', {'kind': 'HeaderSizeTooLarge'}))
            for node, events in [('bp1', producer), ('relay11', receiver)]:
                (root / node).mkdir()
                (root / node / 'node.log').write_text(''.join(json.dumps(e) + '\n' for e in events))
            if lifecycle is not None:
                (root / 'lifecycle.jsonl').write_text(''.join(
                    json.dumps({'at': f'2026-10-05T12:00:{second:02d}Z', 'event': kind}) + '\n'
                    for second, kind in lifecycle))
            output = root / 'analysis.json'
            subprocess.run([sys.executable, str(HARNESS / 'scripts/analyse.py'), str(root),
                            '--skip-slots', '0', '--json', str(output)],
                           check=True, capture_output=True, text=True)
            return json.loads(output.read_text())

    def test_stop_and_restart_preserve_operational_errors_and_timings(self):
        before = self.analyse()
        after = self.analyse([(0, 'start'), (5, 'stop'), (8, 'start')])
        self.assertEqual(before['rows'], after['rows'])
        self.assertEqual(after['failures']['relay11'],
                         {'MuxErrored': 2, 'HeaderSizeTooLarge': 1})
        self.assertEqual(after['shutdown_failures'], {'relay11': {'MuxErrored': 1}})

    def test_final_stop_separates_later_bearer_errors_only(self):
        result = self.analyse([(0, 'start'), (5, 'stop')])
        self.assertEqual(result['failures']['relay11'],
                         {'MuxErrored': 1, 'HeaderSizeTooLarge': 1})
        self.assertEqual(result['shutdown_failures'], {'relay11': {'MuxErrored': 2}})

    def test_old_logs_keep_all_errors(self):
        result = self.analyse()
        self.assertEqual(result['failures']['relay11']['MuxErrored'], 3)
        self.assertEqual(result['shutdown_failures'], {})

    def test_running_network_keeps_all_errors(self):
        result = self.analyse([(0, 'start')])
        self.assertEqual(result['failures']['relay11']['MuxErrored'], 3)
        self.assertEqual(result['shutdown_failures'], {})


if __name__ == '__main__':
    unittest.main()
