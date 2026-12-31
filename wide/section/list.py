#!/usr/bin/env python3
"""What is on the list of a run, from OUT/rounds/conflicts.json itself.

    list.py OUT ROOT       ROOT: the folder of the stand-in, taken off every path

Items by label, class and kind; roots by class, kind and the form of their
message (for `proof` the entity, else names and numbers taken out), also in
the order of the readers they block; for the 10 first of both orders one item
in full with the source at its place. The number of
readers of a cause is given as the largest count of one item (a lower bound of
the distinct readers) and as the sum over its items (an upper bound), because
the file names only the first readers of an item. Plan items and unattributed
readers are listed apart.
"""
import collections
import json
import os
import re
import sys

out, root = sys.argv[1], os.path.realpath(sys.argv[2])
c = json.load(open(out + '/rounds/conflicts.json'))
items = c.get('items') or []
short = lambda s: str(s).replace(root + '/', '')  # noqa: E731
count = lambda i: (i.get('readers') or {}).get('count') or 0  # noqa: E731


def form(i):
    m = short(i.get('message') or i.get('causes') or '')
    if i.get('class') == 'proof':
        return m[:220]  # the entity is the cause
    m = re.sub(r"'[^']*'|`[^`]*`|\"[^\"]*\"", '…', m)
    m = re.sub(r'\S*/\S+', '<path>', m)
    return re.sub(r'\d+', 'N', m)[:200]


def table(title, key, of):
    t = collections.defaultdict(list)
    for i in of:
        t[key(i)].append(i)
    print('\n### %s\n\n| Items | Most readers of one item | Readers, summed | What |\n|---|---|---|---|' % title)
    order = sorted(t.items(), key=lambda x: (-len(x[1]), -sum(map(count, x[1]))))
    for k, v in order:
        print('| %d | %d | %d | %s |' % (len(v), max(map(count, v)), sum(map(count, v)),
                                        ' / '.join(map(str, k)).replace('|', '\\|')))
    return order


def source(place):
    if not isinstance(place, dict):
        return
    path = place.get('file') or place.get('path') or ''
    line = place.get('line')
    full = path if os.path.isabs(path) else os.path.join(root, path)
    if not line or not os.path.isfile(full):
        return
    text = open(full, errors='replace').read().split('\n')
    print('\n```cpp')
    for n in range(max(1, line - 2), min(len(text), line + 3) + 1):
        print('%s%5d  %s' % ('>' if n == line else ' ', n, text[n - 1]))
    print('```')


roots = [i for i in items if i.get('order') == 1]
print('items %d, roots %d; readers %s' % (len(items), len(roots), json.dumps(c.get('readers'))))
table('Items by label', lambda i: (i.get('label'),), items)
table('Items by class', lambda i: (i.get('label'), i.get('class')), items)
table('Items by class and kind', lambda i: (i.get('class'), i.get('kind')), items)
causes = table('Roots by cause (all; the first 15 are the most frequent)',
               lambda i: (i.get('label'), i.get('class'), i.get('kind'), form(i)), roots)
by_readers = sorted(causes, key=lambda x: (-max(map(count, x[1])), -len(x[1])))
print('\n### The 15 roots that block most readers\n\n| Readers of the item | Items | What |\n|---|---|---|')
for k, v in by_readers[:15]:
    print('| %d | %d | %s |' % (max(map(count, v)), len(v), ' / '.join(map(str, k)).replace('|', '\\|')))
files = table('Roots by the file of their place', lambda i: (short((i.get('place') or {}).get('file')),), roots)
print('\n## One item in full: the 10 most frequent causes, then the 10 that block most readers')
chosen = causes[:10] + [x for x in by_readers[:10] if x not in causes[:10]]
for k, v in chosen:
    i = max(v, key=count)
    print('\n### %d item(s): %s\n' % (len(v), ' / '.join(map(str, k))))
    print('- readers: %d; label %s, class %s, kind %s, state %s' % (
        count(i), i.get('label'), i.get('class'), i.get('kind'), i.get('state')))
    print('- text: %s' % short(i.get('message') or i.get('causes')))
    print('- place: `%s`' % short(json.dumps(i.get('place'))))
    for e in (i.get('entities') or [])[:6]:
        print('- entity: `%s`' % short(json.dumps({x: e[x] for x in ('name', 'kind', 'side', 'role') if x in e})))
    if i.get('evidence'):
        print('- evidence: `%s`' % short(json.dumps(i['evidence']))[:900])
    for t in (i.get('tried') or [])[:5]:
        print('- tried: `%s`' % short(json.dumps(t))[:300])
    source(i.get('place'))
for title, cls in (('Plan gaps', 'plan'), ('Readers with no named cause', 'unattributed')):
    some = [i for i in items if i.get('class') == cls]
    print('\n## %s: %d\n' % (title, len(some)))
    for i in some[:40]:
        print('- %d reader(s), %s: %s at `%s`; first %s' % (
            count(i), i.get('kind'), short(i.get('message') or i.get('causes'))[:300],
            short(json.dumps(i.get('place')))[:200], short(json.dumps((i.get('readers') or {}).get('first')))[:200]))
