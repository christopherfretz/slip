"""lookups.py SLIP OUT J N : the N largest places of `changed` rows at judgment J: which unit fields differ, and which functions
joined or left the lookup set (the names from `slip units`, one reader each)."""
import collections, json, os, re, subprocess, sys
sys.path.insert(0, os.environ['TOOLS'])
from common import scrub
from shards import FIRST, state
from concurrent.futures import ThreadPoolExecutor
slip, out, j, n = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]); r = j - 1 + FIRST
env = dict(os.environ, SLIP_HARNESS='1'); plan = [f[:-5] for f in os.listdir(out + '/store/plans') if f.endswith('.plan')][0]
mains = json.load(open(out + '/mains.json')); g = collections.defaultdict(lambda: collections.defaultdict(set))
for l in open(f'{out}/dump/verify.{r}.jsonl'):
    s = json.loads(l)
    if state(s) not in ('rejected', 'unverified'): continue
    o = s['header']['observer'] if 'header' in s else s['shard'].split('.')[0]
    for x in (s.get('verdict') or {}).get('findings') or []:
        if x['kind'] != 'changed': continue
        w = x.get('where') or {}; w = w.get('post') or w.get('pre') or {}
        if w.get('node') != 'DeclRefExpr': continue
        g[f"{scrub(w.get('file') or x['file'])}:{w['line']}"][x['key']].add(o)
top = sorted(g.items(), key=lambda kv: -len(set().union(*kv[1].values())))[:n]
def run(*a): return subprocess.run([slip, 'units', '--plan', plan, '--store', out + '/store', *a], env=env, capture_output=True, text=True).stdout
def one(kv):
    place, keys = kv; key, obs = max(keys.items(), key=lambda t: len(t[1])); o = sorted(obs)[0]
    P = {'pre': [], 'post': []}
    for l in run('--fields', '--diff', key, '--round', str(r), '--observer', o).splitlines():
        f = l.split('\t')
        if f[0] in P and len(f) > 6: P[f[0]].append((f[4], f[6]))
    c = {k: collections.Counter(b[2:18] for t, b in v if t == 'raw' and len(b) == 66 and b[:2] == '01') for k, v in P.items()}
    rest = lambda v: [x for x in v if x[0] not in ('raw', 'count')]
    return place, len(set().union(*keys.values())), o, c['post'] - c['pre'], c['pre'] - c['post'], rest(P['pre']) == rest(P['post'])
with ThreadPoolExecutor(6) as ex: R = list(ex.map(one, top))
names = {}
for o in {x[2] for x in R}:
    for l in run('--observer', o).splitlines() or run('--only', scrub(mains[o]).split('src/', 1)[1]).splitlines():
        m = re.match(r'([0-9a-f]{16}) \S+ \S+ \S+ (.*)', l)
        if m: names[m[1]] = m[2]
print('judgment\treaders\tplace\tfunctions that joined the lookup set\tof them of `clang`\tfunctions that left\tother fields the same\tone that joined')
for place, k, o, add, sub, same in R:
    nm = [names.get(a, '?') for a in add]
    print(j, k, place, sum(add.values()), sum('clang::' in x for x in nm), sum(sub.values()), 'yes' if same else 'no', (sorted(nm, key=lambda x: ('template' in x, x)) or ['-'])[0][:150], sep='\t')
