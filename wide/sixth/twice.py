#!/usr/bin/env python3
"""twice.py OUT SLIP PLAN.json MAIN FILE: one group of the digests of a unit in every stored reading of its source.

MAIN and FILE are ends of paths. Prints the value per round, and the declarations whose own digest is not the same.
"""
import glob
import json
import os
import subprocess
import sys

out, slip, plan, main, file = sys.argv[1:]
o = next(x['id'] for x in json.load(open(plan))['sections']['observers'] if str(x['main']).find(main) >= 0)
seen = {}
for p in sorted(glob.glob('%s/store/shards/*/*/%s.shard' % (out, o))):
    d = json.loads(subprocess.run([slip, 'dump', p], capture_output=True, env=dict(os.environ, SLIP_HARNESS='1')).stdout)['sections']
    if p.split('/')[-2].startswith('verify') or not d.get('digests'):
        continue
    for g in d['digests']['groups']:
        if g['file'].endswith(file):
            names = {u.get('key'): u.get('name') or u.get('qualified') for u in d.get('units') or []}
            seen[p.split('/')[-2], g['class']] = (g['digest'], {u['key']: u['digest'] for u in g['units'] or []}, names)
for (r, c), (d, u, n) in seen.items():
    print('%-28s %-9s %s %d units' % (r, c, d[:16], len(u)))
for c in {c for _, c in seen}:
    v = [x for (r, k), x in seen.items() if k == c and x[1]]
    for k in set().union(*(x[1] for x in v)) if v else ():
        got = {x[1].get(k) for x in v}
        if len(got) > 1:
            print('differs (%s): %s %s: %s' % (c, k[:16], next((x[2].get(k) for x in v if x[2].get(k)), ''), [str(x[1].get(k))[:8] for x in v]))
