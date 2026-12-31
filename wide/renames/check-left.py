#!/usr/bin/env python3
"""Syntax check of one unit of the stand-in with other macros than its build has.

    check-left.py ROOT SOURCE-SUBSTRING [compiler option...]      e.g. -UNDEBUG
"""
import json
import subprocess
import sys

e = [x for x in json.load(open(sys.argv[1] + '/wide/clang.json')) if sys.argv[2] in x['file']][0]
a, out = list(e['arguments']), []
skip = False
for x in a:
    if skip or x == '-o':
        skip = not skip
        continue
    if x != '-c' and not x.startswith('--gcc-install-dir'):
        out.append(x)
p = subprocess.run(out + ['-fsyntax-only', '-w'] + sys.argv[3:], cwd=e['directory'], capture_output=True, text=True)
errors = [l for l in p.stderr.splitlines() if ' error: ' in l]
print(sys.argv[2], ' '.join(sys.argv[3:]) or 'as built', '-> exit', p.returncode, 'errors', len(errors))
for l in errors[:8]:
    print('   ', l.split('/src/clang/')[-1])
