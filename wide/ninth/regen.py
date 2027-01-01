#!/usr/bin/env python3
"""regen.py ROOT OUT WORKERS: does the built generator write the generated files as the move left them?

Runs every clang-tblgen command of the build folder's rules (tools/clang/**/build.make) with its output in OUT instead, and compares
with the file in the tree. Prints each file that differs, with its changed lines. Changes nothing in the tree.
"""
import concurrent.futures
import difflib
import glob
import os
import re
import subprocess
import sys

root, out, workers = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2]), int(sys.argv[3])
jobs = {}
for p in glob.glob(os.path.join(root, 'build', 'tools', 'clang', '**', 'build.make'), recursive=True):
    for line in open(p, errors='replace'):
        m = re.match(r'\tcd (\S+) && (\S*clang-tblgen .*) -o (\S+)((?: .*)?)$', line)
        if m:
            jobs[os.path.normpath(os.path.join(m[1], m[3]))] = (m[1], m[2].replace(' --write-if-changed', ''), m[4].replace(' --write-if-changed', ''))


def one(t):
    d, cmd, rest = jobs[t]
    o = out + '/' + os.path.relpath(t, root + '/build')
    os.makedirs(os.path.dirname(o), exist_ok=True)
    p = subprocess.run('cd %s && %s -o %s %s' % (d, re.sub(r' -d \S+', '', cmd), o, re.sub(r' -d \S+', '', rest)), shell=True, capture_output=True, text=True)
    return t, p.returncode, p.stderr, o


with concurrent.futures.ThreadPoolExecutor(workers) as pool:
    got = list(pool.map(one, sorted(jobs)))
bad = [(t, e) for t, rc, e, _ in got if rc]
missing = [t for t, rc, _, _ in got if not rc and not os.path.exists(t)]
differ = []
for t, rc, _, o in got:
    if not rc and os.path.exists(t):
        a, b = open(o, errors='replace').read(), open(t, errors='replace').read()
        if a != b:
            differ.append((t, [x for x in difflib.unified_diff(a.split('\n'), b.split('\n'), 'generator', 'tree', lineterm='', n=0) if x[:1] in '+-' and x[:3] not in ('+++', '---')]))
print('commands %d, failed %d, file not in the tree %d, equal %d, different %d' % (
    len(got), len(bad), len(missing), len(got) - len(bad) - len(missing) - len(differ), len(differ)))
for t, e in bad[:10]:
    print('- failed: `%s`: %s' % (os.path.relpath(t, root + '/build'), e.strip()[-200:]))
for t, d in sorted(differ, key=lambda x: -len(x[1])):
    print('- `%s`: %d lines; first: %s' % (os.path.relpath(t, root + '/build'), len(d), ' / '.join('`%s`' % x[:110] for x in d[:4])))
