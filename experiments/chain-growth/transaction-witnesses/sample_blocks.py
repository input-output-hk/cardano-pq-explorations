"""Stratified random blocks across complete epochs, including empty blocks.

Every epoch is partitioned into --strata consecutive height ranges. Within
each range draw without replacement. Store N and n, so every block has
inclusion probability n/N; transactions inherit their block's weight.

Epoch bounds come from Koios and must agree with the frozen epoch count.
Local listings are optional lookup caches, never sampling populations.
Overlapping rows are deduplicated and conflicting identities are rejected.
An epoch is saved atomically; changing a design cannot reuse its cache.

Run from chain-growth:
  python3 transaction-witnesses/sample_blocks.py --last-epoch 655
  python3 transaction-witnesses/sample_blocks.py --self-test
"""

import argparse
import csv
import hashlib
import json
import os
import random
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from koios import get, koios_headers

KOIOS = 'https://api.koios.rest/api/v1'
FIELDS = ['hash', 'block_height', 'epoch_no', 'block_size', 'tx_count',
          'stratum', 'population', 'sample_n', 'first_height', 'last_height']
BLOCK_FIELDS = ['hash', 'block_height', 'epoch_no', 'block_size', 'tx_count']
DESIGN = 'height-stratified-srs-v1'


def atomic_json(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + '.tmp')
    tmp.write_text(json.dumps(value, indent=2, sort_keys=True) + '\n')
    os.replace(tmp, path)


