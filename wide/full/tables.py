#!/usr/bin/env python3
"""The tables of one run of run.sh, whether it ended or was cut.

    tables.py SLIP OUT

1. By phase, in order: units, wall, CPU per unit, units per minute (all, and
   while at least nine tenths of the most workers ran), workers at once, the largest worker and
   the largest sum (samples.tsv), the top process's memory at its end and its
   CPU, how the jobs ended. A phase that was cut has no record: its units are
   counted from its shards, its CPU per unit is not known. Units and CPU are those
   of the completed jobs only.
2. Every stretch in which no worker phase runs: between which phases, wall and
   CPU of the top process, its memory at the end and its highest within.
"""
import bisect
import collections
import glob
import json
import os
import subprocess
import sys

slip, out = sys.argv[1:3]


def name(phase, r):
    if phase == 'verify':
        return 'judgment %d' % (r - (1 << 63) + 1 if r >= 1 << 63 else r)
    if r == 0:
        return 'survey'
    if r == 1 << 60:
        return 'excluded entries'
    if r == 1 << 61:
        return 'qualified survey'
    if r >= 1 << 63:
        return 'plain map'
    if r >= 1 << 62:
        n = r - (1 << 62)
        return '%s: %s' % ('survey placements' if n < 4 else 'plan %d placements' % (n // 4),
                           ('discover', 'check', 'rediscover', 'recheck')[n % 4])
    return 'plan step %d' % r


def table(path):
    lines = open(path).read().rstrip('\n').split('\n')
    return [x.split('\t') for x in lines[1:]]


top = [[float(x) for x in r] for r in table(out + '/coordinator.tsv')]
times = [r[0] for r in top]
samples = [[float(r[0])] + [int(x) for x in r[2:]] for r in table(out + '/samples.tsv')]
start = times[0]


def at(t, column):
    i = bisect.bisect(times, t)
    if i == 0 or i == len(times):
        return top[min(i, len(times) - 1)][column]
    a, b = top[i - 1], top[i]
    return a[column] + (b[column] - a[column]) * (t - a[0]) / (b[0] - a[0])


def cpu(a, b):
    return at(b, 1) + at(b, 2) - at(a, 1) - at(a, 2)


phases, seen = [], set()
for f in glob.glob(out + '/store/runs/*/*.run'):
    phase, r, begun = os.path.basename(f).split('.')[:3]
    d = json.loads(subprocess.run([slip, 'dump', f], check=True, capture_output=True).stdout)['sections']
    jobs, begun = d.get('jobs', []), int(begun) / 1e9
    seen.add((phase, r))
    whole = [j for j in jobs if j['end'] == 'completed']
    phases.append((begun, begun + int(d['run']['wall_ns']) / 1e9, name(phase, int(r)), len(whole),
                   sum(int(j['cpu_ns']) for j in whole) / 1e9,
                   dict(collections.Counter(str(j['end']) for j in jobs))))
phases.sort()
last = max([p[1] for p in phases] or [start])
tail = [r[0] for r in top if r[0] > last + 2 and r[9] > 0]
if len(tail) > 5:
    done = [(e.stat().st_mtime) for d in glob.glob(out + '/store/shards/*/*') for e in os.scandir(d)
            if e.name.endswith('.shard') and e.stat().st_mtime > last + 1]
    names = {tuple(os.path.basename(d).split('.')[:2]) for d in glob.glob(out + '/store/shards/*/*')} - seen
    phases.append((tail[0], tail[-1], ', '.join(name(p, int(r)) for p, r in names) + ' (cut)', len(done), None, {}))

print('phase\tunits\tfrom_min\twall_s\tcpu_s_a_unit\tunits_a_min\tworkers\tlargest_worker_mib\tworkers_sum_gib\t'
      'container_gib\ttop_mib_at_end\ttop_cpu_s\tfull_width_s\tends')
for a, b, n, units, used, ends in phases:
    s = [x for x in samples if a <= x[0] <= b] or [[a] + [0] * 7]
    most = max(x[2] for x in s)
    full = 5 * sum(x[2] >= .9 * most for x in s)
    print('%s\t%d\t%.1f\t%.0f\t%s\t%.1f\t%d\t%d\t%.1f\t%.1f\t%d\t%.1f\t%d\t%s' % (
        n, units, (a - start) / 60, b - a, '-' if used is None else '%.1f' % (used / max(units, 1)),
        60 * units / max(b - a, 1), most, max(x[5] for x in s), max(x[6] - x[1] for x in s) / 1024,
        max(x[7] for x in s) / 1024, at(b, 5), cpu(a, b), full, ends))

print('\nafter\tbefore\talone_s\tcpu_s\ttop_mib_at_end\ttop_mib_highest')
total, end, before = 0, start, 'start'
for a, b, n, *_ in phases + [(times[-1], times[-1], 'end', 0)]:
    if a > end:
        total += a - end
        inside = [r[5] for r in top if end <= r[0] <= a] or [at(a, 5)]
        print('%s\t%s\t%.1f\t%.1f\t%d\t%d' % (before, n, a - end, cpu(end, a), at(a, 5), max(inside)))
    end, before = max(end, b), n
print('all\t\t%.1f\nrun %.1f min; top process: peak %d MiB, CPU %.0f s, of it main thread %.0f s; container peak %.1f GiB' % (
    total, (times[-1] - start) / 60, max(r[6] for r in top), top[-1][1] + top[-1][2], top[-1][3],
    max(x[7] for x in samples) / 1024))
