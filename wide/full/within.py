#!/usr/bin/env python3
"""One stretch of steps.py in slices: memory of the top process beside what it was doing.

    within.py OUT FROM TO SLICE     seconds from the run's start; needs OUT/stacks.json (steps.py)
"""
import collections
import json
import re
import sys

out, a, b, step = sys.argv[1], *map(float, sys.argv[2:5])
watch = [[float(x) for x in l.split('\t')] for l in open(out + '/coordinator.tsv').read().split('\n')[1:] if l]
rows, names = json.load(open(out + '/stacks.json'))
start = watch[0][0]
wanted = re.compile(r'^slip_(cli|reduce)::(?!commands|migrate_run::main)')
print('second\trss_mib\tread_mib\twritten_mib\toutermost named functions, share of the slice')
t = a
while t < b:
    w = [x for x in watch if t <= x[0] - start < t + step]
    seen, n = collections.Counter(), 0
    for r in rows:
        if t <= r[0] - start < t + step:
            n += 1
            f = [names[i] for i in r[2] if wanted.match(names[i])]
            seen[' > '.join(f[:2]) or 'other'] += 1
    if w:
        print('%.0f\t%d\t%.0f\t%.0f\t%s' % (t - a, w[-1][5], w[-1][7] - w[0][7], w[-1][8] - w[0][8],
              '; '.join('%s %.0f%%' % (k.replace('slip_cli::migrate_run::', ''), 100 * v / n) for k, v in seen.most_common(2))))
    t += step
