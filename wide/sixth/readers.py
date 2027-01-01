#!/usr/bin/env python3
"""readers.py DATABASE WORKERS NAME...: the units that read a file whose path ends in a NAME (-MM of the real compiler)."""
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor


def one(e):
    a, skip = [], False
    for w in e['arguments']:
        if skip:
            skip = False
        elif w == '-o':
            skip = True
        elif w != '-c' and not w.startswith('--gcc-install-dir='):
            a.append(w)
    p = subprocess.run([a[0], '-MM'] + a[1:], cwd=e['directory'], capture_output=True, text=True)
    return e['file'], p.returncode, any(w.endswith(tuple(sys.argv[3:])) for w in p.stdout.split())


with ThreadPoolExecutor(int(sys.argv[2])) as pool:
    got = list(pool.map(one, json.load(open(sys.argv[1]))))
print('units %d, failed %d' % (len(got), sum(1 for x in got if x[1])), file=sys.stderr)
print('\n'.join(sorted({f for f, _, hit in got if hit})))
