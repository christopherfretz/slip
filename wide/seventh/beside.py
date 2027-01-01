#!/usr/bin/env python3
"""beside.py STEPS.md SIXTH_STEPS.md OUT: the steps of this pass beside the sixth's (both tables are rerun/steps.py's), and the
workers and memory over the judgment in windows of two minutes, from OUT/samples.tsv. The n-th step of a name is put beside the n-th."""
import collections
import re
import sys


def table(p):
    rows, n = [], collections.Counter()
    for line in open(p):
        c = [x.strip() for x in line.split('|')[1:-1]]
        if len(c) >= 8 and re.fullmatch(r'[\d.]+', c[1]) and re.fullmatch(r'[\d.,]+', c[2]):
            k = re.sub(r' \(\*\*.*', '', c[0])
            n[k] += 1
            rows.append(((k, n[k]), c))
        elif rows and not c:
            break
    return rows


mine, old = table(sys.argv[1]), dict(table(sys.argv[2]))
print('| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Sixth: from minute | Sixth: wall, s | Sixth: CPU s a unit | Wall / sixth |')
print('|---' * 10 + '|')
for k, c in mine:
    o = old.pop(k, None)
    w = lambda x: float(x[2].replace(',', ''))  # noqa: E731
    print('| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |' % (
        c[0], c[1], c[2], c[4], c[6], c[7], *((o[1], o[2], o[4], '%.2f' % (w(c) / w(o)) if w(o) else '-') if o else ('-',) * 4)))
for k, o in old.items():
    print('| %s (sixth only) | - | - | - | - | - | %s | %s | %s | - |' % (k[0], o[1], o[2], o[4]))

start = next(float(c[1]) for k, c in mine if k[0] == 'judgment 1') * 60
v = [[int(x) for x in r.split('\t')] for r in open(sys.argv[3] + '/samples.tsv') if r[:1].isdigit()]
win = collections.defaultdict(list)
for r in v:
    if r[0] >= start and r[3]:
        win[int((r[0] - start) // 120)].append(r)
print('\n| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |\n|---|---|---|---|---|')
for k in sorted(win):
    s = win[k]
    print('| %d to %d | %.1f | %d | %.1f | %.1f |' % (2 * k, 2 * k + 2, sum(r[3] for r in s) / len(s), max(r[3] for r in s),
                                                     max(r[5] for r in s) / 1024, max(r[6] for r in s) / 1024))
w = [r[3] for s in win.values() for r in s]
print('\nworkers in the judgment: mean %.1f, most %d; top process %.1f GiB; all processes %.1f GiB (sampled, whole run)' % (
    sum(w) / max(1, len(w)), max(w or [0]), max(r[2] for r in v) / 1024, max(r[6] for r in v) / 1024))
