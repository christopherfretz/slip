#!/usr/bin/env python3
"""What the brief of the fifth pass asks for beyond fourth.py.

    fifth.py OUT ROOT SLIP [JOBS]

Runs fourth.py first (its output is dropped) and uses what it read: the list, the
refutations, the texts of the image.

1. the images by the first-error texts of the fourth report's table;
2. every using-directive in an owned file that names `clang`: kept or retargeted;
3. `place_read_two_ways`, by file;
4. readers by the records' verdict and by the digest (the summary's table), the reasons;
5. the counters `m4.rq.movement.<state>` of the FIRST round's shards (`map.1`);
6. the three places that kept a qualified name, each one's row in the site report.
"""
import collections
import concurrent.futures
import glob
import io
import json
import os
import re
import subprocess
import sys

here = os.path.dirname(os.path.abspath(__file__))
argv, keep = list(sys.argv), sys.stdout
jobs = int(argv[4]) if len(argv) > 4 else 16
sys.argv, sys.stdout = argv[:4], io.StringIO()
p4 = os.path.join(here, '../fourth/fourth.py')
exec(compile(open(p4).read(), p4, 'exec'))
sys.argv, sys.stdout = argv, keep
S = os.path.abspath(argv[3])

print('## 1. Images by first error\n\n| First error | Fourth pass | This pass |\n|---|---|---|')
TABLE = (('expected namespace name', 522, lambda m: 'expected namespace name' in m),
         ("use of undeclared identifier 'clang'", 93, lambda m: "undeclared identifier 'clang'" in m),
         ("no member named 'clang' in the global namespace", 222, lambda m: "no member named 'clang'" in m),
         ('expected identifier', 134, lambda m: m.strip() == 'expected identifier'),
         ('nested name specifier in a declaration', 3, lambda m: 'nested name specifier' in m))
told = set()
for t, n, f in TABLE:
    hit = {r for r, m, _ in errors if f(m)}
    told |= hit
    print('| `%s` | %d | %d |' % (t, n, len(hit)))
print('| any other | - | %d |\n| images not parsed | 1,054 | %d |' % (len({r for r, _, _ in errors} - told), len(bad)))

print('\n## 2. Using-directives of owned files that name `clang`\n')
rx = re.compile(rb'^[^\n/"]*?\busing\s+namespace\s+(?:::\s*)?clang((?:\s*::\s*\w+)*)\s*;', re.M)
EXT = ('.h', '.cpp', '.c', '.cc', '.hpp', '.def', '.inc', '.td', '.m', '.mm')
owned = set()
for o in (x.strip() for x in open(out + '/owned.txt') if x.strip()):
    o = o if o.startswith('/') else root + '/' + o
    if os.path.isdir(o):  # the list holds directories and single files
        owned |= {os.path.join(d, f) for d, _, fs in os.walk(o) for f in fs if f.endswith(EXT)}
    else:
        owned.add(o)
owned = sorted(owned)
tally, kept, fresh = collections.Counter(), [], []
for o in owned:
    f = o if o.startswith('/') else root + '/' + o
    a = [(m.start(), bool(m[1])) for m in rx.finditer(body(f))]
    if not a:
        continue
    if f in image:
        b = [bool(m[1]) for m in rx.finditer(open('%s/store/blobs/%s' % (out, image[f][0]), 'rb').read())]
    else:
        b = [deep for _, deep in a]
    for deep in (False, True):
        n, k = sum(d == deep for _, d in a), sum(d == deep for d in b)
        tally[deep, 'kept'] += min(n, k)
        tally[deep, 'retargeted'] += n - min(n, k)
        if k > n:  # `using namespace inner;` of the source, written from the root in the image
            fresh.append(short(f))
        if k and not deep:
            kept.append((short(f), k, f in image))
print('owned files %d, files in the image\'s overlay %d\n\n| The directive names | Retargeted | Kept |\n|---|---|---|' % (len(owned), len(image)))
for deep, t in ((False, '`clang` itself'), (True, 'a namespace in `clang`')):
    print('| %s | %d | %d |' % (t, tally[deep, 'retargeted'], tally[deep, 'kept']))
