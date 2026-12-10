"""Replay sampling on complete known block populations to measure error.

Compares the old one-page/non-empty design with uniform draws across ten
height strata at 100, 200 and 500 blocks/epoch, including empty blocks.
Uses listed body bytes and transaction counts, for which a census exists.
This validates the sampling design, not unseen witness-count tails.

Run from chain-growth:
  python3 transaction-witnesses/sampling_study.py --listing data/blocks.csv
"""
import argparse
import csv
import json
import math
import random
from array import array
from collections import defaultdict

from sample_blocks import checksum, atomic_json, validate_frame
from survey import read_frame, estimate


def moments(values, N):
    n=len(values); mean=math.fsum(values)/n
    var=N*N*(1-n/N)*math.fsum((x-mean)**2 for x in values)/(n*(n-1)) if n<N else 0
    return N*mean,var


def stratified(values, need, seed):
    N=len(values);total=var=0
    for s in range(10):
        lo,hi=N*s//10,N*(s+1)//10
        rng=random.Random(f'study:{seed}:{s}')
        picked=rng.sample(range(lo,hi),min(need//10,hi-lo))
        y,v=moments([values[i] for i in picked],hi-lo)
        total+=y;var+=v
    return total,math.sqrt(var)


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--listing',default='data/blocks.csv')
    ap.add_argument('--epoch-info',default='data/epoch_info.json')
    ap.add_argument('--replicates',type=int,default=100)
    ap.add_argument('--first-epoch',type=int,default=532)
    ap.add_argument('--last-epoch',type=int,default=654)
    ap.add_argument('--out',default='out/survey/sampling_study.json')
    ap.add_argument('--frame', help='also compare the actual selected sample with the census')
    args=ap.parse_args()
    with open(args.epoch_info) as f:
        info={int(r['epoch_no']):int(r['blk_count']) for r in json.load(f)}
    arrays=defaultdict(lambda: {'heights':array('I'),'bytes':array('I'),'txs':array('I')})
    with open(args.listing,newline='') as f:
        for r in csv.DictReader(f):
            a=arrays[int(r['epoch_no'])]
            for field,key in [('heights','block_height'),('bytes','block_size'),('txs','tx_count')]:
                a[field].append(int(r[key]))
    complete={}
    for e,a in arrays.items():
        if not args.first_epoch <= e <= args.last_epoch:continue
        if len(a['heights'])!=info[e]:continue
        if a['heights'][0]>a['heights'][-1]:
            for v in a.values():v.reverse()
        if any(b!=a+1 for a,b in zip(a['heights'],a['heights'][1:])):
            raise ValueError('census contains gaps or duplicates')
        complete[e]=a
    if set(complete) != set(range(args.first_epoch,args.last_epoch+1)):
        raise ValueError('the requested census epoch range is not complete')
    selected_check = {}
    if args.frame:
        frame = read_frame(args.frame)
        groups = validate_frame(frame)
        for e, a in sorted(complete.items()):
            selected = {k:v for k,v in groups.items() if k[0] == e}
            if not selected: continue
            checks = {}
            for metric, field in [('bytes','block_size'),('txs','tx_count')]:
                vals = {r['hash']:r[field] for rows in selected.values() for r in rows}
                est = estimate(selected, vals)
                truth = sum(a[metric])
                checks[metric] = {**est, 'census':truth, 'covered':est['low'] <= truth <= est['high']}
            selected_check[str(e)] = checks
    stats=defaultdict(list)
    for e,a in sorted(complete.items()):
        N=len(a['heights']);nonempty=sum(x>0 for x in a['txs'])
        totals={m:sum(a[m]) for m in ('bytes','txs')}
        empty_body=sum(b for b,t in zip(a['bytes'],a['txs']) if t==0)
        offsets=list(range(0,max(1,N-999),500))
        for rep in range(args.replicates):
            seed=100000*e+rep
            rng=random.Random(seed)
            offsets_shuffled=offsets[:];rng.shuffle(offsets_shuffled)
            candidates=set()
            while len(candidates)<300 and offsets_shuffled:
                off=offsets_shuffled.pop()
                candidates.update(i for i in range(off,min(off+1000,N)) if a['txs'][i])
            chosen=rng.sample(sorted(candidates),min(100,len(candidates)))
            for metric in ('bytes','txs'):
                # Give the old design the true non-empty population and exact
                # empty-body contribution; isolate temporal selection error.
                est,var=moments([a[metric][i] for i in chosen],nonempty)
                if metric=='bytes':est+=empty_body
                truth=totals[metric]
                stats[('old_page100',metric)].append(((est-truth)/truth,abs(est-truth)<=1.96*math.sqrt(var)))
                for n in (100,200,500):
                    est,se=stratified(a[metric],n,seed)
                    stats[(f'strata{n}',metric)].append(((est-truth)/truth,abs(est-truth)<=1.96*se))
        print(f'census replay epoch {e}',flush=True)
    result={}
    for (method,metric),rs in stats.items():
        errors=[r[0] for r in rs]
        result[f'{method}.{metric}']=dict(trials=len(rs),mean_relative_error=sum(errors)/len(rs),
            relative_rmse=math.sqrt(sum(x*x for x in errors)/len(rs)),
            pointwise_95_coverage=sum(r[1] for r in rs)/len(rs))
    atomic_json(args.out,dict(first_epoch=min(complete),last_epoch=max(complete),epochs=len(complete),
        replicates=args.replicates,listing_sha256=checksum(args.listing),
        epoch_info_sha256=checksum(args.epoch_info),results=result,
        selected_frame_sha256=checksum(args.frame) if args.frame else None,
        selected_frame_checks=selected_check))


if __name__=='__main__':main()
