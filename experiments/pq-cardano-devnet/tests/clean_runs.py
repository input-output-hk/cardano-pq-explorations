"""Remove completed test runs; preserve unfinished runs and build artifacts."""
import json
import os
from pathlib import Path
import shutil


def clean_runs(root):
    root = Path(root)
    if root.is_symlink():
        raise SystemExit('Refusing to clean a symlinked runs directory.')
    for run in sorted(root.glob('run-*')):
        if run.is_symlink() or not run.is_dir():
            continue
        try:
            result = json.loads((run / 'results.checks.json').read_text())
            if (result.get('status') not in ('passed', 'failed')
                    or not result.get('finished') or 'cleanup_error' in result):
                raise ValueError('run has not completed cleanup')
            for pidfile in (run / 'devnet').glob('*/node.pid'):
                pid = int(pidfile.read_text().strip())
                if pid <= 0:
                    raise ValueError('invalid node PID')
                try:
                    os.kill(pid, 0)
                except ProcessLookupError:
                    continue
                raise ValueError('node process is still present')
        except (OSError, ValueError, AttributeError) as exc:
            print(f'Skipped {run.name}: {exc}')
            continue
        shutil.rmtree(run)
        print(f'Removed {run.name}')


if __name__ == '__main__':
    clean_runs(Path(__file__).resolve().parent / 'runs')
