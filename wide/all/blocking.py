#!/usr/bin/env python3
"""The roots of a list and the stayers, from a run's own files.

    blocking.py OUT ROOT [N]      ROOT: the folder of the stand-in; N: how many roots in full (default 20)

After wide/section/list.py, which prints the tables by class, kind and cause.
Here: the readers and items of the list; the reasons of unknown digests in
full; the N roots that block most readers, one item in full each, with the
source at its place and the number of later errors that name it; whether the
named roots of the two section runs are on this list; and the stayers by the
tool's rule and by class, with the first names of each.
"""
import collections
import json
import os
import re
import sys

out, root = sys.argv[1], os.path.realpath(sys.argv[2])
top = int(sys.argv[3]) if len(sys.argv) > 3 else 20
c = json.load(open(out + '/rounds/conflicts.json'))
s = json.load(open(out + '/summary.json'))
items = c.get('items') or []
short = lambda x: str(x).replace(root + '/', '').replace(os.path.realpath(out) + '/', 'OUT/')  # noqa: E731
count = lambda i: (i.get('readers') or {}).get('count') or 0  # noqa: E731
place = lambda i: '%s:%s' % (short((i.get('place') or {}).get('file')), (i.get('place') or {}).get('line'))  # noqa: E731
roots = [i for i in items if i.get('order') == 1]
after = collections.Counter()
for i in items:
    for k in ('after', 'root', 'follows'):
        if isinstance(i.get(k), str):
            after[i[k]] += 1
            break


def source(p):
    path, line = (p or {}).get('file') or '', (p or {}).get('line')
    full = path if os.path.isabs(path) else os.path.join(root, path)
    if not line or not os.path.isfile(full):
        return
    text = open(full, errors='replace').read().split('\n')
    if line > len(text):
        return
    print('\n```cpp')
    for n in range(max(1, line - 2), min(len(text), line + 2) + 1):
        print('%s%5d  %s' % ('>' if n == line else ' ', n, text[n - 1][:200]))
    print('```')


print('items %d, roots %d, conflicts %s, gaps %s; readers %s' % (
    len(items), len(roots), c.get('conflict'), c.get('gap'), json.dumps(c.get('readers'))))
print('owned %s, proposed %s, declared stays %s' % (c.get('owned'), c.get('proposed'), c.get('declared_stays')))
print('\n## Why a digest is unknown (`digest_unknown_reasons`, in full)\n\n| Readers | Rows | Reason |\n|---|---|---|')
for r in sorted(s.get('digest_unknown_reasons') or [], key=lambda r: -(r.get('readers') or 0)):
    print('| %s | %s | %s |' % (r.get('readers'), r.get('rows'), short(r.get('reason')).replace('|', '\\|')))
print('\n`digest_table`: `%s`' % json.dumps(s.get('digest_table')))
print('\n## The %d roots that block most readers\n' % top)
print('| Readers | Later errors | Root | Place |\n|---|---|---|---|')
best = sorted(roots, key=lambda i: (-count(i), -after[i.get('id')], str(i.get('message'))))[:top]
for i in best:
    print('| %d | %d | %s: `%s` | `%s` |' % (
        count(i), after[i.get('id')], i.get('class') + ' / ' + str(i.get('kind')),
        short(i.get('message') or i.get('causes')).replace('|', '\\|')[:300], place(i)))
print('\n## One item in full\n')
for n, i in enumerate(best, 1):
    print('### %d. %d readers, `%s`\n' % (n, count(i), place(i)))
    print('- %s / %s / %s, state %s, blocks %s, id `%s`' % (
        i.get('label'), i.get('class'), i.get('kind'), i.get('state'), i.get('blocks'), i.get('id')))
    print('- text: %s' % short(i.get('message') or i.get('causes'))[:900])
    if i.get('symbol'):
        print('- symbol: `%s`' % short(i['symbol'])[:300])
    print('- place: `%s`; used at %s' % (place(i), ', '.join('`%s:%s`' % (short(u.get('file')), u.get('line'))
                                                             for u in (i.get('used_at') or [])[:3]) or '-'))
    for e in (i.get('entities') or [])[:6]:
        print('- entity: `%s`' % short(json.dumps({x: e[x] for x in ('name', 'kind', 'side', 'role', 'owned') if x in e})))
    for t in (i.get('tried') or [])[:4]:
        print('- tried: `%s`' % short(json.dumps(t))[:300])
    for t in (i.get('resolutions') or [])[:3]:
        print('- the tool offers: `%s`' % short(json.dumps({x: t.get(x) for x in ('step', 'line', 'command')}))[:300])
    print('- first readers: %s' % ', '.join('`%s`' % short(r) for r in ((i.get('readers') or {}).get('first') or [])[:3]))
    source(i.get('place'))
    print()

print('## The roots of the two sections, looked for on this list\n')
NAMED = (("unknown type name 'StringRef'", r"unknown type name 'StringRef'", None),
         ("'BO_PtrMemD'", r"'BO_PtrMemD'", None),
         ('bitmask enumerators at DependenceFlags.h:148', None, 'AST/DependenceFlags.h:148'),
         ('bitmask enumerators at TargetInfo.h:979', None, 'Basic/TargetInfo.h:979'),
         ('NUM_BUILTIN_DRIVER_DIAGNOSTICS', 'NUM_BUILTIN_DRIVER_DIAGNOSTICS', None),
         ("unknown type name 'CheckerManager'", "unknown type name 'CheckerManager'", None),
         ("'notInSafeBufferOptOut'", 'notInSafeBufferOptOut', None),
         ("'ento' is ambiguous", "'ento' is ambiguous", None),
         ("'diag' is ambiguous", "'diag' is ambiguous", None),
         ('SolverTest', "'SolverTest'|SolverTest.h", None),
         ('StayInUnnamedNamespace', 'StayInUnnamedNamespace', None),
         ('clang::format and llvm::format', r'clang::format\b.*llvm::format\b', None))
print('| Root of a section | As a root here: items, most readers | As a later error here: items | Places here |\n|---|---|---|---|')
for title, message, where in NAMED:
    hit = [i for i in items if (message is None or re.search(message, str(i.get('message')) + str(i.get('causes'))))
           and (where is None or place(i).endswith(where))]
    r = [i for i in hit if i.get('order') == 1]
    print('| %s | %d, %d | %d | %s |' % (title, len(r), max([count(i) for i in r] or [0]), len(hit) - len(r),
                                       ', '.join('`%s`' % x for x, _ in collections.Counter(map(place, r or hit)).most_common(4)) or '-'))

print('\n## The stayers\n')
sc = s.get('stayer_census') or {}
print('movers %s, stayers %s' % (sc.get('movers'), sc.get('stayers')))
for k in ('by_rule', 'by_class'):
    print('- %s: %s' % (k, json.dumps(sc.get(k), sort_keys=True)))
names = collections.defaultdict(list)
for r in sc.get('rows') or []:
    names[(r.get('rule'), r.get('class') or r.get('cause'))].append(str(r.get('name') or r.get('entity')))
print('\n| Entities | Rule | Class | First names |\n|---|---|---|---|')
for (a, b), v in sorted(names.items(), key=lambda x: -len(x[1])):
    print('| %d | %s | %s | %s |' % (len(v), a, str(b)[:80].replace('|', '\\|'), ', '.join('`%s`' % x[:80].replace('|', '\\|') for x in sorted(v)[:4])))