print('\nfiles where the image writes one that the source has not: %s' % (', '.join('`%s`' % x for x in fresh) or 'none'))
print('\nfiles that keep `using namespace clang;`: %d, of them with no edit at all %d' % (len(kept), sum(not e for _, _, e in kept)))
for f, k, e in kept[:60]:
    print('- `%s`: %d%s' % (f, k, '' if e else ' (the file has no edit)'))

print('\n## 3. `place_read_two_ways`\n\n%d items, by file:' % len(two))
for f, n in collections.Counter(short((i.get('place') or {}).get('file')) for i in two).most_common(20):
    print('- `%s`: %d' % (f, n))

print('\n## 4. Readers by records and digest\n')
summ = json.load(open(out + '/summary.json')) if os.path.exists(out + '/summary.json') else {}


def find(d, k):
    if isinstance(d, dict):
        if k in d:
            yield d[k]
        for v in d.values():
            yield from find(v, k)
    elif isinstance(d, list):
        for v in d:
            yield from find(v, k)


last = json.load(open(lads[-1])) if lads else {}
for k in ('digest_table', 'digest_rows_not_live_unequal', 'map_refusals', 'digest_unknown_reasons', 'accepted_by_records_digest_different'):
    v = next(iter(list(find(last, k)) + list(find(summ, k))), None)
    print('- `%s`: `%s`' % (k, short(json.dumps(v))[:6000]))

print('\n## 5. The movement states of the readers, first round\n')
for d in sorted(glob.glob(out + '/store/shards/*/map.1'), key=os.path.getmtime):
    files = glob.glob(d + '/*.shard')

    def state(f):
        t = subprocess.run([S, 'dump', f], capture_output=True, env=dict(os.environ, SLIP_HARNESS='1')).stdout
        return [x.decode() for x in re.findall(rb'm4\.rq\.movement\.(\w+)', t)]
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        got = dict(zip(files, pool.map(state, files)))
    n = collections.Counter(s for v in got.values() for s in set(v))
    if not n:
        print('plan `%s`: %d shards, no such counter' % (d.split('/')[-2][:12], len(files)))
        continue
    print('plan `%s`: %d shards, %d with a state\n\n| State | Readers |\n|---|---|' % (d.split('/')[-2][:12], len(files), sum(bool(v) for v in got.values())))
    for s, k in n.most_common():
        print('| `%s` | %d |' % (s, k))
    if sum(bool(v) for v in got.values()) < 60:
        for f, v in got.items():
            print('- `%s`: %s' % (who(os.path.basename(f)[:-6]), ', '.join(v) or '-'))

print('\n## 6. The three places of a kept qualified name\n')
sites = [s for v in find(last, 'sites') if isinstance(v, list) for s in v if isinstance(s, dict) and s.get('path') and 'lo' in s and 'classes' in s]
for f, n in (('SemaConcept.h', 277), ('RecursiveASTVisitor.h', 631), ('ASTMatchersMacros.h', 234)):
    p = next((x for x in image if x.endswith('/' + f)), None)
    fails = {r for r, _, q in errors if q and q[0].endswith('/' + f) and q[1] == n}
    print('### `%s:%d`\n\nimages that fail first here: %d' % (f, n, len(fails)))
    if p:
        src = body(p).split(b'\n')
        lo = sum(len(x) + 1 for x in src[:n - 1])
        new = [l for l in open('%s/store/blobs/%s' % (out, image[p][0]), 'rb').read().split(b'\n')]
        print('the source: `%s`' % cell(row(p, n)))
        words = [w for w in re.findall(r'\w+', row(p, n)) if w not in ('clang', 'return')]
        print('the image: ' + '; '.join('`%s`' % cell(l.decode(errors='replace').strip()) for l in new if words and all(w.encode() in l for w in words[:3]))[:600])
        for s in [s for s in sites if s['path'].endswith('/' + f) and lo <= s['lo'] <= lo + len(src[n - 1])][:4]:
            print('\n```json\n%s\n```' % short(json.dumps(s, indent=1))[:5000])
    print()
