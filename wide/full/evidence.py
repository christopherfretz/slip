#!/usr/bin/env python3
"""Logs the size of the placement evidence of a run, which the tool deletes after each step.

    evidence.py OUT      every 10 s: OUT/evidence.tsv; ends when the run has ended

One line for each directory of per-unit files (below OUT/store/tmp) whose
content changed: time, directory, kind of file, files, bytes, the largest.
"""
import collections
import json
import os
import sys
import time

out = sys.argv[1]
pid, old = json.load(open(out + '/clock.json'))['pid'], {}
with open(out + '/evidence.tsv', 'a', buffering=1) as f:
    f.write('time\tdirectory\tkind\tfiles\tbytes\tlargest\n')
    while os.path.exists('/proc/%d' % pid):
        for d, _, names in os.walk(out + '/store/tmp'):
            sums = collections.defaultdict(lambda: [0, 0, 0])
            for n in names:
                try:
                    size = os.stat(d + '/' + n).st_size
                except OSError:
                    continue
                s = sums[n.rsplit('.', 1)[-1]]
                s[0], s[1], s[2] = s[0] + 1, s[1] + size, max(s[2], size)
            for kind, s in sums.items():
                if s[0] > 1 and old.get((d, kind)) != s:
                    old[(d, kind)] = s
                    f.write('%.0f\t%s\t%s\t%d\t%d\t%d\n' % (time.time(), '/'.join(d.split('/')[-2:]), kind, *s))
        time.sleep(10)
