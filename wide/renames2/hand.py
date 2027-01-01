#!/usr/bin/env python3
"""HAND.md: one line for each hand edit, from the logs of paste-edits.py, apply-names.py and left-edits.py, which hold `file:line` of the tree before.

    hand.py ROOT PASTE.tsv BODY.tsv [LEFT.tsv]      ROOT is the tree after the patches 00 to 07
"""
import collections
import re
import sys

root, logs = sys.argv[1], sys.argv[2:]
rows, at = [], lambda w: w if w.startswith('build/') else 'src/clang/' + w.replace('src/clang/', '', 1)


def line(where):
    f, n = where.rsplit(':', 1)
    return open(root + '/' + f, encoding='utf-8', errors='replace').read().split('\n')[int(n) - 1].rstrip('\\').strip()


WHY = {'paste': 'P', 'bare': 'A', 'macro body': 'B', 'left': 'N'}
LEGEND = '''Why `slip rename` did not make the edit:

- **P**: the class name is made by `##`; the list entry is `site_refused pasted`.
- **A**: the macro uses one argument both as the class and in a paste. Slip edits the list entry, so the pasted names change too and the units
  do not parse. Here the entry keeps the old name and the macro asks for the class.
- **B**: the name is a token of the macro's own body: `site_refused macro_body`.
- **N**: no unit of this build parses the line (an `assert` in a build without assertions), so the map knows nothing of it.
'''
for x in open(logs[0]):
    w, macro, kind, was = x.rstrip('\n').split('\t')
    rows.append((at(w), 'every listed name', 'paste changed', '%s (`%s` in `%s`)' % (WHY[kind], was, macro)))
listed = collections.Counter()
for x in open(logs[1]):
    w, name, kind = x.rstrip('\n').split('\t')
    if kind == 'list entry':
        listed[name] += 1
    else:
        rows.append((at(w), name, 'other: macro body', WHY[kind]))
for x in open(logs[2]) if len(logs) > 2 else []:
    w, name = x.rstrip('\n').split('\t')[:2]
    rows.append((at(w), name, 'other: code not parsed', WHY['left']))
count = collections.Counter(r[2] for r in rows)
print('# Hand edits\n\nLine numbers are of the tree after the patches `00` to `07`. Beside these lines: the new header `clang/Basic/NodeNames.h` and its two\n`#include` lines (`ASTFwd.h`, `Type.h`), and one line in it for each of the nine classes that stand in a node list.\n')
print('| Kind | Edits |\n|---|---:|')
for k, n in count.most_common():
    print('| %s | %d |' % (k, n))
print('| list entry changed | 0 |\n| forward declaration | 0 |\n| specialization | 0 |\n')
print('Slip would also have edited %d arguments of pasting macros (%s). They keep the old name on purpose: the pasted names\n(`VisitBinaryOperator`, `PointerTypeLoc`) are made from them.\n' % (
    sum(listed.values()), ', '.join('`%s` %d' % x for x in listed.most_common())))
print(LEGEND)
for w, name, kind, why in rows:
    src = line(w)
    print('- `%s`, %s, %s, %s: `` %s ``' % (w, name if ' ' in name else '`%s`' % name, kind, why, src[:110]))
