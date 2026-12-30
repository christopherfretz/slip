#!/usr/bin/env python3
"""The threads that the coordinating process starts, with the life and CPU of each.

    watch-threads.py OUT      OUT of a run of run.sh that is under way

A parse in the coordinating process has a thread of its own, which a profiler of
the threads that were there at the start does not see. Looks every 10 ms.
Writes OUT/threads.tsv: start and end (time of day, s), CPU s, name.
"""
import json
import os
import sys
import time

out = sys.argv[1]
while not os.path.exists(out + '/clock.json') or not os.path.getsize(out + '/clock.json'):
    time.sleep(0.05)
pid = json.load(open(out + '/clock.json'))['pid']
tick = os.sysconf('SC_CLK_TCK')
live = {}
with open(out + '/threads.tsv', 'w', buffering=1) as f:
    f.write('start\tend\tcpu_s\tname\n')
    while True:
        now = time.time()
        try:
            tids = os.listdir('/proc/%d/task' % pid)
        except OSError:
            tids = []
        for t in tids:
            try:
                head, tail = open('/proc/%d/task/%s/stat' % (pid, t)).read().rsplit(')', 1)
            except OSError:
                continue
            x = tail.split()
            row = live.setdefault(t, [now, now, 0, ''])
            row[1], row[2], row[3] = now, (int(x[11]) + int(x[12])) / tick, head.split('(', 1)[1]
        for t in [t for t in live if t not in tids]:
            f.write('%.3f\t%.3f\t%.2f\t%s\n' % tuple(live.pop(t)))
        if not tids:
            break
        time.sleep(0.01)
