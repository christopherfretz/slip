#!/usr/bin/env python3
"""g++ -fsyntax-only over some units of the stand-in: a quick check between two parses of everything.

    gcc-check.py ROOT WORKERS SOURCE-SUBSTRING... [-UNDEBUG]     prints each unit with errors and its errors
"""
import concurrent.futures
import json
import subprocess
import sys

root, workers = sys.argv[1], int(sys.argv[2])
extra, want = [x for x in sys.argv[3:] if x.startswith('-')], [x for x in sys.argv[3:] if not x.startswith('-')]
units = {e['file']: e for e in json.load(open(root + '/wide/clang.json')) if any(w in e['file'] for w in want)}


def one(e):
    out, skip = [], False
    for x in e['arguments']:
        if skip or x == '-o':
            skip = not skip
        elif x != '-c' and not x.startswith('--gcc-install-dir'):
            out.append(x)
    p = subprocess.run(out + ['-fsyntax-only', '-w', '-O0', '-fmax-errors=40'] + extra, cwd=e['directory'], capture_output=True, text=True)
    return e['file'], p.returncode, [x for x in p.stderr.splitlines() if ' error: ' in x]


bad = 0
with concurrent.futures.ThreadPoolExecutor(workers) as pool:
    for f, rc, errors in pool.map(one, units.values()):
        if rc:
            bad += 1
            print(f.replace(root + '/', ''), rc)
            for x in errors:
                print('    ' + x.replace(root + '/', '').replace('src/clang/', ''))
print('%d units, %d with errors' % (len(units), bad))
