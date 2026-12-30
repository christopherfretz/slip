#!/usr/bin/env python3
"""How the steps of the coordinating process grow with the units.

    growth.py OUT...      runs of run.sh, smallest first, each after steps.py

For each function: CPU seconds of the process below it (samples / 50) in each
run, the same for each judgment, and the exponent between the first and
the last run: log of the ratio over log of the ratio of the units.
"""
import collections
import json
import math
import re
import sys

runs = sys.argv[1:]
units, judged, sums = [], [], []
for out in runs:
    rows, names = json.load(open(out + '/stacks.json'))
    units.append(len(json.load(open(out + '/section.json'))))
    judged.append(json.load(open(out + '/summary.json'))['m4.rq.judge.passes'])
    c = collections.Counter()
    for _, _, stack in rows:
        c.update({names[i] for i in stack})
        for a, b in {(names[a], names[b]) for i, a in enumerate(stack) for b in stack[i + 1:]
                     if 'next_units' in names[a] or 'Driver>::project' in names[a] or 'run_with' in names[a]}:
            if re.search(r'Engine>::prepare$|content_id|ProcSampler', b):
                c[a.rsplit('::', 1)[1] + ' > ' + b.rsplit('::', 1)[1]] += 1
    sums.append(c)


def exponent(a, b):
    return '%.2f' % (math.log(b / a) / math.log(units[-1] / units[0])) if a and b else '-'


print('units\t' + '\t'.join(map(str, units)) + '\njudgments\t' + '\t'.join(map(str, judged)))
print('function\t' + '\t'.join('s_%d' % u for u in units) + '\t' + '\t'.join('s_a_judgment_%d' % u for u in units)
      + '\texponent\texponent_a_judgment')
for f, n in sums[-1].most_common():
    if n < 40:
        break
    if not re.search(r'slip_|reduce|kiln_| > ', f):
        continue
    s = [x[f] / 50 for x in sums]
    p = [x / j for x, j in zip(s, judged)]
    print('%s\t%s\t%s\t%s\t%s' % (f, '\t'.join('%.2f' % x for x in s), '\t'.join('%.2f' % x for x in p),
                                   exponent(s[0], s[-1]), exponent(p[0], p[-1])))