def checksum(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for block in iter(lambda: f.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def normalize(row):
    return {k: str(row[k]) if k == 'hash' else int(row[k]) for k in BLOCK_FIELDS}


def merge_row(rows, row):
    row = normalize(row)
    height = row['block_height']
    if height in rows and rows[height] != row:
        raise ValueError(f'conflicting block at height {height}')
    rows[height] = row


def load_listings(paths, wanted):
    """Lookup only preselected heights; input multiplicity cannot affect draws."""
    rows = {}
    for path in paths:
        with open(path, newline='') as f:
            for row in csv.DictReader(f):
                if int(row['block_height']) in wanted:
                    merge_row(rows, row)
    hashes = [r['hash'] for r in rows.values()]
    if len(hashes) != len(set(hashes)):
        raise ValueError('same hash at multiple heights')
    return rows


def draw_heights(first, population, need, strata, seed, epoch):
    if population <= 0 or strata <= 0 or need < 2 * strata:
        raise ValueError('positive population; at least two draws per stratum required')
    k = min(strata, population)
    rows = []
    for s in range(k):
        lo = first + population * s // k
        hi = first + population * (s + 1) // k
        n = min(hi - lo, need // k + (s < need % k))
        rng = random.Random(f'{DESIGN}:{seed}:{epoch}:{s}')
        for height in sorted(rng.sample(range(lo, hi), n)):
            rows.append(dict(block_height=height, epoch_no=epoch, stratum=s,
                             population=hi-lo, sample_n=n, first_height=lo, last_height=hi-1))
    return rows


def validate_frame(rows):
    hashes, heights = set(), set()
    groups = defaultdict(list)
    for r in rows:
        if r['hash'] in hashes or int(r['block_height']) in heights:
            raise ValueError('duplicate sampled block')
        hashes.add(r['hash']); heights.add(int(r['block_height']))
        groups[int(r['epoch_no']), int(r['stratum'])].append(r)
    for key, group in groups.items():
        r = group[0]
        lo, hi, N, n = (int(r[k]) for k in ('first_height', 'last_height', 'population', 'sample_n'))
        if N != hi-lo+1 or len(group) != n or not 0 < n <= N or (n < 2 and n < N):
            raise ValueError(f'incomplete or invalid stratum {key}')
        for b in group:
            if any(int(b[k]) != int(r[k]) for k in ('first_height', 'last_height', 'population', 'sample_n')):
                raise ValueError(f'inconsistent stratum {key}')
            if not lo <= int(b['block_height']) <= hi:
                raise ValueError(f'block outside stratum {key}')
    for epoch in {e for e, _ in groups}:
        strata = sorted((s, g[0]) for (e, s), g in groups.items() if e == epoch)
        if [s for s, _ in strata] != list(range(len(strata))):
            raise ValueError(f'missing stratum in epoch {epoch}')
        for (_, a), (_, b) in zip(strata, strata[1:]):
            if int(a['last_height']) + 1 != int(b['first_height']):
                raise ValueError(f'noncontiguous strata in epoch {epoch}')
    return groups


def query(url, headers):
    return json.loads(get(url, headers)[1])


def epoch_bounds(epoch, count, cache, headers):
    path = cache / f'bounds_{epoch}.json'
    if path.exists():
        bounds = json.loads(path.read_text())
    else:
        prefix = f'{KOIOS}/blocks?epoch_no=eq.{epoch}&select=block_height&limit=1&order=block_height.'
        first = query(prefix+'asc', headers)
        last = query(prefix+'desc', headers)
        if len(first) != 1 or len(last) != 1:
            raise ValueError(f'cannot resolve epoch {epoch}')
        bounds = [int(first[0]['block_height']), int(last[0]['block_height'])]
        atomic_json(path, bounds)
    if bounds[1] - bounds[0] + 1 != count:
        raise ValueError(f'epoch {epoch}: bounds disagree with frozen count {count}')
    return bounds


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--listing', action='append', default=[], help='optional explicit lookup cache; repeatable')
    ap.add_argument('--epoch-info', default='data/epoch_info.json')
    ap.add_argument('--first-epoch', type=int, default=208)
    ap.add_argument('--last-epoch', type=int, default=655)
    ap.add_argument('--per-epoch', type=int, default=200)
    ap.add_argument('--dense-from', type=int, default=634)
    ap.add_argument('--dense-per-epoch', type=int, default=500)
    ap.add_argument('--strata', type=int, default=10)
    ap.add_argument('--seed', type=int, default=1)
    ap.add_argument('--workers', type=int, default=4)
    ap.add_argument('--out', default='data/survey/sample_blocks.csv')
    ap.add_argument('--self-test', action='store_true')
    args = ap.parse_args()
    if args.self_test:
        self_test(); return
    if args.first_epoch > args.last_epoch or args.workers < 1:
        ap.error('invalid epoch range or workers')
    for need in (args.per_epoch, args.dense_per_epoch):
        draw_heights(1, 21600, need, args.strata, args.seed, 1)
    headers = koios_headers()
    info_path = Path(args.epoch_info)
    if not info_path.exists():
        atomic_json(info_path, query(f'{KOIOS}/epoch_info?_include_next_epoch=false', headers))
    info = {int(r['epoch_no']): r for r in json.loads(info_path.read_text())}
    epochs = list(range(args.first_epoch, args.last_epoch + 1))
    out = Path(args.out)
    cache = out.parent / 'sample_cache'
    cache.mkdir(parents=True, exist_ok=True)
    config = dict(design=DESIGN, first_epoch=args.first_epoch, last_epoch=args.last_epoch,
                  per_epoch=args.per_epoch, dense_from=args.dense_from,
                  dense_per_epoch=args.dense_per_epoch, strata=args.strata, seed=args.seed,
                  epoch_info_sha256=checksum(info_path))
    config_path = cache / 'design.json'
    if config_path.exists() and json.loads(config_path.read_text()) != config:
        raise ValueError('design changed: use a new output directory')
    atomic_json(config_path, config)
    # Check that every epoch has ended using the frozen endpoint, or Koios tip.
    import time
    if any(int(info[e].get('end_time', 0)) > time.time() for e in epochs):
        raise ValueError('cannot sample an unfinished epoch')
    if any(not info[e].get('end_time') for e in epochs):
        tip = int(query(f'{KOIOS}/tip', headers)[0]['epoch_no'])
        if args.last_epoch >= tip:
            raise ValueError('cannot sample an unfinished epoch')
    def plan(epoch):
        count = int(info[epoch]['blk_count'])
        first, _ = epoch_bounds(epoch, count, cache, headers)
        need = args.dense_per_epoch if epoch >= args.dense_from else args.per_epoch
        return epoch, draw_heights(first, count, need, args.strata, args.seed, epoch)
    plans = {}
    with ThreadPoolExecutor(args.workers) as pool:
        for e, rows in pool.map(plan, epochs):
            plans[e] = rows
            print(f'planned epoch {e}: {len(rows)} blocks', flush=True)
    wanted = {r['block_height'] for rows in plans.values() for r in rows}
    local = load_listings(args.listing, wanted)
    def resolve(epoch):
        path = cache / f'sample_{epoch}.json'
        if path.exists():
            rows = json.loads(path.read_text())
        else:
            found = {h: local[h] for h in (r['block_height'] for r in plans[epoch]) if h in local}
            missing = [r['block_height'] for r in plans[epoch] if r['block_height'] not in found]
            for i in range(0, len(missing), 70):
                batch = missing[i:i+70]
                url = (f'{KOIOS}/blocks?select={",".join(BLOCK_FIELDS)}&block_height=in.'
                       f'({",".join(map(str,batch))})&order=block_height.asc&limit=1000')
                result = query(url, headers)
                if {int(r['block_height']) for r in result} != set(batch) or len(result) != len(batch):
                    raise ValueError(f'epoch {epoch}: incomplete block response')
                for row in result:
                    merge_row(found, row)
            rows = []
            for selected in plans[epoch]:
                b = found[selected['block_height']]
                if b['epoch_no'] != epoch:
                    raise ValueError('sample height belongs to another epoch')
                rows.append({**selected, **b})
            atomic_json(path, rows)
        validate_frame(rows)
        if [{k:r[k] for k in plans[epoch][0]} for r in rows] != plans[epoch]:
            raise ValueError('cached sample differs from deterministic plan')
        return epoch, rows
    sampled = []
    with ThreadPoolExecutor(args.workers) as pool:
        for e, rows in pool.map(resolve, epochs):
            sampled.extend(rows)
            print(f'resolved epoch {e}: {len(rows)} blocks', flush=True)
    validate_frame(sampled)
    tmp = out.with_suffix('.tmp')
    with tmp.open('w', newline='') as f:
        writer = csv.DictWriter(f, fieldnames=FIELDS)
        writer.writeheader(); writer.writerows(sampled)
    os.replace(tmp, out)
    atomic_json(out.with_suffix('.manifest.json'), {**config, 'blocks':len(sampled),
                'empty_blocks':sum(r['tx_count'] == 0 for r in sampled),
                'frame_sha256':checksum(out), 'api':KOIOS,
                'epoch_bounds':{str(e):[plans[e][0]['first_height'], plans[e][-1]['last_height']] for e in epochs}})
    print(f'done: {out}', flush=True)


def self_test():
    import tempfile
    a = draw_heights(100, 107, 40, 10, 1, 208)
    assert a == draw_heights(100, 107, 40, 10, 1, 208)
    assert len({r['block_height'] for r in a}) == 40
    assert {r['stratum'] for r in a} == set(range(10))
    rows = [{**r, 'hash':str(r['block_height']), 'block_size':4, 'tx_count':0} for r in a]
    validate_frame(rows)
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)/'a.csv'
        with p.open('w', newline='') as f:
            w = csv.DictWriter(f, fieldnames=FIELDS); w.writeheader(); w.writerows(rows)
        assert len(load_listings([p,p], {r['block_height'] for r in rows})) == 40
    for bad in (rows[:-1], rows+[rows[0]]):
        try: validate_frame(bad)
        except ValueError: pass
        else: raise AssertionError('invalid frame accepted')
    # Every height, including both endpoints, is eligible across seeds.
    seen = {r['block_height'] for seed in range(200)
            for r in draw_heights(1, 100, 20, 10, seed, 208)}
    assert seen == set(range(1,101))
    print('self-test ok')


if __name__ == '__main__':
    main()
