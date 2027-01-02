#!/usr/bin/env python3
"""added-cost.py OUT: what the added units (wide/see-*.cpp) cost beside clang's own, step by step, from OUT/rounds/run.log: CPU seconds
in all and a unit, and the largest worker. A unit that was started twice counts twice."""
import collections, re, sys
step = collections.OrderedDict()
for l in open(sys.argv[1] + '/rounds/run.log', errors='replace'):
    m = re.search(r'slip: \[([^\]]+)\] \S+ (/\S+): [\d.]+ s, cpu ([\d.]+) s, peak (\d+) MiB, (\w+)', l)
    if m: step.setdefault(m[1], ([], []))['/wide/see-' in m[2]].append((float(m[3]), int(m[4]), m[2].split('/wide/')[-1] if '/wide/see-' in m[2] else m[2].split('/')[-1]))
print('| Step | Clang: units | CPU, min | CPU s a unit | Largest worker, MiB | Added: units | CPU, min | CPU s a unit | Largest worker, MiB |\n' + '|---' * 9 + '|')
tot = [0, 0]
def cell(v): return '%s | %.1f | %.1f | %s' % (f'{len(v):,}', sum(x[0] for x in v) / 60, sum(x[0] for x in v) / max(1, len(v)), f'{max([x[1] for x in v] or [0]):,}')
for k, (a, b) in step.items():
    print(f'| {k} | {cell(a)} | {cell(b)} |'); tot[0] += sum(x[0] for x in a) / 60; tot[1] += sum(x[0] for x in b) / 60
print('| **all** | | **%.0f** | | | | **%.0f** | | |' % tuple(tot))
last = list(step.values())[-1][1]
print('\nThe dearest added units in the last step: ' + ', '.join('`%s` %.0f s, %d MiB' % (n, c, p) for c, p, n in sorted(last, reverse=True)[:5]))
