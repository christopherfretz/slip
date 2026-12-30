#!/usr/bin/env python3
"""Table A of one run: every worker phase that the store records, in order.

    phases.py SLIP STORE

One line for each run record of STORE/runs: the phase, its round, the units,
the wall time, the CPU time (user + system of the workers), CPU per unit, the
largest CPU of one unit, the largest worker, the front end's runs per unit
where the record has them (verify), and how the jobs ended.
"""
import collections
import glob
import json
import os
import subprocess
import sys

slip, store = sys.argv[1:3]


def name(phase, r):
    if phase == 'verify':
        return 'edited image, judgment %d' % (r - (1 << 63) + 1 if r >= 1 << 63 else r)
    if r == 0:
        return 'survey (round 0)'
    if r == 1 << 60:
        return 'excluded entries'
    if r == 1 << 61:
        return 'qualified survey'
    if r >= 1 << 63:
        return 'plain map (pre-image)'
    if r >= 1 << 62:
        n = r - (1 << 62)
        return '%s placement %s' % ('survey' if n < 4 else 'plan %d' % (n // 4),
                                    ('discover', 'check', 'rediscover', 'recheck')[n % 4])
    return 'plan map %d' % r


def ns(x):
    return int(x) / 1e9


rows = []
for f in glob.glob(store + '/runs/*/*.run'):
    phase, r, started = os.path.basename(f).split('.')[:3]
    if phase not in ('map', 'verify'):
        continue
    d = json.loads(subprocess.run([slip, 'dump', f], check=True, capture_output=True).stdout)
    run, jobs = d['sections']['run'], d['sections']['jobs']
    cpu = [ns(j['cpu_ns']) for j in jobs]
    wait = sum(ns(j['wall_ns']) for j in jobs) - sum(cpu)
    fe = [int(v['frontend_runs']) for v in d['sections'].get('verify') or [] if v]
    ends = collections.Counter(str(j['end']) for j in jobs)
    rows.append((int(started), name(phase, int(r)), len(jobs), ns(run['wall_ns']), wait, sum(cpu), max(cpu or [0]),
                 max([int(j['peak_rss']) for j in jobs] or [0]) / 2**20, fe, ends))
rows.sort()
print('start_s\tphase\tunits\twall_s\twaiting_s\tcpu_s\tcpu_per_unit\tmax_unit_cpu\tlargest_worker_mib\tfrontend_runs_per_unit\tends')
for t, n, u, wall, wait, cpu, top, rss, fe, ends in rows:
    print('%.0f\t%s\t%d\t%.1f\t%.1f\t%.1f\t%.1f\t%.1f\t%.0f\t%s\t%s' % (
        (t - rows[0][0]) / 1e9, n, u, wall, wait, cpu, cpu / max(u, 1), top, rss,
        '%.1f' % (sum(fe) / len(fe)) if fe else '-', dict(ends)))
print('total\tall\t%d\t%.1f\t%.1f\t%.1f\t%.1f' % (rows[0][2], sum(r[3] for r in rows), sum(r[4] for r in rows),
      sum(r[5] for r in rows), sum(r[5] for r in rows) / rows[0][2]))
