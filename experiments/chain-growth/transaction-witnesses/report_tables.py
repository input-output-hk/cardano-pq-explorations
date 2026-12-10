"""Write weighted report tables to out/survey/report_tables.md without editing reports.

Run from chain-growth after survey.py with Python 3 and the standard library.
"""
import argparse
import csv
from collections import Counter, defaultdict
from pathlib import Path
from survey import read_frame

PERIODS = ('recent', 'all', 'shelley', 'allegra', 'mary', 'alonzo', 'babbage', 'conway')
SIZES = (1000, 2000, 3500, 5000, 8000)

def tables(estimates, frame_path, txs_path):
    with open(estimates, newline='') as f:
        stats = {(r['period'],r['cls'],int(r['pq_witness']),r['metric']):float(r['estimate']) for r in csv.DictReader(f)}
    frame = {r['hash']:r for r in read_frame(frame_path)}
    extra = defaultdict(Counter)
    with open(txs_path, newline='') as f:
        for r in csv.DictReader(f):
            b=frame[r['block_hash']]; w=b['population']/b['sample_n']
            for p in ('all',r['era'].lower(),'recent' if int(r['epoch'])>=634 else 'historical'):
                a=extra[p];a['n']+=1;a['txs']+=w
                for k in ('size','bootstrap_bytes','native_bytes','plutus_bytes','datum_bytes','redeemer_bytes'):
                    a[k]+=w*int(r[k])
                a['vkey_'+str(min(6,int(r['vkey_n'])))]+=w
    def v(m,p='recent',c='all',s=3500):return stats[p,c,s,m]
    def n(m,p='recent',c='all',s=3500,pct=False,d=1):
        x=v(m,p,c,s)
        return f'{x:.{d}%}' if pct else f'{x:,.{d}f}'
    def table(head,rows):
        return '\n'.join(['| '+' | '.join(head)+' |','|'+'|'.join(['---']*len(head))+'|']+
                         ['| '+' | '.join(map(str,r))+' |' for r in rows])
    result={}
    measures=[('mean transaction, B','mean_tx_bytes',False,0),('vkey witnesses per transaction','vkeys_per_tx',False,2),
      ('vkey witnesses, share of transaction bytes','vkey_byte_share',True,1),('whole witness set','witness_byte_share',True,1),
      ('of which Plutus scripts','plutus_byte_share',True,1),('of which redeemers','redeemer_byte_share',True,1),
      ('of which datums','datum_byte_share',True,1),('auxiliary data (metadata)','aux_byte_share',True,1),
      ('transactions with a bootstrap witness','bootstrap_tx_share',True,1),
      ('transactions with script witnesses or redeemers','script_tx_share',True,1)]
    rows=[[label]+[n(m,p,pct=pct,d=d) for p in ('recent','all')] for label,m,pct,d in measures]
    rows.insert(2,['bytes per vkey witness','about 102 B','about 102 B'])
    rows.insert(8,['bootstrap witnesses']+[f"{extra[p]['bootstrap_bytes']/extra[p]['size']:.1%}" for p in ('recent','all')])
    result['anatomy']=table(['','recent, epochs 634 to 655','all, epochs 208 to 655'],rows)
    result['distribution']=table(['vkey witnesses','0','1','2','3','4','5','6 or more'],
        [['share of transactions']+[f"{extra['recent']['vkey_'+str(i)]/extra['recent']['txs']:.1%}" for i in range(7)]])
    rows=[]
    ranges=['208 to 235','236 to 250','251 to 289','290 to 364','365 to 506','507 to 655']
    dates=['Jul 2020 to Dec 2020','Dec 2020 to Mar 2021','Mar 2021 to Sep 2021','Sep 2021 to Sep 2022','Sep 2022 to Sep 2024','Sep 2024 to Sep 2026']
    for p,e,date in zip(PERIODS[2:],ranges,dates):
        a=extra[p]; scripts=sum(a[k] for k in ('native_bytes','plutus_bytes','datum_bytes','redeemer_bytes'))/a['size']
        rows.append([p.title(),e,date,f"{a['n']:,}",n('mean_tx_bytes',p,d=0),n('witness_byte_share',p,pct=True),
          n('vkey_byte_share',p,pct=True),f"{a['bootstrap_bytes']/a['size']:.1%}",f'{scripts:.1%}',
          n('vkeys_per_tx',p,d=2),n('script_tx_share',p,pct=True)])
    result['eras']=table(['era','epochs','dates','sampled txs','mean tx B','witness set','vkey','bootstrap','scripts, datums, redeemers','vkey/tx','script txs'],rows)
    result['inflation']=table(['rows','sampled txs','tx bytes, PQ / today','txs over 16 kB','blocks over 90 kB','offered body bytes / capacity, today','same, PQ','tx GB per year today','PQ'],
      [[p,f"{extra[p]['n']:,}",n('growth_factor',p,d=2)+'x',n('tx_over_limit',p,pct=True,d=2),
        n('blocks_over_limit',p,pct=True),n('body_utilization_today',p,d=2),n('body_utilization_pq',p,d=2),
        n('tx_GB_year',p),n('pq_GB_year',p)] for p in PERIODS])
    result['inflation_sweep']=table(['PQ witness','tx bytes, PQ / today','txs over 16 kB','blocks over 90 kB','offered body bytes / capacity'],
      [[f'{s:,} B',n('growth_factor',s=s,d=2)+'x',n('tx_over_limit',s=s,pct=True,d=2),
        n('blocks_over_limit',s=s,pct=True),n('body_utilization_pq',s=s,d=2)] for s in SIZES])
    result['capacity']=table(['period','sampled transactions','signatures per tx','byte capacity kept','body size for same byte-limited count','tx over 16 kB limit'],
      [[p,f"{extra[p]['n']:,}",n('witnesses_per_tx',p,d=2),n('retained_byte_capacity',p,pct=True),
        f"{v('body_for_same_count_B',p)/1000:,.0f} kB",n('tx_over_limit',p,pct=True,d=2)] for p in PERIODS])
    result['classes']=table(['class','share of transactions','mean tx size','signatures per tx','byte capacity kept','tx over 16 kB limit'],
      [[c,n('tx_share',c=c,pct=True),n('mean_tx_bytes',c=c,d=0)+' B',n('witnesses_per_tx',c=c,d=2),
        n('retained_byte_capacity',c=c,pct=True),n('tx_over_limit',c=c,pct=True)] for c in ('plain','native','plutus')])
    result['capacity_sweep']=table(['PQ witness','byte capacity kept','body size for same byte-limited count','tx over 16 kB limit'],
      [[f'{s:,} B',n('retained_byte_capacity',s=s,pct=True),f"{v('body_for_same_count_B',s=s)/1000:,.0f} kB",
        n('tx_over_limit',s=s,pct=True,d=2)] for s in SIZES])
    dates_by_period = dict(zip(PERIODS, ['May 2026 to Sep 2026','Jul 2020 to Sep 2026'] + dates))
    for name in ('inflation', 'capacity'):
        lines = result[name].splitlines()
        for i, line in enumerate(lines):
            cells = [c.strip() for c in line.strip('|').split('|')]
            cells.insert(1, 'dates' if i == 0 else '---' if i == 1 else dates_by_period[cells[0]])
            if i > 1 and cells[0] in ('recent','all'):
                cells[0] += ', epochs 634 to 655' if cells[0] == 'recent' else ', epochs 208 to 655'
            lines[i] = '| ' + ' | '.join(cells) + ' |'
        result[name] = '\n'.join(lines)
    return result

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--estimates',default='out/survey/estimates.csv')
    ap.add_argument('--frame',default='data/survey/sample_blocks.csv')
    ap.add_argument('--txs',default='data/survey/txs.csv')
    ap.add_argument('--out',default='out/survey/report_tables.md')
    args=ap.parse_args()
    result=tables(args.estimates,args.frame,args.txs)
    path=Path(args.out);path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text('\n\n'.join('## '+name+'\n\n'+body for name,body in result.items())+'\n')
    print(path)

if __name__=='__main__':main()
