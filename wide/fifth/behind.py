#!/usr/bin/env python3
"""What lies behind the first errors: every error that the judgment stored, by the image's first error.

    behind.py OUT ROOT SLIP
"""
import io
import os
import sys

argv, keep = list(sys.argv), sys.stdout
sys.stdout = io.StringIO()
p4 = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../fourth/fourth.py')
exec(compile(open(p4).read(), p4, 'exec'))
sys.stdout = keep
DIR, GONE = 'expected namespace name', "'clang'"
every = collections.defaultdict(list)
for r in ref:
    if r.get('reason') == 'diagnostic' and r.get('reader'):
        every[r['reader']].append(str((r.get('evidence') or {}).get('message')))
kind = {r: 'a kept directive' if DIR in m else 'the macro place' if p and p[1] == 410 else 'another' for r, m, p in errors}
print('errors stored: %d, of %d images\n\n| First error | Images | No error stored but those that say `clang` is gone | Also a kept directive |\n|---|---|---|---|' % (
    sum(map(len, every.values())), len(every)))
for k in ('a kept directive', 'the macro place', 'another'):
    rs = [r for r in kind if kind[r] == k]
    print('| %s | %d | %d | %d |' % (k, len(rs), sum(all(DIR in m or GONE in m for m in every[r]) for r in rs),
                                     sum(any(DIR in m for m in every[r]) for r in rs)))
print('\n## Every item of a kind that has at most 20 items\n\n| Kind | Images | Place | Text |\n|---|---|---|---|')
skip = {'parse_expected_namespace_name', 'place_read_two_ways', 'opening_not_written'}
many = collections.Counter(i['kind'] for i in items)
for i in items:
    if i['kind'] not in skip and many[i['kind']] <= 20:
        p = i.get('place') or {}
        print('| `%s` | %d | `%s:%s` | %s |' % (i['kind'], i['readers']['count'], short(p.get('file')), p.get('line'), cell(str(i.get('message')))[:200]))
by = collections.defaultdict(collections.Counter)
for o, f in names.items():
    by['/'.join(f.split('/')[2:3])]['no' if o in bad else 'yes'] += 1
print('\n## Readers by folder of clang\n\n| Folder | Accepted | Not parsed |\n|---|---|---|')
for f, c in sorted(by.items(), key=lambda x: -sum(x[1].values())):
    print('| `%s` | %d | %d |' % (f, c['yes'], c['no']))
