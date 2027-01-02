#!/usr/bin/env python3
"""who-made.py BUILD CALLS.jsonl [--delete]: every C++ object of BUILD that no call of kiln-cxx.py made, and every build rule that still
names g++ 13. An object counts as made by a call when the log has a call with exit 0 for it that ended no earlier than one second
before the object's own time. Exit 1 when one is found. --delete removes those objects, so that the next make builds them again.
"""
import json, os, subprocess, sys
B, calls = os.path.realpath(sys.argv[1]), {}
for l in open(sys.argv[2]):
    g = json.loads(l)
    if g['src'] and not g['rc']: calls[os.path.normpath(os.path.join(g['dir'], g['out']))] = g
bad, n, gxx = [], 0, []
for d, _, fs in os.walk(B):
    for f in fs:
        if f.endswith(('.cpp.o', '.cc.o', '.cxx.o')):
            p = os.path.join(d, f); n += 1; g = calls.get(p)
            if g is None or os.stat(p).st_mtime > g['end'] + 1: bad.append(p)
            elif g.get('gxx'): gxx.append(f[:-2])
r = subprocess.run(['grep', '-rl', '--include=build.make', '--include=link.txt', '-F', '/usr/bin/g++-13', B], stdout=subprocess.PIPE, text=True).stdout.split()
print('C++ objects %d: by kiln++ %d, by g++ on purpose %s, not by a logged call %d; build rules that name g++ 13: %d' % (n, n - len(bad) - len(gxx), gxx, len(bad), len(r)))
for p in bad[:40]: print('  ', os.path.relpath(p, B))
if '--delete' in sys.argv:
    for p in bad: os.remove(p)
sys.exit(bool(bad or r))
