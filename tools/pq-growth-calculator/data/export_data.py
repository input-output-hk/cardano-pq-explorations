"""Export the calculator's data file from the chain-growth survey outputs.

Reads the stratified block frame and the per-transaction anatomy written by
experiments/chain-growth/transaction-witnesses (sample_blocks.py,
witness_anatomy.py) and the weighted estimates from survey.py, and writes
calculator-data.json next to this script:

  periods     for recent, alonzo, babbage and all: weighted totals and two
              histograms. Transactions are binned by (class, signature
              count, size bin) with weighted count and byte sum, so byte
              totals are exact and only the share over a size limit is
              approximated by the bin. Blocks are binned by (body size bin,
              signature count) for the share of blocks over the body limit.
  fixtures    the survey's own estimates for the same periods, which the
              TypeScript test reproduces within one percent.

Weights are population/sample_n per block, the same design weights as
survey.py. Transaction classes follow survey.py: plutus if any Plutus
script or redeemer, else native if any native script, else plain.

Run from anywhere, with Python 3 and the standard library only:

  python3 data/export_data.py --chain-growth ../../experiments/chain-growth
  python3 data/export_data.py --check      # also compare the histograms with exact per-transaction figures
"""
import argparse
import csv
import json
import sys
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_CHAIN_GROWTH = HERE.parents[2] / 'experiments' / 'chain-growth'
PERIODS = {
    'recent': dict(label='Recent traffic, May to Sep 2026', eras=None),
    'alonzo': dict(label='Alonzo peak, Sep 2021 to Sep 2022', eras={'alonzo'}),
    'babbage': dict(label='Babbage, Sep 2022 to Sep 2024', eras={'babbage'}),
    'all': dict(label='All of Shelley onward, Jul 2020 to Sep 2026', eras='all'),
}
CLASSES = ('plain', 'native', 'plutus')
FIXTURE_METRICS = ('mean_tx_bytes', 'witnesses_per_tx', 'tx_share', 'growth_factor',
                   'retained_byte_capacity', 'tx_over_limit', 'body_for_same_count_B',
                   'tx_GB_year', 'pq_GB_year', 'body_utilization_today', 'body_utilization_pq',
                   'blocks_over_limit', 'txs_per_block', 'empty_block_share')
CHECK_SIZES = (1000, 2000, 3500, 5000, 8000)
MAX_TX = 16_384
MAX_BODY = 90_112
SIG_TODAY = 96


def classify(r):
    return 'plutus' if r['redeemer_n'] or r['plutus_n'] else 'native' if r['native_n'] else 'plain'


def load(chain_growth, recent_from):
    sys.path.insert(0, str(chain_growth / 'transaction-witnesses'))
    from survey import read_frame, era_of  # validates the frame against its manifest
    frame = {r['hash']: r for r in read_frame(chain_growth / 'data' / 'survey' / 'sample_blocks.csv')}
    blocks = {}
    for h, f in frame.items():
        blocks[h] = dict(weight=f['population'] / f['sample_n'], epoch=f['epoch_no'], era=era_of(f['epoch_no']),
                         body=f['block_size'], txs=[], witnesses=0)
    with open(chain_growth / 'data' / 'survey' / 'txs.csv', newline='') as fh:
        for row in csv.DictReader(fh):
            b = blocks[row['block_hash']]
            r = {k: int(row[k]) for k in ('size', 'vkey_n', 'bootstrap_n', 'native_n', 'plutus_n', 'redeemer_n')}
            w = r['vkey_n'] + r['bootstrap_n']
            b['txs'].append((classify(r), w, r['size']))
            b['witnesses'] += w
    for h, b in blocks.items():
        if len(b['txs']) != frame[h]['tx_count']:
            raise ValueError(f'incomplete block {h}')
    epochs = sorted({b['epoch'] for b in blocks.values()})
    return blocks, epochs, recent_from


def in_period(name, spec, b, recent_from):
    if name == 'recent':
        return b['epoch'] >= recent_from
    if spec['eras'] == 'all':
        return True
    return b['era'] in spec['eras']


