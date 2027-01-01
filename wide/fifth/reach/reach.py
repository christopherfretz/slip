#!/usr/bin/env python3
"""Why each using-directive that names `clang` is kept: what its own readers' records show.

    find OUT/store/blobs -type f | directives > RECORDS      (directives.rs: an example of slip_model, built at the tool's commit)
    reach.py OUT ROOT SLIP RECORDS

For each directive, the conditions of `decide` (crates/slip_reduce/src/directives.rs) that hold in at least one record,
beside what the image did with it. An entity `stays` for that rule when it is a stayer of the plan or when no members
fact holds it; the second kind is `not known to the plan` here. Then each such entity by name.
"""
import collections
import io
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

argv, keep = list(sys.argv), sys.stdout
sys.argv, sys.stdout = argv[:4], io.StringIO()
p4 = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../fourth/fourth.py')
text = open(p4).read()
exec(compile(text[:text.index('post = {}')], p4, 'exec'))
sys.argv, sys.stdout = argv, keep
members, rows = set(), []
for line in open(argv[4]):
    f = line.rstrip('\n').split('\t')
    if f[0] == 'M':
        members.add(f[1])
    else:
        rows.append(f[1:])
stay = {}
for name, rule in (('stay-explain.1', None), ('stay-explain.2', 'S6')):
    for line in open('%s/store/%s' % (out, name)):
        f = line.split('\t')
        if rule in (None, f[0]):
            stay[f[3]] = f[2]
why = lambda k: 'a stayer' if k in stay else None if k in members else 'not known to the plan'  # noqa: E731
WHERE = ('found through it', 'declared before it', 'declared below the namespace before it', 'declared after it')
records = collections.defaultdict(list)
for r in rows:
    if r[2] == 'clang':
        records[r[0], int(r[1])].append(r)
rx = re.compile(rb'^[^\n/"]*?\busing\s+namespace\s+(?:::\s*)?clang\s*;', re.M)
done = {}


def fate(f):
    if f not in done:
        a = len(rx.findall(body(f)))
        b = a if f not in image else len(rx.findall(open('%s/store/blobs/%s' % (out, image[f][0]), 'rb').read()))
        done[f] = 'kept' if a == b else 'retargeted' if b == 0 else 'some of the file kept'
    return done[f]


shown, unknown, readers = collections.Counter(), collections.Counter(), {}
for (f, _), rs in records.items():
    s, u = set(), set()
    for r in rs:
        s |= {w + ': no key' for w, x in zip(WHERE, r[4]) if x == '1'}
        for w, x in zip(WHERE, r[5:9]):
            for k in x.split(','):
                if k and why(k):
                    s.add(w + ': ' + why(k))
                    if k not in stay:
                        u.add(k)
    shown[fate(f), '; '.join(sorted(s)) or 'nothing that stays'] += 1
    for k in u:
        unknown[k] += 1
        if f.endswith('.cpp'):
            readers.setdefault(k, f)
print('directives that name `clang` with a record: %d\n\n| Directives | The image | What their records show |\n|---|---|---|' % len(records))
for (a, s), n in shown.most_common():
    print('| %d | %s | %s |' % (n, a, s))
plan = max(os.listdir(out + '/store/plans'), key=lambda x: os.path.getmtime(out + '/store/plans/' + x)).split('.')[0]


def units(f):
    t = subprocess.run([argv[3], 'units', '--plan', plan, '--store', out + '/store', '--only', short(f)],
                       capture_output=True, text=True, env=dict(os.environ, SLIP_HARNESS='1')).stdout
    return [x for x in t.split('\n') if x[:16] in want]


want = {k[:16] for k in unknown}
with ThreadPoolExecutor(12) as pool:
    got = {x[:16]: x[17:] for y in pool.map(units, sorted(set(readers.values()))) for x in y}
print('\n%d different entities that the plan does not know, by the directives that find them:\n\n| Directives | Entity |\n|---|---|' % len(unknown))
for k, n in unknown.most_common():
    print('| %d | `%s` |' % (n, got.get(k[:16], k)))
