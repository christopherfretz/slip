#!/usr/bin/env python3
"""Where a run is: units done per worker phase, from the shards' time stamps.

    progress.py OUT

One line per round of the store: shards, first and last (UTC), units per
minute over all of it and over its last five minutes. A round written again
(`rediscover`) has its own number. Then the last two samples.
"""
import glob
import os
import sys
import time

out, now = sys.argv[1], time.time()
rows = []
for d in glob.glob(out + '/store/shards/*/*'):
    t = sorted(e.stat().st_mtime for e in os.scandir(d) if e.name.endswith('.shard'))
    if t:
        rows.append((t[0], t[-1], len(t), os.path.basename(d), sum(x > t[-1] - 300 for x in t)))
start = float(open(out + '/coordinator.tsv').read().split('\n')[1].split('\t')[0])


def name(d):
    phase, r = d.split('.')[:2]
    r = int(r)
    if r >= 1 << 63:
        return phase + ' plain'
    if r >= 1 << 62:
        n = r - (1 << 62)
        return '%s placement %d %s' % (phase, n // 4, ('discover', 'check', 'rediscover', 'recheck')[n % 4])
    return phase + (' qualified' if r == 1 << 61 else ' %d' % r)


for a, b, n, d, last in sorted(rows):
    print('%-32s %5d units  minute %6.1f to %6.1f  %6.1f a minute, last five minutes %6.1f' % (
        name(d), n, (a - start) / 60, (b - start) / 60, 60 * n / max(b - a, 1), last / min(5, max((b - a) / 60, .1))))
print('now: minute %.1f' % ((now - start) / 60))
print('\n'.join(open(out + '/samples.tsv').read().rstrip().split('\n')[-2:]))
