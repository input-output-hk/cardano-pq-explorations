#!/usr/bin/env python3
"""Vendor pinned dependencies and disable their AVX-512 runtime detection.

Run before the AVX2 build. Haswell code generation excludes compile-time
AVX-512 paths; Aerie's own runtime kernels use its backend-override features.
Vendoring keeps the original checkout and shared Cargo cache unchanged.
"""
import argparse
import difflib
import hashlib
import json
from pathlib import Path
import re
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('checkout', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    checkout, output = args.checkout.resolve(), args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    vendor = output / 'vendor'
    assert not vendor.exists(), 'Use a fresh output directory'
    with (output / 'vendor-config.toml').open('w') as config, \
         (output / 'vendor.log').open('w') as log:
        subprocess.run(['cargo', 'vendor', '--locked', '--versioned-dirs',
                        str(vendor)], cwd=checkout, stdout=config, stderr=log, check=True)
    pattern = re.compile(r'(?:std::(?:arch::)?)?is_x86_feature_detected!\(\s*"(avx512[^"\s]*)"\s*\)')
    changes, patches = [], []
    for source in sorted(vendor.rglob('*.rs')):
        before = source.read_text()
        after, count = pattern.subn(lambda m: f'false /* benchmark: {m[1]} disabled */', before)
        if not count:
            continue
        source.write_text(after)
        relative = source.relative_to(vendor)
        crate = vendor / relative.parts[0]
        checksum_path = crate / '.cargo-checksum.json'
        checksums = json.loads(checksum_path.read_text())
        checksums['files'][str(source.relative_to(crate))] = hashlib.sha256(source.read_bytes()).hexdigest()
        checksum_path.write_text(json.dumps(checksums) + '\n')
        changes.append({'file': str(relative), 'replacements': count,
                        'sha256': hashlib.sha256(source.read_bytes()).hexdigest()})
        patches.extend(difflib.unified_diff(before.splitlines(True), after.splitlines(True),
                                           fromfile=f'a/{relative}', tofile=f'b/{relative}'))
    assert changes, 'No runtime dispatch probes found'
    (output / 'disable-avx512.patch').write_text(''.join(patches))
    (output / 'dispatch-changes.json').write_text(json.dumps(changes, indent=2) + '\n')
    print(f'Disabled {sum(c["replacements"] for c in changes)} AVX-512 probes in {len(changes)} dependency files.')


if __name__ == '__main__':
    main()
