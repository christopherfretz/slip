#!/usr/bin/env python3
"""The time of a run of each section on a machine like that of one run.

    estimate.py SLIP SECTIONS.json OUT [CPUS]

SLIP is the tool's binary; OUT is the output directory of run-section.sh, of a
run that ended or was stopped. Only phases that finished are counted: a phase
that was cut off leaves no record in the store. Printed are the phases, and
for each section the CPU time per unit times the units, divided by CPUS
(default: all):

- "to the first verify": the maps before the plan, the first plan round, and
  the map of the unedited tree;
- "each more plan round": the second plan round costs what the first did.

The range is from the lower to the upper quartile of the units, the middle
figure their mean. Verify is in neither column. An estimate, no measurement:
units of another section are larger or smaller.
"""
import glob
import json
import os
import statistics
import subprocess
import sys

slip, sections, out = sys.argv[1], json.load(open(sys.argv[2])), sys.argv[3]
cpus = int(sys.argv[4]) if len(sys.argv) > 4 else os.cpu_count()
PROBE, PRE = 1 << 62, 1 << 63


def round_of(phase, n):
    """The plan round a phase belongs to; None for the map of the unedited tree."""
    if phase != 'map' or n >= PRE:
        return None
    return (n - PROBE) // 4 if n >= PROBE else n if n < 1 << 32 else 0


once, plan = {}, {}
print('| Phase | Round number | Units | Wall, s | CPU, s | CPU per unit, s | Units per minute | CPUs busy |')
print('|---|---|---|---|---|---|---|---|')
for path in sorted(glob.glob(os.path.join(out, 'store/runs/*/*.run')), key=os.path.getmtime):
    d = json.loads(subprocess.check_output([slip, 'dump', path]))
    d = d.get('sections', d)
    run, jobs = d['run'], d.get('jobs') or []
    n, wall = int(run['round']), int(run['wall_ns']) / 1e9
    cpu = sum(int(j['cpu_ns']) for j in jobs) / 1e9
    print('| %s | %d | %d | %.0f | %.0f | %.1f | %.1f | %.0f %% |' % (
        run['phase'], n, len(jobs), wall, cpu, cpu / len(jobs), 60 * len(jobs) / wall, 100 * cpu / wall / cpus))
    r = round_of(run['phase'], n)
    if run['phase'] == 'verify' or (r or 0) > 1:
        continue
    into = plan if r == 1 else once
    for j in jobs:
        into[j['observer']] = into.get(j['observer'], 0) + int(j['cpu_ns']) / 1e9

if not plan:
    sys.exit('no plan round finished: no estimate')
first = [once.get(o, 0) + plan[o] for o in plan]
more = list(plan.values())


def three(values, units):
    low, _, high = statistics.quantiles(values, n=4)
    return '%.1f (%.1f to %.1f)' % tuple(x * units / cpus / 3600 for x in (statistics.mean(values), low, high))


print('\n| Section | Units | Hours to the first verify | Hours for each more plan round |\n|---|---|---|---|')
for s in sections:
    n = len(s['units'])
    print('| `%s` | %d | %s | %s |' % (s['name'], n, three(first, n), three(more, n)))
