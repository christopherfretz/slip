#!/usr/bin/env python3
"""left.py STORE SLIP PLAN.json IDS ROUND: the readers in IDS that were judged after the stop: does the image parse, by first error."""
import collections as C
import concurrent.futures as cf
import glob
import json
import os
import re
import subprocess
import sys

store, slip, plan, ids, rnd = sys.argv[1:]
want = open(ids).read().split()
main = {o['id']: json.dumps(o['main']) for o in json.load(open(plan))['sections']['observers']}
d = glob.glob('%s/shards/*/verify.%s' % (store, rnd))[0]


def one(i):
    p = '%s/%s.shard' % (d, i)
    if not os.path.exists(p):
        return i, None, '', None, ''
    s = json.loads(subprocess.run([slip, 'dump', p], capture_output=True, env=dict(os.environ, SLIP_HARNESS='1')).stdout)['sections']
    v = s.get('verdict') or {}
    return i, s['outcome']['status'], s['outcome']['message'], v.get('kind'), v.get('reason', '').split('\n')[0]


with cf.ThreadPoolExecutor(24) as ex:
    rows = list(ex.map(one, want))
print('readers %d; the image: %s; the comparison: %s' % (len(rows), dict(C.Counter(r[1] for r in rows)), dict(C.Counter((r[3], re.sub(r'\(first.*', '', r[4])) for r in rows).most_common(8))))
for i, s, m, k, w in rows:
    if s != 'ok':
        print('* `%s`: %s: %s' % (re.search(r'src/([^"]*)', main[i])[1], s, re.sub(r'\S*/src/', '', m)))
