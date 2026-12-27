"""pairs.py SLIP OUT PLAN RESULT : pairs-plan-PLAN.tsv, the insertions of `using namespace ::llvm;` in the map shards of a plan:
the file, how many readers have the claim, and the movers it is written for (its `subjects`)."""
import collections, json, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import cell, scrub
slip, out, plan, res = sys.argv[1:5]; env = dict(os.environ, SLIP_HARNESS='1')
name = {x['key']: x['name'] for x in json.load(open(out + '/summary.json'))['stayer_census']['rows']}
d = f'{out}/maps/map.{plan}'
def one(f):
    s = json.loads(subprocess.check_output([slip, 'dump', f'{d}/{f}'], env=env))['sections']; r = []
    if 'insertions' not in s: return r
    for c in s['insertions']['claims']:
        t = ''.join(str(next(iter(p.values()))) for p in c.get('pieces') or [])
        if 'using namespace' in t and 'llvm' in t: r.append((s['edits']['files'][c['file']]['path'], c['at'], t, tuple(c.get('subjects') or [])))
    return r
with ThreadPoolExecutor(6) as ex: A = list(ex.map(one, sorted(os.listdir(d))))
g = collections.defaultdict(list)
for r in A:
    for p, at, t, subj in r: g[(scrub(p), at, t.strip())].append(subj)
with open(f'{res}/pairs-plan-{plan}.tsv', 'w') as w:
    w.write('file\toffset\ttext inserted\treaders with the claim\tmovers it is written for\tthe movers\n')
    for (p, at, t), v in sorted(g.items()):
        u = sorted({name.get(k, k[:12]) for s in v for k in s}); w.write('\t'.join([cell(p), str(at), cell(t), str(len(v)), str(len(u)), cell('; '.join(u[:8]) + (' ...' if len(u) > 8 else ''))]) + '\n')
print(len(g), 'insertions in', len({k[0] for k in g}), 'files')
