#!/usr/bin/env python3
"""The workers of the judgment: who judged what before what, and the judging peak beside the plain map's.

    workers.py OUT SLIP [READER...]

Reads OUT/who.tsv (who.py), the run records of the store and the plan. READER: the end of a main file's path; for each, and for ten
readers picked at random (seed 7) among the completed ones, the readers that the SAME process judged before it, in order. Without
a READER only the ten. Last: the worker's peak in the judgment divided by the same unit's peak in the plain map.
"""
import collections
import glob
import json
import os
import random
import subprocess
import sys

out, slip, ask = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2]), sys.argv[3:]
env = dict(os.environ, SLIP_HARNESS='1')
dump = lambda p: json.loads(subprocess.run([slip, 'dump', p], check=True, capture_output=True, env=env).stdout)['sections']  # noqa: E731
name = {}
for p in glob.glob(out + '/store/plans/*'):
    for o in dump(p)['observers']:
        name[o['id']] = o['main']['path'].split('/src/')[-1]
runs = []
for p in glob.glob(out + '/store/runs/*/*.run'):
    kind, number, start = os.path.basename(p).split('.')[:3]
    runs.append((int(start), kind, number, dump(p).get('jobs', [])))
runs.sort(key=lambda r: r[0])
judge = [r for r in runs if r[1].startswith('verify')][-1]
rows = [x.rstrip('\n').split('\t') for x in open(out + '/who.tsv') if x[:1].isdigit()]
rows = [r for r in rows if r[3].split('/')[-1].startswith('verify.') and float(r[0]) * 1e9 >= judge[0]]
lost = sum(x.startswith('#') for x in open(out + '/who.tsv'))
began, seq = judge[0] / 1e9, collections.defaultdict(list)
for t, pid, tok, step, reader in rows:
    seq[pid, tok].append((float(t), reader))
at = {r: (w, i) for w, v in seq.items() for i, (_, r) in enumerate(v)}
jobs = collections.defaultdict(list)
for j in judge[3]:
    jobs[j['observer']].append(j)
short = lambda r: name.get(r, r).replace('clang/', '', 1)  # noqa: E731
print('## The worker processes of the judgment\n')
print('results seen %d, of %d readers; processes %d; event losses %d' % (len(rows), len(name), len(seq), lost))
n = sorted(len(v) for v in seq.values())
print('results a process, smallest %d, median %d, largest %d' % (n[0], n[len(n) // 2], n[-1]) if n else 'none')
print('starts that were not the first: %d\n' % sum(len(v) - 1 for v in jobs.values()))


def tell(r):
    w, i = at.get(r, (None, None))
    print('\n* `%s`' % short(r))
    for j in jobs[r]:
        print('  * start %s: end %s, began at minute %.1f of the judgment, %.0f s, peak %.2f GiB' % (
            j['attempt'], j['end'], int(j['queued_ns']) / 6e10, int(j['wall_ns']) / 1e9, int(j['peak_rss']) / 2**30))
    if w is None:
        print('  * no result of it was seen')
        return
    print('  * process %s, its result number %d, at minute %.1f; before it: %s' % (
        w[0], i + 1, (seq[w][i][0] - began) / 60, ', '.join('`%s`' % short(x) for _, x in seq[w][:i]) or 'nothing'))


if ask:
    print('## The readers that were asked for')
    for a in ask:
        for r in sorted(x for x in name if name[x].endswith(a)):
            tell(r)
print('\n## Ten readers with a result, at random')
for r in random.Random(7).sample(sorted(at), min(10, len(at))):
    tell(r)

plain = None
said = [s['name'] for s in json.load(open(out + '/rounds/run-times.json'))['steps']] if os.path.exists(out + '/rounds/run-times.json') else []
maps = [r for r in runs if r[1].startswith('map') and r[0] < judge[0]]
peak = lambda js: {j['observer']: max(int(j['peak_rss']), 0) for j in js if int(j['peak_rss'])}  # noqa: E731
jp = collections.defaultdict(int)
for j in judge[3]:
    if str(j['end']).lower().startswith('complet'):
        jp[j['observer']] = max(jp[j['observer']], int(j['peak_rss']))
# The plain map is the record that the estimate of a judging start was made from: 3.5 times its peak.
best = collections.Counter()
for k, r in enumerate(maps):
    p = peak(r[3])
    for j in judge[3]:
        if p.get(j['observer']) and abs(int(j['estimate']) / p[j['observer']] - 3.5) < 0.01:
            best[k] += 1
print('\n## Peak of the judging worker over the peak of the same unit in the plain map\n')
if not best:
    print('no map record gives the estimate: steps %s' % [(r[1], r[2], len(r[3])) for r in runs])
    sys.exit()
k, hits = best.most_common(1)[0]
pm = peak(maps[k][3])
q = sorted((jp[r] / pm[r], r) for r in jp if pm.get(r) and jp[r])
pick = lambda f: q[min(len(q) - 1, int(f * len(q)))][0]  # noqa: E731
print('the map: record %s.%s, number %d of the maps (the estimate of %d of %d starts is 3.5 times its peak)' % (
    maps[k][1], maps[k][2], k + 1, hits, len(judge[3])))
print('units %d; median %.2f, 90th percentile %.2f, 99th %.2f, largest %.2f\n' % (len(q), pick(.5), pick(.9), pick(.99), q[-1][0]))
print('| Unit | Ratio | Judgment, GiB | Plain map, GiB |\n|---|---|---|---|')
for f, r in q[:-6:-1]:
    print('| `%s` | %.2f | %.2f | %.2f |' % (short(r), f, jp[r] / 2**30, pm[r] / 2**30))
