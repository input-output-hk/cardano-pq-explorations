"""Design-weighted transaction estimates with block-cluster uncertainty.

Uses the stratified frame from sample_blocks.py and per-transaction CBOR
measurements. Stratum totals are N/n times sampled block totals. Variance
is N² (1-n/N) s²/n. Ratios use the same formula on block residuals y-R*x,
divided by the squared estimated denominator (Taylor linearization).

Intervals are pointwise normal 95% sampling intervals, conditional on the
historical population and fixed byte-inflation scenario. They do not cover
model error, future demand, API mistakes, or unseen rare transaction types.

No packing or real-throughput claim is made: all offered bytes are kept,
and transactions that violate either size limit are reported separately.

Run from chain-growth:
  python3 transaction-witnesses/survey.py
"""
import argparse
import csv
import json
import math
from collections import defaultdict
from pathlib import Path

from sample_blocks import validate_frame, checksum, atomic_json

MAX_TX = 16_384      # maxTxSize
MAX_BODY = 90_112    # maxBlockBodySize
ERAS = [(208, 'shelley'), (236, 'allegra'), (251, 'mary'), (290, 'alonzo'), (365, 'babbage'), (507, 'conway')]


def era_of(epoch):
    era = 'byron'
    for start, name in ERAS:
        if epoch >= start:
            era = name
    return era

SIZES = (1000, 2000, 3500, 5000, 8000)
CLASSES = ('all', 'plain', 'native', 'plutus')


def read_frame(path):
    with open(path, newline='') as f:
        rows = [{k: v if k == 'hash' else int(v) for k,v in r.items()} for r in csv.DictReader(f)]
    validate_frame(rows)
    manifest = Path(path).with_suffix('.manifest.json')
    if manifest.exists() and json.loads(manifest.read_text())['frame_sha256'] != checksum(path):
        raise ValueError('frame checksum differs from manifest')
    return rows


def variance(groups, values):
    result = 0.0
    for key, rows in groups.items():
        N, n = rows[0]['population'], len(rows)
        if n == N:
            continue
        ys = [values[r['hash']] for r in rows]
        mean = math.fsum(ys)/n
        result += N*N*(1-n/N)*math.fsum((y-mean)**2 for y in ys)/(n*(n-1))
    return result


def estimate(groups, values, denominator=None, scale=1.0, bounds=None):
    total = math.fsum(r['population']/r['sample_n']*values[r['hash']]
                      for rows in groups.values() for r in rows)
    if denominator is None:
        value = total
        var = variance(groups, values)
    else:
        den = math.fsum(r['population']/r['sample_n']*denominator[r['hash']]
                        for rows in groups.values() for r in rows)
        if den == 0:
            return dict(estimate=None, se=None, low=None, high=None)
        value = total/den
        residuals = {h: y-value*denominator[h] for h,y in values.items()}
        var = variance(groups, residuals)/den**2
    value *= scale
    se = math.sqrt(max(0.0, var))*abs(scale)
    low, high = value-1.96*se, value+1.96*se
    if bounds:
        low, high = max(bounds[0],low), min(bounds[1],high)
    return dict(estimate=value, se=se, low=low, high=high)


