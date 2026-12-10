"""Measurement windows must exclude startup, preparation and drain blocks."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ANALYSE = Path(__file__).resolve().parents[1] / 'dozen-devnet/scripts/analyse.py'


class WindowTests(unittest.TestCase):
    def test_window_limits_rows_and_size_sample(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            producer, receiver = [], []
            for i, size in enumerate([8000, 700, 710, 90000]):
                block = f'{i:064x}'
                def event(delta, ns, data):
                    return dict(at=f'2026-10-05T12:00:{i * 10 + delta:02}.000Z', ns=ns, data=data)
                producer += [event(0, 'Forge.Loop.ForgedBlock', dict(block=block, slot=i * 10, blockNo=i)),
                             event(0, 'Forge.Loop.AdoptedBlock', dict(blockHash=block, blockSize=size))]
                receiver += [event(1, 'ChainSync.Client.DownloadedHeader', dict(block=block)),
                             event(2, 'BlockFetch.Client.CompletedBlockFetch', dict(block=block)),
                             event(3, 'ChainDB.AddBlockEvent.SwitchedToAFork' if i == 2 else
                                   'ChainDB.AddBlockEvent.AddedToCurrentChain', dict(newtip=block + '@0'))]
            for node, entries in [('bp1', producer), ('relay11', receiver)]:
                (root / node).mkdir()
                (root / node / 'node.log').write_text(''.join(json.dumps(e) + '\n' for e in entries))
            def run(extra):
                result = subprocess.run([sys.executable, str(ANALYSE), str(root), '--skip-slots', '0',
                                         '--from-slot', '10', '--to-slot', '20', '--json', str(root / 'out.json'), *extra],
                                        capture_output=True, text=True, check=True)
                return json.loads((root / 'out.json').read_text()), result.stdout
            data, text = run([])
            self.assertEqual([b['slot'] for b in data['blocks']], [10, 20])
            self.assertEqual([r['size'] for r in data['rows']], [700, 710])
            self.assertIn('min 700  median 705  max 710', text)
            self.assertEqual([r['adopted_ms'] for r in data['rows']], [3000, 3000])
            data, text = run(['--max-blocks', '1'])
            self.assertEqual(len(data['rows']), 1)
            self.assertEqual(data['blocks'][0]['slot'], 10)


if __name__ == '__main__':
    unittest.main()
