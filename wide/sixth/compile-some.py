#!/usr/bin/env python3
"""Compiles units of a database with `-fsyntax-only`, picked evenly over the folders, until the time is over.

    compile-some.py DATABASE SECONDS WORKERS OUT.json

Prints: units tried, units with an error, the first error texts by count. WORKERS: the slots held by the caller.
"""
import collections
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import time

db, seconds, workers, out = json.load(open(sys.argv[1])), float(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
by = collections.defaultdict(list)
for e in db:
    by[os.path.dirname(e['file'])].append(e)
order = [v[i] for i in range(max(map(len, by.values()))) for _, v in sorted(by.items()) if i < len(v)]  # one a folder, in rounds
end = time.time() + seconds


def one(e):
    if time.time() > end:
        return None
    a, skip = [], False
    for w in e['arguments']:
        if skip:
            skip = False
        elif w == '-o':
            skip = True
        elif w != '-c' and not w.startswith('--gcc-install-dir='):
            a.append(w)
    p = subprocess.run([a[0], '-fsyntax-only', '-w'] + a[1:], cwd=e['directory'], capture_output=True, text=True, errors='replace')
    m = re.search(r'^(\S+?:\d+):\d+: (?:fatal )?error: (.*)$', p.stderr, re.M)
    return e['file'], p.returncode, m and [m[1], m[2]], p.stderr.count(' error: ')


with concurrent.futures.ThreadPoolExecutor(workers) as pool:
    got = [x for x in pool.map(one, order) if x]
json.dump(got, open(out, 'w'), indent=0)
bad = [x for x in got if x[1]]
print('folders %d; units tried %d of %d; units with an error %d' % (len(by), len(got), len(db), len(bad)))
for (t, p), n in collections.Counter((x[2][1], x[2][0]) if x[2] else ('no error line', '-') for x in bad).most_common(40):
    print('%d | %s | %s' % (n, p, t[:300]))
