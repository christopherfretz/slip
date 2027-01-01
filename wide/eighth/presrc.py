#!/usr/bin/env python3
"""presrc.py OUT_A OUT_B SLIP ROOT [PHASE]: for the units that two runs share, the digests in the shards of a phase: the survey's of the
unchanged source (map.0, the default), or a judgment's of the moved text (verify.9223372036854775808 is the first; a unit that
does not parse has none): the unit's own (it has the path of the front end's own headers in it) and that of each group (class, file), with that path taken out. Prints every group that differs."""
import concurrent.futures as cf, glob, json, os, re, subprocess, sys
a, b, slip, root = sys.argv[1:5]; phase = (sys.argv[5:] or ['map.0'])[0]
env = dict(os.environ, SLIP_HARNESS='1')
def dump(p): return json.loads(subprocess.run([slip, 'dump', p], capture_output=True, env=env, check=True).stdout)
def observers(d):
    if isinstance(d, dict):
        if 'observers' in d: return d['observers']
        for v in d.values():
            r = observers(v)
            if r: return r
def mains(out):
    m = {}
    for p in glob.glob(out + '/store/plans/*.plan'):
        for o in observers(dump(p)) or []: m[o['id']] = o['main']['path'] if isinstance(o['main'], dict) else o['main']
    return m
def one(p):
    g = dump(p)['sections'].get('digests') or {'tu': None, 'groups': []}
    return os.path.basename(p)[:-6], g['tu'], {(x['class'], re.sub(r'.*/kiln/resource/', 'kiln/resource/', x['file'])): (x['digest'], x['count']) for x in g['groups']}
if __name__ == '__main__':
    got = []
    for out in (a, b):
        m = mains(out); got.append((m, {os.path.basename(p)[:-6]: p for p in glob.glob(out + f'/store/shards/*/{phase}/*.shard')}))
    common = set(got[0][1]) & set(got[1][1]); print('units', len(got[0][1]), len(got[1][1]), 'in both', len(common))
    with cf.ProcessPoolExecutor(12) as pool:
        x = {r[0]: r for r in pool.map(one, [got[0][1][k] for k in sorted(common)], chunksize=2)}
        y = {r[0]: r for r in pool.map(one, [got[1][1][k] for k in sorted(common)], chunksize=2)}
    groups = same = 0; bad = {}
    for k in common:
        for g in set(x[k][2]) | set(y[k][2]):
            groups += 1
            u, v = x[k][2].get(g), y[k][2].get(g)
            if u == v: same += 1
            else: bad.setdefault(k, []).append((g, u, v))
    print('units with digests', sum(bool(x[k][2]) for k in common), sum(bool(y[k][2]) for k in common))
    print('unit digest equal', sum(x[k][1] == y[k][1] for k in common), 'of', len(common), '; groups equal', same, 'of', groups)
    for k, l in sorted(bad.items(), key=lambda t: got[0][0].get(t[0], '')):
        print(got[0][0].get(k, k).replace(root + '/src/clang/', ''), len(l))
        for (c, f), u, v in sorted(l)[:6]: print('   ', c, f.replace(root + '/', ''), u and (u[0][:12], u[1]), v and (v[0][:12], v[1]))
