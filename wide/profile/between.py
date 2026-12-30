#!/usr/bin/env python3
"""The wall time between the worker phases of one run: the coordinating
process then works alone.

    between.py SLIP STORE [MIGRATE.time]

One line per gap: the phase before it, the phase after it, seconds. With
the run's `time -v` output, the start-up (before the first phase) and the rest
after the last phase are given as one figure.
"""
import glob
import json
import os
import re
import subprocess
import sys

slip, store = sys.argv[1:3]
rows = []
for f in glob.glob(store + '/runs/*/*.run'):
    phase, r, started = os.path.basename(f).split('.')[:3]
    if phase in ('map', 'verify'):
        d = json.loads(subprocess.run([slip, 'dump', f], check=True, capture_output=True).stdout)
        rows.append((int(started) / 1e9, int(d['sections']['run']['wall_ns']) / 1e9, len(d['sections']['jobs']), '%s.%s' % (phase, r)))
rows.sort()
print('after\tbefore\tseconds')
for a, b in zip(rows, rows[1:]):
    print('%s\t%s\t%.1f' % (a[3], b[3], b[0] - a[0] - a[1]))
gaps = sum(b[0] - a[0] - a[1] for a, b in zip(rows, rows[1:]))
print('all gaps\t\t%.1f' % gaps)
if len(sys.argv) > 3:
    m = re.search(r'Elapsed.*: (?:(\d+):)?(\d+):([\d.]+)', open(sys.argv[3]).read())
    wall = int(m[1] or 0) * 3600 + int(m[2]) * 60 + float(m[3])
    print('start-up and after the last phase\t\t%.1f' % (wall - (rows[-1][0] + rows[-1][1] - rows[0][0])))
