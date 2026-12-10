#!/usr/bin/env python3
"""Build the rotation prototype against sibling submodules, including local edits."""
from pathlib import Path
import argparse
import json
import os
import re

experiment = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--node-dir', type=Path,
                    default=experiment.parents[2] / 'external/cardano-node')
args = parser.parse_args()
node = args.node_dir.resolve()
source = (node / 'cabal.project').read_text()
# Keep the release project's indexes and constraints, replacing its pinned forks.
source = re.sub(r'(?m)^source-repository-package\n(?:[ \t].*\n|\n)*', '', source)
packages = [
    os.path.relpath(experiment / 'tools', node),
    '../cardano-base/cardano-crypto-class',
    '../ouroboros-network/cardano-diffusion',
    '../kes-agent/kes-agent-crypto', '../kes-agent/kes-agent',
    '../ouroboros-consensus',
]
ledger = node.parent / 'cardano-ledger'
packages += [
    '../' + str(p.parent.relative_to(node.parent))
    for p in sorted(ledger.glob('eras/*/impl/*.cabal'))
]
for name in ['cardano-ledger-api', 'cardano-ledger-core', 'cardano-ledger-binary',
             'cardano-protocol', 'cardano-protocol-tpraos', 'cardano-data',
             'small-steps', 'non-integral', 'vector-map']:
    packages.append('../cardano-ledger/libs/' + name)
for package in packages:
    if not list((node / package).glob('*.cabal')):
        raise SystemExit('Missing submodule package: ' + package)
source += '\n-- Local cold-key rotation components.\npackages:\n'
source += ''.join('  ' + json.dumps(p) + '\n' for p in packages)
source += '\npackage blockio\n  flags: +serialblockio\npackage cardano-tracer\n  flags: -systemd\n'
project = node / 'cabal.project.rotation'
project.write_text(source)
print(project)