def build_period(name, spec, blocks, recent_from, tx_bin, block_bin):
    cells = {c: defaultdict(lambda: [0.0, 0.0]) for c in CLASSES}
    block_cells = defaultdict(float)
    tot = defaultdict(float)
    epochs = set()
    for b in blocks.values():
        if not in_period(name, spec, b, recent_from):
            continue
        w = b['weight']
        epochs.add(b['epoch'])
        tot['blocks'] += w
        tot['bodyBytes'] += w * b['body']
        tot['blockWitnesses'] += w * b['witnesses']
        tot['emptyBlocks'] += w * (len(b['txs']) == 0)
        tot['txs'] += w * len(b['txs'])
        block_cells[(b['body'] // block_bin, b['witnesses'])] += w
        for cls, sigs, size in b['txs']:
            cell = cells[cls][(sigs, size // tx_bin)]
            cell[0] += w
            cell[1] += w * size
    if not epochs:
        raise ValueError(f'no blocks in period {name}')
    return dict(
        label=spec['label'],
        epochs=[min(epochs), max(epochs)],
        days=5 * len(epochs),
        blocks=tot['blocks'], bodyBytes=tot['bodyBytes'], blockWitnesses=tot['blockWitnesses'],
        emptyBlocks=tot['emptyBlocks'], txs=tot['txs'],
        classes={c: [[sigs, sbin, sig6(n), sig6(byts)] for (sigs, sbin), (n, byts) in sorted(cells[c].items())]
                 for c in CLASSES},
        blockCells=[[bbin, sigs, sig6(n)] for (bbin, sigs), n in sorted(block_cells.items())],
    )


def sig6(x):
    return float(f'{x:.6g}')


def fixtures(chain_growth):
    out = []
    with open(chain_growth / 'out' / 'survey' / 'estimates.csv', newline='') as fh:
        for r in csv.DictReader(fh):
            if r['period'] in PERIODS and r['metric'] in FIXTURE_METRICS and r['estimate']:
                out.append(dict(period=r['period'], cls=r['cls'], witness=int(r['pq_witness']),
                                metric=r['metric'], value=float(r['estimate'])))
    return out


# --check: the same arithmetic the TypeScript model does, from the histogram, against exact per-transaction figures.
def from_histogram(period, tx_bin, block_bin, witness):
    extra = witness - SIG_TODAY
    bytes_today = bytes_pq = txs = over = 0.0
    for cls in CLASSES:
        for sigs, sbin, n, byts in period['classes'][cls]:
            txs += n
            bytes_today += byts
            bytes_pq += byts + n * sigs * extra
            # share of the bin over the limit, taking the bin as uniform
            threshold = MAX_TX - sigs * extra
            hi = (sbin + 1) * tx_bin
            over += n * min(1.0, (hi - threshold) / tx_bin) if hi > threshold else 0.0
    blocks_over = 0.0
    for bbin, sigs, n in period['blockCells']:
        threshold = MAX_BODY - sigs * extra
        hi = (bbin + 1) * block_bin
        blocks_over += n * min(1.0, (hi - threshold) / block_bin) if hi > threshold else 0.0
    return dict(growth_factor=bytes_pq / bytes_today, tx_over_limit=over / txs,
                blocks_over_limit=blocks_over / period['blocks'])


def exact(name, spec, blocks, recent_from, witness):
    extra = witness - SIG_TODAY
    bytes_today = bytes_pq = txs = over = nblocks = blocks_over = 0.0
    for b in blocks.values():
        if not in_period(name, spec, b, recent_from):
            continue
        w = b['weight']
        nblocks += w
        blocks_over += w * (b['body'] + b['witnesses'] * extra > MAX_BODY)
        for cls, sigs, size in b['txs']:
            txs += w
            bytes_today += w * size
            bytes_pq += w * (size + sigs * extra)
            over += w * (size + sigs * extra > MAX_TX)
    return dict(growth_factor=bytes_pq / bytes_today, tx_over_limit=over / txs, blocks_over_limit=blocks_over / nblocks)


def check(data, blocks, recent_from):
    worst = 0.0
    for name, spec in PERIODS.items():
        for witness in CHECK_SIZES:
            approx = from_histogram(data['periods'][name], data['txBin'], data['blockBin'], witness)
            truth = exact(name, spec, blocks, recent_from, witness)
            for metric in truth:
                rel = abs(approx[metric] - truth[metric]) / truth[metric] if truth[metric] else 0.0
                worst = max(worst, rel)
                flag = '  <-- over 1%' if rel > 0.01 else ''
                print(f'{name:8s} {witness:5d} {metric:18s} exact {truth[metric]:.5f} histogram {approx[metric]:.5f} rel {rel:.2%}{flag}')
    print(f'worst relative error {worst:.2%}')
    return worst


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--chain-growth', type=Path, default=DEFAULT_CHAIN_GROWTH)
    ap.add_argument('--out', type=Path, default=HERE / 'calculator-data.json')
    ap.add_argument('--recent-from', type=int, default=634, help='first epoch of the recent window (survey.py --dense-from)')
    ap.add_argument('--last-date', default='2026-09-16', help='date the last sampled epoch ended, shown in the page footer')
    ap.add_argument('--tx-bin', type=int, default=64, help='transaction size bin, bytes')
    ap.add_argument('--block-bin', type=int, default=512, help='block body size bin, bytes')
    ap.add_argument('--check', action='store_true')
    args = ap.parse_args()

    blocks, epochs, recent_from = load(args.chain_growth, args.recent_from)
    data = dict(
        generated=datetime.now(timezone.utc).strftime('%Y-%m-%d'),
        source='experiments/chain-growth, transaction-witnesses survey',
        dataWindow=dict(firstEpoch=epochs[0], lastEpoch=epochs[-1], lastDate=args.last_date, recentFromEpoch=recent_from),
        txBin=args.tx_bin, blockBin=args.block_bin, sigBytesToday=SIG_TODAY,
        periods={name: build_period(name, spec, blocks, recent_from, args.tx_bin, args.block_bin) for name, spec in PERIODS.items()},
        fixtures=fixtures(args.chain_growth),
    )
    args.out.write_text(json.dumps(data, separators=(',', ':')) + '\n')
    cells = sum(len(p['classes'][c]) for p in data['periods'].values() for c in CLASSES)
    bcells = sum(len(p['blockCells']) for p in data['periods'].values())
    print(f'{args.out}: {args.out.stat().st_size / 1e6:.2f} MB, {cells} transaction cells, {bcells} block cells, {len(data["fixtures"])} fixtures')
    if args.check:
        check(data, blocks, recent_from)


if __name__ == '__main__':
    main()
