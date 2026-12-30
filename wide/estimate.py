#!/usr/bin/env python3
"""The time of a run of each section on a machine like that of one finished run.

    estimate.py SECTIONS.json OUT [CPUS]

OUT is the output directory of run-section.sh. The CPU time per unit of its
survey and of its pass is multiplied by the units of each section; the wall
time is that divided by CPUS (default: all) and by the share of the CPUs the
run really kept busy. An estimate, no measurement: the units of another
section are larger or smaller, and another list needs more or fewer plans.
"""
import json
import os
import re
import sys


def timed(path):
    t = open(path).read()
    cpu = sum(float(x) for x in re.findall(r'(?:User|System) time \(seconds\): ([\d.]+)', t))
    wall = 0.0
    for part in re.search(r'Elapsed .*: ([\d:.]+)\n', t).group(1).split(':'):
        wall = wall * 60 + float(part)
    return cpu, wall


sections, out = json.load(open(sys.argv[1])), sys.argv[2]
cpus = int(sys.argv[3]) if len(sys.argv) > 3 else os.cpu_count()
units = len(json.load(open(os.path.join(out, 'db-b.json'))))
total = len(json.load(open(os.path.join(out, 'section.json'))))
(a_cpu, a_wall), (b_cpu, b_wall) = timed(os.path.join(out, 'parse.time')), timed(os.path.join(out, 'migrate.time'))
a, b = a_cpu / total, b_cpu / units
busy_a, busy_b = a_cpu / a_wall / cpus, b_cpu / b_wall / cpus
print('per unit: survey %.1f s of CPU, pass %.0f s; CPUs busy: survey %.0f %%, pass %.0f %%, of %d\n' % (
    a, b, 100 * busy_a, 100 * busy_b, cpus))
print('| Section | Units | Survey, minutes | Pass, hours | CPU, hours |\n|---|---|---|---|---|')
for s in sections:
    n = len(s['units'])
    print('| `%s` | %d | %.0f | %.1f | %.0f |' % (
        s['name'], n, n * a / cpus / busy_a / 60, n * b / cpus / busy_b / 3600, n * (a + b) / 3600))
