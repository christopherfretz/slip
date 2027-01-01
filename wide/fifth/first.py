#!/usr/bin/env python3
"""The first error of each image that does not parse, by its text and place.

    first.py OUT ROOT SLIP [MOST]

One row per (text, place), at most MOST (default 60), with the line in the source and in the image, what both
lines say, the number of images and up to three of them.
"""
import io
import os
import sys

argv, keep = list(sys.argv), sys.stdout
most = int(argv[4]) if len(argv) > 4 else 60
sys.argv, sys.stdout = argv[:4], io.StringIO()
p4 = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../fourth/fourth.py')
exec(compile(open(p4).read(), p4, 'exec'))
sys.argv, sys.stdout = argv, keep
by = collections.defaultdict(list)
for r, m, p in errors:
    by[m, p].append(who(r))
rows = sorted(by.items(), key=lambda x: (-len(x[1]), str(x[0])))
print('images that do not parse: %d, with a first error %d; different (text, place): %d, shown %d\n' % (
    len(bad), len({r for r, _, _ in errors}), len(rows), min(most, len(rows))))
print('| Images | First error | Source line | Image line | The source says | The image says | Some of the images | Class |\n|---|---|---|---|---|---|---|---|')
# (a) a name clash of the move; (b) the tool kept or wrote a wrong text; `?`: read it by hand (so are trial/first-errors.md's)
sort = lambda m: '(b)' if 'expected namespace name' in m or "'clang'" in m else '(a)' if 'is ambiguous' in m else '?'  # noqa: E731
for (m, p), v in rows[:most]:
    k = seen_line.get(p) if p else None
    print('| %d | %s | %s | %s | %s | %s | %s | %s |' % (
        len(v), cell(m)[:300], '`%s:%d`' % (short(p[0]), p[1]) if p else '-', k[0] if k else '-',
        '`%s`' % cell(row(*p)) if p else '-', '`%s`' % cell(k[1]) if k else '-', ', '.join('`%s`' % x for x in sorted(v)[:3]), sort(m)))
