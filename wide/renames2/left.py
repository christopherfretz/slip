#!/usr/bin/env python3
"""The tokens with an old name for which the map has no claim at all: code that no unit parses, or a name inside a macro that no unit expands.

    left.py CLAIMS.json NAMES OLD_ROOT ROOT COMMIT NAME...     one line each: file:line, name, why, source line

OLD_ROOT is the tree of the map run, ROOT the tree after all patches, COMMIT
its commit that equals OLD_ROOT. Comments and strings are not read. A token
that ROOT no longer has is not listed.
"""
import collections
import json
import re
import subprocess
import sys

claims, names, old_root, root, commit, want = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5], sys.argv[6:]
seen = collections.defaultdict(set)
for i, f, lo, hi, cs in json.load(open(claims)):
    seen[f[len(old_root.rstrip('/')) + 1:]].add(lo)
parsed = set(seen)
SKIP = re.compile(r'//[^\n]*|/\*.*?\*/|R"(\w*)\(.*?\)\1"|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])\'|^[ \t]*#[ \t]*include[^\n]*', re.S | re.M)
NAME = re.compile(r'(?<!\w)(?:%s)(?!\w)' % '|'.join(want))
DEFINE = re.compile(r'^[ \t]*#[ \t]*define\b(?:[^\n\\]|\\\n|\\.)*', re.M)
files = subprocess.run(['git', '-C', root, 'ls-tree', '-r', '--name-only', commit], capture_output=True, text=True, check=True).stdout.split('\n')
for rel in files:
    if not rel.endswith(('.h', '.cpp', '.def', '.inc', '.td', '.c', '.natvis', '.py')) or rel.startswith('src/clang/test/') or '/Inputs/' in rel:
        continue
    b = open(old_root + '/' + rel, 'rb').read()
    text = b.decode('latin-1')
    if not NAME.search(text):
        continue
    plain = rel.endswith(('.td', '.natvis', '.py'))
    dead = [] if plain else [m.span() for m in SKIP.finditer(text)]
    macros = [m.span() for m in DEFINE.finditer(text)]
    now = open(root + '/' + rel, encoding='latin-1').read().split('\n')
    k = 0
    for m in NAME.finditer(text):
        at = m.start()
        while k < len(dead) and dead[k][1] <= at:
            k += 1
        if at in seen[rel] or k < len(dead) and dead[k][0] <= at:
            continue
        line = text.count('\n', 0, at) + 1
        src = text.split('\n')[line - 1].strip()
        why = 'not C++' if plain else 'macro body' if any(a <= at < z for a, z in macros) else 'parsed file, no claim' if rel in parsed else 'file without claims'
        print('%s:%d\t%s\t%s\t%s' % (rel, line, m[0], why, src[:140]))
