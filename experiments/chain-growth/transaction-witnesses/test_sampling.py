"""Regression checks for inclusion probabilities, weighting and completeness."""
import csv
import itertools
import json
import math
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import sample_blocks as sample
import fetch_tx_cbor as fetch
import survey
import witness_anatomy as anatomy


class SamplingTests(unittest.TestCase):
    def test_overlap_never_changes_selection(self):
        plan=sample.draw_heights(100,107,40,10,1,208)
        rows=[{**r,'hash':str(r['block_height']),'block_size':4,'tx_count':0} for r in plan]
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'blocks.csv'
            with p.open('w',newline='') as f:
                w=csv.DictWriter(f,fieldnames=sample.FIELDS);w.writeheader();w.writerows(rows)
            wanted={r['block_height'] for r in rows}
            self.assertEqual(sample.load_listings([p],wanted),sample.load_listings([p,p],wanted))

    def test_conflicting_identity_is_not_deduplicated(self):
        rows={}
        r=dict(hash='a',block_height=1,epoch_no=1,block_size=4,tx_count=0)
        sample.merge_row(rows,r)
        with self.assertRaises(ValueError):sample.merge_row(rows,{**r,'hash':'b'})

    def test_boundaries_and_unequal_stratum_sizes(self):
        sampled={r['block_height'] for seed in range(200)
                 for r in sample.draw_heights(1,107,40,10,seed,208)}
        self.assertEqual(sampled,set(range(1,108)))
        rows=sample.draw_heights(1,107,40,10,1,208)
        self.assertEqual(sum(r['population']/r['sample_n'] for r in rows),107)

    def test_exact_design_unbiased_and_variance_correct(self):
        # Enumerate all six SRS draws of two blocks from four.
        truth=[1,2,5,8]; estimates=[]; variances=[]
        for pair in itertools.combinations(range(4),2):
            rows=[dict(hash=str(i),population=4,sample_n=2) for i in pair]
            result=survey.estimate({(1,0):rows},{str(i):truth[i] for i in pair})
            estimates.append(result['estimate']);variances.append(result['se']**2)
        mean=sum(estimates)/len(estimates)
        self.assertEqual(mean,sum(truth))
        self.assertAlmostEqual(sum((x-mean)**2 for x in estimates)/len(estimates),
                               sum(variances)/len(variances))

    def test_transaction_correlation_is_kept_within_blocks(self):
        rows=[dict(hash='a',population=10,sample_n=2),dict(hash='b',population=10,sample_n=2)]
        # 100 transactions in each block, but radically different block means.
        result=survey.estimate({(1,0):rows},dict(a=100,b=10000),dict(a=100,b=100))
        self.assertAlmostEqual(result['estimate'],50.5)
        self.assertGreater(result['se'],40)

    def test_missing_block_fails_measurement_check(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)
            (p/'frame.csv').write_text('hash,block_size,tx_count\na,100,1\nb,100,1\n')
            (p/'txs.csv').write_text('tx_hash,block_hash,size\nt,a,100\n')
            self.assertEqual(anatomy.block_check(p/'txs.csv',p/'frame.csv')['incomplete'],1)

    def test_partial_epoch_is_not_committed(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d);frame=p/'frame.csv';out=p/'raw'
            frame.write_text('hash,epoch_no,block_height,tx_count\na,1,2,1\n')
            argv=['fetch','--frame',str(frame),'--out',str(out),'--workers','1']
            with patch('sys.argv',argv),patch.object(fetch,'fetch_batch',return_value=[]):
                with self.assertRaises(ValueError):fetch.main()
            self.assertFalse((out/'epoch_1.jsonl').exists())
            row=dict(block_hash='a',epoch_no=1,block_height=2,tx_hash='t',cbor='80')
            with patch('sys.argv',argv),patch.object(fetch,'fetch_batch',return_value=[row]) as call:
                fetch.main();self.assertEqual(call.call_count,1)
            with patch('sys.argv',argv),patch.object(fetch,'fetch_batch') as call:
                fetch.main();call.assert_not_called()
            self.assertEqual(len((out/'epoch_1.jsonl').read_text().splitlines()),1)

    def test_parallel_parser_is_deterministic_and_fail_closed(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d); raw=p/'raw';raw.mkdir()
            for epoch in (208,209):
                r=dict(tx_hash=f't{epoch}',block_hash=f'b{epoch}',block_height=epoch,
                       epoch_no=epoch,cbor='83a0a0f6')
                (raw/f'epoch_{epoch}.jsonl').write_text(json.dumps(r)+'\n')
            one=p/'one.csv';two=p/'two.csv'
            anatomy.parse_all(raw,one,1);anatomy.parse_all(raw,two,2)
            self.assertEqual(one.read_bytes(),two.read_bytes())
            saved=two.read_bytes()
            r['cbor']='00'
            (raw/'epoch_209.jsonl').write_text(json.dumps(r)+'\n')
            with self.assertRaises(ValueError):anatomy.parse_all(raw,two,2)
            self.assertEqual(two.read_bytes(),saved)

    def test_empty_blocks_and_invalid_responses(self):
        b=dict(hash='a',epoch_no=1,block_height=2,tx_count=1)
        r=dict(block_hash='a',epoch_no=1,block_height=2,tx_hash='t',cbor='80')
        fetch.validate_rows([{**b,'tx_count':0}],[])
        for rows in ([],[r,r],[{**r,'cbor':None}],[{**r,'epoch_no':2}]):
            with self.assertRaises(ValueError):fetch.validate_rows([b],rows)


if __name__=='__main__':unittest.main()
