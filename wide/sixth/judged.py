#!/usr/bin/env python3
"""judged.py ROWS.json ROOT FILE...: the tables of a judgment without a list, from the records that shards.py made.

FILE: source files of ROOT that the text of a row is read from are found by the row itself; no further argument is needed.
"""
import collections as C
import json
import re
import sys

d, root = json.load(open(sys.argv[1])), sys.argv[2].rstrip('/') + '/'
R = d['rows']
short = lambda x: x.replace(root, '').replace('src/clang/', '').replace('/../', '/../')  # noqa: E731
line = lambda p, at: open(p, 'rb').read()[:at].count(b'\n') + 1  # noqa: E731
text = lambda p, n: open(p, errors='replace').read().split('\n')[n - 1].strip()[:200]  # noqa: E731
print('readers %d, judged %d, not judged %d\n' % (d['readers'], len(R), len(d['none'])))
print('| Readers | The image | Verdict of the comparison | Outcome digest |\n|---|---|---|---|')
for k, n in C.Counter((r['outcome']['status'], (r['verdict'] or {}).get('kind') or 'none', r['digest']['unit']) for r in R).most_common():
    print('| %d | %s | %s | %s |' % ((n, 'does not parse' if k[0] == 'diagnosed' else 'parses') + k[1:]))
live, rest, kinds = C.Counter(), C.Counter(), C.Counter()
for r in R:
    if r['outcome']['status'] == 'ok':
        live.update(r['digest']['live'])
        rest.update(r['digest']['not_live'])
    kinds.update((r['verdict'] or {}).get('finding_kinds') or {})
print('\nrows of the digests of the images that parse, live: %s; not live: %s' % (dict(live), dict(rest)))
print('\nfindings of the comparison, by kind: %s' % dict(kinds.most_common()))
print('\n## Images that do not parse\n\n| Images | First error | Place | The source says | Images by errors |\n|---|---|---|---|---|')
by = C.defaultdict(list)
for r in R:
    if r['outcome']['status'] != 'ok':
        m = re.match(r'(\S+?):(\d+):\d+: (.*)', r['outcome']['message'], re.S)
        by[m[3], re.sub(r'/[^/]+/\.\./', '/', short(m[1])), int(m[2]), m[1]].append((short(r['main']), r['outcome']['errors']))
for (m, p, n, q), v in sorted(by.items(), key=lambda x: (-len(x[1]), x[0])):
    print('| %d | %s | `%s:%d` | `%s` | %s |' % (len(v), m, p, n, text(q, n), ', '.join('`%s` %d' % x for x in sorted(v))))
print('\n## Units whose digest is not equal, in full\n')
for r in R:
    g = r['digest']
    if r['outcome']['status'] == 'ok' and g['unit'] != 'equal':
        print('* `%s`: %s; live rows %s' % (short(r['main']), g['unit'], g['live']))
        for x in g['rows']:
            n = line(x['file'], x['offset'])
            print('  * %s `%s`, `%s:%d`: %s; position %s, name_text %s, spelled_text %s: `%s`' % (
                x['kind'], x['name'], short(x['file']), n, x['verdict'], x['position'], x['name_text'], x['spelled_text'], text(x['file'], n)))
print('\n## Readers that the comparison could not check\n')
for r in R:
    if (r['verdict'] or {}).get('kind') == 'unverifiable':
        print('* `%s` (digest %s): %s' % (short(r['main']), r['digest']['unit'], short(r['verdict']['reason']).replace('\n', ' / ')))
print('\n## Readers without a stored verdict, by folder\n')
print(', '.join('`%s` %d' % x for x in C.Counter('/'.join(short(x).split('/')[:2]) for x in d['none']).most_common()))
