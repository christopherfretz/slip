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
import re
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

# The names of the steps, from run-times.json where the run wrote it: the steps
# that leave a record, in order.
WORK = ('survey', 'survey, placements', 'survey, with placements', 'plan, placements', 'plan N', 'plain map', 'judgment N')
said = []
if os.path.exists(out + '/rounds/run-times.json'):
    for s in json.load(open(out + '/rounds/run-times.json'))['steps']:
        if re.sub(r' \d+$', ' N', s['name'].split(':')[0]) in WORK:
            said.append((s['name'], s['top_process_mib']))
if len(said) != len(steps):
    said = [('%s.%s' % (s[1], s[2]), None) for s in steps]
steps = [(s[0], name, mib, s[3], s[4]) for s, (name, mib) in zip(steps, said)]

print('| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | '
      'Workers at once | Top process at its end, MiB |')
print('|' + '---|' * 11)
for i, (start, name, mib, run, jobs) in enumerate(steps, 1):
    cpu = collections.Counter()
    for j in jobs:
        cpu[j.get('observer')] += int(j.get('cpu_ns', 0)) / 1e9
    n, total = len(cpu), sum(cpu.values())
    mean = total / n if n else 0
    big = max(cpu.values() or [0])
    print('| %d | %s | %.1f | %.0f | %d | %.0f | %.1f | %.0f | %.1f | %s | %s |' % (
        i, name, (start - first) / 6e10, int(run.get('wall_ns', 0)) / 1e9, n, total, mean, big,
        big / mean if mean else 0, run.get('workers_max'), mib if mib is not None else '-'))

print('\n| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | '
      'Most starts | Worker minutes not completed | Five largest, GiB | Ends |')
print('|' + '---|' * 13)
for i, (start, name, mib, run, jobs) in enumerate(steps, 1):
    tries = collections.Counter(j.get('observer') for j in jobs)
    lost = sum(int(j.get('wall_ns', 0)) for j in jobs if not ok(j)) / 6e10
    large = sorted((int(j.get('peak_rss', 0)) for j in jobs), reverse=True)[:5]
    print('| %d | %s | %s | %s | %.1f | %.1f | %d | %d | %d | %d | %.1f | %s | %s |' % (
        i, name, run.get('cores'), run.get('workers_max'), gib(run.get('memory_budget', 0)),
        gib(run.get('peak_rss_sum', 0)), len(tries), len(jobs), sum(n > 1 for n in tries.values()),
        max(tries.values() or [0]), lost, ', '.join('%.1f' % gib(n) for n in large),
        dict(collections.Counter(str(j.get('end')) for j in jobs))))

for i, (start, name, mib, run, jobs) in enumerate(steps, 1):
    cpu = collections.Counter()
    for j in jobs:
        cpu[unit(j)] += int(j.get('cpu_ns', 0)) / 1e9
    print('\n%d. %s (mean %.1f s, slowest / mean %.1f):' % (
        i, name, sum(cpu.values()) / max(1, len(cpu)), max(cpu.values() or [0]) * len(cpu) / max(1e-9, sum(cpu.values()))))
    for source, seconds in cpu.most_common(top):
        print('   - %.0f s `%s`' % (seconds, source))
