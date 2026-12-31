#!/usr/bin/env python3
"""Tables of one run from the tool's own records of its finished steps.

    records.py SLIP OUT [N]     N: how many of the slowest units (default 10)

Three tables, one row for each file of OUT/store/runs, in order of start:
time and CPU; admission by memory (the fields of `runs.py` in
onboarding/after-first-verify.md, section 7); the N slowest units of each
step. Sources are printed below the source folder. Needs no other file.
"""
import collections
import glob
import json
import os
import subprocess
import sys

slip, out = sys.argv[1:3]
top = int(sys.argv[3]) if len(sys.argv) > 3 else 10
env = dict(os.environ, SLIP_HARNESS='1')


def dump(path):
    p = subprocess.run([slip, 'dump', path], check=True, capture_output=True, env=env)
    return json.loads(p.stdout)['sections']


names = {}
for path in glob.glob(out + '/store/plans/*'):
    for o in dump(path)['observers']:
        names[o['id']] = o['main']['path'].split('/src/')[-1].split('/build/')[-1]
gib = lambda n: int(n) / 2**30  # noqa: E731
steps = []
for path in glob.glob(out + '/store/runs/*/*.run'):
    kind, number, start = os.path.basename(path).split('.')[:3]
    s = dump(path)
    steps.append((int(start), kind, number, s.get('run', {}), s.get('jobs', [])))
steps.sort(key=lambda s: s[0])
first = steps[0][0] if steps else 0
unit = lambda j: names.get(j.get('observer'), str(j.get('observer')))  # noqa: E731
ok = lambda j: str(j.get('end')).lower().startswith('complet')  # noqa: E731

print('| # | Record | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean |')
print('|---|---|---|---|---|---|---|---|---|')
for i, (start, kind, number, run, jobs) in enumerate(steps, 1):
    cpu = collections.Counter()
    for j in jobs:
        cpu[j.get('observer')] += int(j.get('cpu_ns', 0)) / 1e9
    n, total = len(cpu), sum(cpu.values())
    mean = total / n if n else 0
    big = max(cpu.values() or [0])
    print('| %d | %s.%s | %.1f | %.0f | %d | %.0f | %.1f | %.0f | %.1f |' % (
        i, kind, number, (start - first) / 6e10, int(run.get('wall_ns', 0)) / 1e9, n, total, mean, big,
        big / mean if mean else 0))

print('\n| # | Record | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | '
      'Most starts | Worker minutes not completed | Five largest, GiB | Ends |')
print('|' + '---|' * 13)
for i, (start, kind, number, run, jobs) in enumerate(steps, 1):
    tries = collections.Counter(j.get('observer') for j in jobs)
    lost = sum(int(j.get('wall_ns', 0)) for j in jobs if not ok(j)) / 6e10
    large = sorted((int(j.get('peak_rss', 0)) for j in jobs), reverse=True)[:5]
    print('| %d | %s.%s | %s | %s | %.1f | %.1f | %d | %d | %d | %d | %.1f | %s | %s |' % (
        i, kind, number, run.get('cores'), run.get('workers_max'), gib(run.get('memory_budget', 0)),
        gib(run.get('peak_rss_sum', 0)), len(tries), len(jobs), sum(n > 1 for n in tries.values()),
        max(tries.values() or [0]), lost, ', '.join('%.1f' % gib(n) for n in large),
        dict(collections.Counter(str(j.get('end')) for j in jobs))))

for i, (start, kind, number, run, jobs) in enumerate(steps, 1):
    cpu = collections.Counter()
    for j in jobs:
        cpu[unit(j)] += int(j.get('cpu_ns', 0)) / 1e9
    print('\n%d. %s.%s:' % (i, kind, number))
    for name, seconds in cpu.most_common(top):
        print('   - %.0f s `%s`' % (seconds, name))