def load_blocks(frame, txs_path):
    blocks = {r['hash']:{'frame':r, 'txs':[], 'counts':defaultdict(float)} for r in frame}
    seen = set()
    with open(txs_path, newline='') as f:
        for row in csv.DictReader(f):
            h = row['block_hash']
            if h not in blocks or row['tx_hash'] in seen:
                raise ValueError('unexpected block or duplicate transaction')
            seen.add(row['tx_hash'])
            r = {k:int(v) for k,v in row.items() if k not in ('tx_hash','block_hash','era')}
            b = blocks[h]
            if r['epoch'] != b['frame']['epoch_no'] or r['block_height'] != b['frame']['block_height']:
                raise ValueError('transaction identity differs from frame')
            b['txs'].append(r)
    for b in blocks.values():
        n = len(b['txs']); f = b['frame']
        if n != f['tx_count']:
            raise ValueError(f'incomplete block {f["hash"]}: {n}/{f["tx_count"]}')
        raw = sum(r['size'] for r in b['txs'])
        if abs(raw-f['block_size']) > 16+4*n:
            raise ValueError(f'body-byte check failed {f["hash"]}')
        for r in b['txs']:
            cls = 'plutus' if r['redeemer_n'] or r['plutus_n'] else 'native' if r['native_n'] else 'plain'
            for c in ('all',cls):
                counts = b['counts']
                counts[c+'.txs'] += 1
                for name,key in [('bytes','size'),('vkey','vkey_n'),('bootstrap','bootstrap_n'),
                                 ('vkey_bytes','vkey_bytes'),('witness_bytes','witness_set_bytes'),
                                 ('plutus_bytes','plutus_bytes'),('redeemer_bytes','redeemer_bytes'),
                                 ('datum_bytes','datum_bytes'),('aux_bytes','aux_bytes')]:
                    counts[c+'.'+name] += r[key]
                counts[c+'.witnesses'] += r['vkey_n']+r['bootstrap_n']
                counts[c+'.script_txs'] += cls != 'plain'
                counts[c+'.bootstrap_txs'] += r['bootstrap_n'] > 0
                for size in SIZES:
                    inflated = r['size']+(r['vkey_n']+r['bootstrap_n'])*(size-96)
                    counts[c+f'.pq{size}'] += inflated
                    counts[c+f'.over{size}'] += inflated > MAX_TX
                    counts[c+f'.overbody{size}'] += inflated > MAX_BODY
        # Zero-valued empty blocks remain in each stratum and its variance.
        b['counts']['all.body_bytes'] = f['block_size']
        b['counts']['all.blocks'] = 1
        b['counts']['all.empty'] = n == 0
        for size in SIZES:
            new_body = f['block_size']+b['counts']['all.witnesses']*(size-96)
            b['counts'][f'all.block_over{size}'] = int(new_body > MAX_BODY)
        del b['txs']
    return blocks


