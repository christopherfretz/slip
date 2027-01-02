#!/usr/bin/env python3
"""kiln-std20.py WORK [SKIP...]: the objects that failed in WORK/calls.jsonl are compiled again with -std=gnu++20, and logged there too.

For the files of LLVM's own libraries that C++23 makes ill-formed (clang 19 rejects them too). Nothing of clang is among them. An object whose source
has SKIP in its name is left alone.
"""
import concurrent.futures, json, os, subprocess, sys
w, here = sys.argv[1], os.path.dirname(os.path.realpath(__file__))
last = {}
for l in open(w + '/calls.jsonl'):
    g = json.loads(l)
    if g['src']: last[g['dir'], g['out']] = g
bad = [g for g in last.values() if g['rc'] and not any(x in g['src'] for x in sys.argv[2:])]
def again(g):
    c = [here + '/kiln-cxx.py'] + ['-std=gnu++20' if a == '-std=gnu++23' else a for a in g['command'][2:]]
    return g['out'], subprocess.run(c, cwd=g['dir'], stderr=subprocess.DEVNULL, env=dict(os.environ, KILN_LOG=w + '/calls.jsonl', KILN_CXX=g['command'][0])).returncode
with concurrent.futures.ThreadPoolExecutor(12) as p:
    for o, rc in p.map(again, bad): print(o, 'exit', rc)
