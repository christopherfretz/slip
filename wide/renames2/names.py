#!/usr/bin/env python3
"""The table of one run with several renames, per name, as Markdown: from OUT/claims.json (claims.py) and OUT/rename.out.

    names.py OUT NAMES ROOT [--sites FILE]     FILE gets every place that is refused or not resolved, with its source line
"""
import collections
import json
import re
import sys

out, names, root = sys.argv[1:4]
numbers = [n for n, x in enumerate(open(names), 1) if x.startswith('rename ')]
lines = [x.split() for x in open(names) if x.startswith('rename ')]
said = open(out + '/rename.out', errors='replace').read()
count, files, sites = collections.defaultdict(collections.Counter), collections.defaultdict(set), []
for i, f, lo, hi, cs in json.load(open(out + '/claims.json')):
    how = {(c[0], c[1]) for c in cs}
    stances = {s for s, _ in how}
    if 'replace' in stances:
        count[i]['replace'] += 1
        files[i].add(f)
        if max(c[2] for c in cs if c[0] == 'replace') > 1:
            count[i]['argument'] += 1
    for s, r in how:
        if s in ('refuse', 'unresolved'):
            count[i][r if s == 'refuse' else s] += 1
            b = open(f, 'rb').read()
            a, z = b.rfind(b'\n', 0, lo) + 1, b.find(b'\n', lo)
            sites.append('%s:%d\t%s\t%s\t%s\t%s\n' % (
                f.replace(root + '/', ''), b.count(b'\n', 0, lo) + 1, lines[i][1],
                '%s %s' % (s, r) if r != 'none' else s, sum(c[5] for c in cs if c[0] == s), b[a:z].decode(errors='replace').strip()))
print('| Name | Places it would replace / files | of them, in an argument of a macro | Refused: in a macro body '
      '| Refused: made by `##` | Not resolved | What the run says of the name |')
print('|---|---:|---:|---:|---:|---:|---|')
for i, x in enumerate(lines):
    c = count[i]
    m = re.search(r'^rename %d .*?: (accepted in \d+ readers.*)$' % numbers[i], said, re.M)
    print('| `%s` | %d / %d | %d | %d | %d | %d | %s |' % (
        x[1], c['replace'], len(files[i]), c['argument'], c['macro_body'], c['pasted'], c['unresolved'], m[1] if m else 'nothing'))
if '--sites' in sys.argv:
    open(sys.argv[sys.argv.index('--sites') + 1], 'w').writelines(sites)