def metrics(groups, blocks, cls, size, epoch_count):
    hashes = [r['hash'] for rows in groups.values() for r in rows]
    def column(name, c=cls):
        return {h:blocks[h]['counts'][c+'.'+name] for h in hashes}
    cache = {}
    def col(name, c=cls):
        key = c+'.'+name
        if key not in cache: cache[key]=column(name,c)
        return cache[key]
    def ratio(y,x,bounds=None,scale=1):
        return estimate(groups,col(y),col(x),scale,bounds)
    specs = {
        'mean_tx_bytes':ratio('bytes','txs'),
        'witnesses_per_tx':ratio('witnesses','txs'),
        'vkeys_per_tx':ratio('vkey','txs'),
        'vkey_byte_share':ratio('vkey_bytes','bytes',(0,1)),
        'witness_byte_share':ratio('witness_bytes','bytes',(0,1)),
        'plutus_byte_share':ratio('plutus_bytes','bytes',(0,1)),
        'redeemer_byte_share':ratio('redeemer_bytes','bytes',(0,1)),
        'datum_byte_share':ratio('datum_bytes','bytes',(0,1)),
        'aux_byte_share':ratio('aux_bytes','bytes',(0,1)),
        'script_tx_share':ratio('script_txs','txs',(0,1)),
        'bootstrap_tx_share':ratio('bootstrap_txs','txs',(0,1)),
        'growth_factor':ratio(f'pq{size}','bytes'),
        'retained_byte_capacity':ratio('bytes',f'pq{size}',(0,1)),
        'mean_pq_bytes':ratio(f'pq{size}','txs'),
        'tx_over_limit':ratio(f'over{size}','txs',(0,1)),
        'tx_over_body_limit':ratio(f'overbody{size}','txs',(0,1)),
        'body_for_same_count_B':ratio(f'pq{size}','bytes',scale=MAX_BODY),
        'tx_share':estimate(groups,col('txs'),col('txs','all'),bounds=(0,1)),
    }
    if cls == 'all':
        for name,key in [('tx_GB_year','bytes'),('pq_GB_year',f'pq{size}'),('body_GB_year','body_bytes')]:
            specs[name] = estimate(groups,col(key),scale=365/(epoch_count*5)/1e9)
        specs['body_utilization_today'] = ratio('body_bytes','blocks',scale=1/MAX_BODY)
        # Keep measured block framing while replacing all key/signature payloads.
        body_pq = {h:col('body_bytes')[h]+col('witnesses')[h]*(size-96) for h in hashes}
        specs['body_utilization_pq'] = estimate(groups,body_pq,col('blocks'),scale=1/MAX_BODY)
        specs['blocks_over_limit'] = ratio(f'block_over{size}','blocks',(0,1))
        specs['empty_block_share'] = ratio('empty','blocks',(0,1))
        specs['txs_per_block'] = ratio('txs','blocks')
    return specs


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--frame', default='data/survey/sample_blocks.csv')
    ap.add_argument('--txs', default='data/survey/txs.csv')
    ap.add_argument('--out', default='out/survey')
    ap.add_argument('--dense-from', type=int, default=634)
    ap.add_argument('--self-test', action='store_true')
    args = ap.parse_args()
    if args.self_test: self_test(); return
    frame = read_frame(args.frame)
    blocks = load_blocks(frame,args.txs)
    all_groups = validate_frame(frame)
    epochs = sorted({e for e,s in all_groups})
    if epochs != list(range(epochs[0],epochs[-1]+1)):
        raise ValueError('missing epoch')
    periods = {'all':epochs, 'recent':[e for e in epochs if e>=args.dense_from]}
    for e in epochs:
        periods.setdefault(era_of(e),[]).append(e)
    periods.update({str(e):[e] for e in epochs})
    output=[]
    for label,es in periods.items():
        if not es: continue
        selected = set(es)
        groups = {k:v for k,v in all_groups.items() if k[0] in selected}
        classes = CLASSES if label == 'recent' else ('all',)
        sizes = SIZES if label == 'recent' else (3500,)
        for cls in classes:
            for size in sizes:
                stats = metrics(groups,blocks,cls,size,len(es))
                for metric,result in stats.items():
                    output.append(dict(period=label,first_epoch=es[0],last_epoch=es[-1],
                        cls=cls,pq_witness=size,metric=metric,**result))
        print(f'estimated {label}',flush=True)
    out=Path(args.out);out.mkdir(parents=True,exist_ok=True)
    with (out/'estimates.csv').open('w',newline='') as f:
        w=csv.DictWriter(f,fieldnames=list(output[0]));w.writeheader();w.writerows(output)
    atomic_json(out/'run.json',dict(frame_sha256=checksum(args.frame),txs_sha256=checksum(args.txs),
        blocks=len(frame),empty_blocks=sum(r['tx_count']==0 for r in frame),
        transactions=sum(r['tx_count'] for r in frame),epochs=len(epochs),
        first_epoch=epochs[0],last_epoch=epochs[-1],interval='pointwise normal 95%, block-cluster Taylor linearization',
        scenario='vkey and bootstrap key/signature payloads; other bytes fixed'))


def self_test():
    # Exact census has no sampling uncertainty; unequal stratum sizes require weights.
    a=[dict(hash='a',population=2,sample_n=2),dict(hash='b',population=2,sample_n=2)]
    b=[dict(hash='c',population=8,sample_n=2),dict(hash='d',population=8,sample_n=2)]
    groups={(1,0):a,(1,1):b}
    values=dict(a=1,b=3,c=10,d=10)
    result=estimate(groups,values)
    assert result['estimate']==84 and result['se']==0
    r=estimate(groups,values,dict(a=1,b=1,c=1,d=1))
    assert r['estimate']==8.4
    result=estimate({(1,0):[dict(hash='a',population=4,sample_n=2),dict(hash='b',population=4,sample_n=2)]},dict(a=1,b=3))
    assert result['estimate']==8 and abs(result['se']-math.sqrt(8))<1e-10
    # Proportional y and x cancel in a ratio's residual variance.
    result=estimate(groups,values,{h:v/2 for h,v in values.items()})
    assert result['estimate']==2 and result['se']==0
    print('self-test ok')


if __name__=='__main__':main()
