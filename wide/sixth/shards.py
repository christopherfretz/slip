#!/usr/bin/env python3
"""shards.py OUT SLIP WORKERS ROWS.json: what the stored verdict of each reader says, for a judgment without a list.

One record per reader of the plan: its main file, the worker's outcome, the verdict of the comparison with its findings by kind (three of each),
the outcome digest's figures with its rows, and the errors of an image that does not parse. Reads only the store.
"""
import concurrent.futures as cf
import glob
import json
import os
import subprocess
import sys

out, slip, workers, to = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
env = dict(os.environ, SLIP_HARNESS='1')


def dump(p):
    return json.loads(subprocess.run([slip, 'dump', p], capture_output=True, env=env, check=True).stdout)


def observers(d):
    if isinstance(d, dict):
        if 'observers' in d:
            return d['observers']
        for v in d.values():
            r = observers(v)
            if r:
                return r
    return None


def one(p):
    s = dump(p)['sections']
    v, kinds, some = s.get('verdict'), {}, []
    if v:
        for x in v.pop('findings', []):
            k = x.get('kind')
            kinds[k] = kinds.get(k, 0) + 1
            if kinds[k] <= 3:
                some.append(x)
        v.update(finding_kinds=kinds, some_findings=some)
        v.pop('used', None)
    return dict(observer=s['header']['observer'], outcome=s['outcome'], verdict=v, digest=s.get('outcome_digest'),
                bytes=os.path.getsize(p))


if __name__ == '__main__':
    plan = observers(dump(glob.glob(out + '/store/plans/*.plan')[0]))
    main = {o['id']: o['main']['path'] if isinstance(o['main'], dict) else o['main'] for o in plan}
    files = sorted(glob.glob(out + '/store/shards/*/verify.9223372036854775808/*.shard'))
    with cf.ProcessPoolExecutor(workers) as pool:
        rows = list(pool.map(one, files, chunksize=4))
    for r in rows:
        r['main'] = main[r['observer']]
    json.dump(dict(readers=len(main), none=sorted(v for k, v in main.items() if k not in {r['observer'] for r in rows}), rows=rows), open(to, 'w'))
    print('readers %d, with a stored verdict %d' % (len(main), len(rows)))
