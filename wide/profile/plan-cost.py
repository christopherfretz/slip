#!/usr/bin/env python3
"""One line per unit: its CPU in the first map and in the first plan step, with
the plan's counters that could carry the time.

    plan-cost.py SLIP STORE SECTION.json [--all-counters SUBSTRING]
"""
import glob
import json
import os
import subprocess
import sys

slip, store, section = sys.argv[1:4]
show = sys.argv[5] if len(sys.argv) > 5 else None
NAMES = ('m4.rq.sites', 'm4.rq.refused.spell_rejected', 'm4.w1.wraps')


def dump(f):
    return json.loads(subprocess.run([slip, 'dump', f], check=True, capture_output=True).stdout)['sections']


def jobs(pattern):
    f = sorted(glob.glob(store + '/runs/*/' + pattern))
    return {j['observer']: j for j in dump(f[0])['jobs']} if f else {}


def walk(x):
    if isinstance(x, dict):
        if isinstance(x.get('name'), str) and 'value' in x:
            yield x['name'], int(x['value'])
        for v in x.values():
            yield from walk(v)
    elif isinstance(x, list):
        for v in x:
            yield from walk(v)


first, plan, discover = jobs('map.0.*.run'), jobs('map.1.*.run'), jobs('map.%d.*.run' % ((1 << 62) + 4))
rows = []
for o, j in plan.items():
    shard = dump(glob.glob('%s/shards/*/map.1/%s*' % (store, o))[0])
    counters = {}
    for k, v in walk(shard):
        counters[k] = counters.get(k, 0) + v
    source = shard.get('observer', {}).get('main') or o[:10]
    s = json.dumps(shard)
    for e in json.load(open(section)):
        if json.dumps(os.path.normpath(os.path.join(e['directory'], e['file'])))[1:-1] in s:
            source = os.path.basename(e['file'])
            break
    cpu = [int(x[o]['cpu_ns']) / 1e9 if o in x else 0 for x in (first, discover, plan)]
    rows.append((cpu, source, counters))
print('unit\tfirst_map_s\tplan_discover_s\tplan_step_s\tratio\t' + '\t'.join(NAMES))
for (a, d, b), source, c in sorted(rows, key=lambda r: -r[0][2]):
    print('%s\t%.1f\t%.1f\t%.1f\t%.2f\t%s' % (source, a, d, b, b / max(a, .01), '\t'.join(str(c.get(n, 0)) for n in NAMES)))
    if show:
        print('    ' + ' '.join('%s=%d' % x for x in sorted(c.items()) if show in x[0] and x[1]))
