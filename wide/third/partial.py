#!/usr/bin/env python3
"""What a judgment says when the run was stopped before its list.

    partial.py OUT ROOT JUDGMENT.json

JUDGMENT is OUT/rounds/site-ladders-*.json. Without a list there are no items and
no roots: these tables count ERRORS and DISTINCT READERS, not causes.

A reader's file is found by its times and memory: the run records of the store
have them by reader, the log has them by file. A reader with no single match is
printed by the start of its id.
"""
import collections
import glob
import json
import os
import re
import sys

out, root = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
d = json.load(open(sys.argv[3]))
s = d.get('site_ladders') or d
b = s['blame'][-1]
ref = b['refutations']
short = lambda x: str(x).replace(root + '/', '').replace(out + '/', 'OUT/')  # noqa: E731
cell = lambda x: short(x).replace('|', '\\|').replace('\n', ' ')  # noqa: E731


def number(x, i):
    v = sh = 0
    while True:
        c = x[i]
        i += 1
        v |= (c & 127) << sh
        sh += 7
        if c < 128:
            return v, i


def names():
    x = open(out + '/store/basis.1', 'rb').read()
    ids = {bytes.fromhex(r['reader']) for r in ref if r.get('reader')}
    logs = collections.defaultdict(lambda: collections.defaultdict(set))
    for line in open(out + '/rounds/run.log', errors='replace'):
        m = re.match(r'\S+ slip: \[(.*?)\] map (.*?): ([\d.]+) s, cpu ([\d.]+) s, peak (\d+) MiB, ok', line)
        if m:
            logs[m[1]][(m[3], m[4], int(m[5]))].add(short(m[2]))
    can = {}
    for p in glob.glob(out + '/store/runs/*/map.*.run'):
        x = open(p, 'rb').read()
        rows = {}
        for h in ids:
            i = x.find(h)
            if i < 0 or x[i + 32] != 1 or x[i + 33] != 0 or x[i + 34] != 1:
                continue
            i += 35 + 32
            _, i = number(x, i)
            wall, i = number(x, i)
            cpu, i = number(x, i)
            peak, i = number(x, i)
            rows[h] = (wall / 1e9, cpu / 1e9, peak / 2 ** 20)
        best = (0, None)
        for step, table in logs.items():  # the step of the log that this record is of
            hit = {h: set().union(*(table.get(('%.1f' % (w + e), '%.1f' % (c + f), int(m) + g), ()) for e in (0, ) for f in (0, ) for g in (0, 1))) for h, (w, c, m) in rows.items()}
            n = sum(bool(v) for v in hit.values())
            if n > best[0]:
                best = (n, hit)
        if best[1] and best[0] > 0.9 * len(rows):
            for h, v in best[1].items():
                if v:
                    can[h] = can[h] & v if h in can else set(v)
    return {h.hex(): next(iter(v)) for h, v in can.items() if len(v) == 1}


name = names()
who = lambda r: name.get(r, r[:12])  # noqa: E731
text = {}


def lines(p, lo):
    """Offsets are of the image: in a file with many edits (StmtNodes.inc) the line is only near."""
    if p not in text:
        q = p if p.startswith('/') else root + '/' + p
        text[p] = open(q, 'rb').read() if os.path.exists(q) else b''
    n = text[p].count(b'\n', 0, lo) + 1
    all_ = text[p].split(b'\n')
    return n, all_[n - 1].decode(errors='replace').strip() if n <= len(all_) else ''


def place(e):
    for x in e.get('sites') or []:
        if x.get('kind') == 'Caret' and x.get('path'):
            return x['path'], x['lo']
    for x in e.get('sites') or []:
        if x.get('path'):
            return x['path'], x['lo']


# A reader that was cut short has its errors as text, with the place in front.
exact = {}
for r in ref:
    e = r.get('evidence') or {}
    m = re.match(r'(\S+?):(\d+):(\d+): (.*)', str(e.get('message')), re.S) if r['reason'] == 'diagnostic' else None
    if m:
        e['message'], e['at'] = m[4], (short(m[1]), int(m[2]))
        exact[(m[4], short(m[1]))] = int(m[2])


def shown(e):
    """The place of an error as file and line; the line from a text with its place where there is one."""
    if e.get('at'):
        return e['at']
    p = place(e)
    return (short(p[0]), exact.get((e.get('message'), short(p[0]))) or lines(*p)[0]) if p else None


def row_of(f, n):
    lines(f, 0)
    k = text[f].split(b'\n')
    return k[n - 1].decode(errors='replace').strip() if n <= len(k) else ''


readers = {r['reader'] for r in ref if r.get('reader')}
errors = [(r['reader'], r['evidence'] or {}) for r in ref if r['reason'] == 'diagnostic']
lack = {r for r, _ in errors}
print('readers with a file name found: %d of %d' % (sum(r in name for r in readers), len(readers)))
print('\n## The first errors of the %d images that do not parse\n' % len(lack))
first = collections.defaultdict(list)
for r, e in errors:
    if e.get('first'):
        first[e.get('message')].append((r, shown(e)))
print('images with a recorded first error %d, different texts %d\n' % (len({r for v in first.values() for r, _ in v}), len(first)))
print('| Images | First error | Its most frequent place | Images there | One reader |\n|---|---|---|---|---|')
for m, v in sorted(first.items(), key=lambda x: (-len(x[1]), x[0]))[:15]:
    p, n = collections.Counter(x[1] for x in v).most_common(1)[0]
    one = min(who(r) for r, q in v if q == p)
    print('| %d | %s | %s | %d | `%s` |' % (len(v), cell(m)[:260], '`%s:%d`' % p if p else '-', n, one))
print('\nfirst errors by file of their place:\n\n| Images | File |\n|---|---|')
byfile = collections.Counter(p[0] if p else '-' for v in first.values() for _, p in v)
for f, n in byfile.most_common(15):
    print('| %d | `%s` |' % (n, f))

print('\n## The 25 errors that most images have (not roots: one error can follow from another)\n')
every = collections.defaultdict(lambda: [set(), collections.Counter(), 0])
for r, e in errors:
    x = every[e.get('message')]
    x[0].add(r)
    x[1][shown(e)] += 1
    x[2] += 1
print('different texts: %d\n\n| Images | Errors | Error | Most frequent place | The line there before the edits |\n|---|---|---|---|---|' % len(every))
for m, (rs, ps, n) in sorted(every.items(), key=lambda x: (-len(x[1][0]), str(x[0])))[:25]:
    p = ps.most_common(1)[0][0]
    k = row_of(*p) if p else ''
    print('| %d | %d | %s | %s | %s |' % (len(rs), n, cell(m)[:200], '`%s:%s`' % p if p else '-', '`%s`' % cell(k)[:140] if k else ''))

print('\n## The renamed names in the errors\n')
for n in ('CallingConv', 'SyncScope', 'format', 'TargetOptions', 'isASCII', 'Module', 'isDigit', 'isHexDigit'):
    hit = [(r, e) for r, e in errors if re.search(r"(?<!\w)%s(?!\w)" % n, str(e.get('message')))]
    top = collections.Counter(e['message'] for _, e in hit).most_common(4)
    print('- `%s`: %d errors in %d images, first error of %d%s' % (n, len(hit), len({r for r, _ in hit}), sum(bool(e.get('first')) for _, e in hit),
          ''.join('; %d x %s' % (k, cell(m)[:180]) for m, k in top)))
print('\nerrors of the two kinds that were conflicts (`redefinition of ...`), by text:\n\n| Images | First error of | Text | Places |\n|---|---|---|---|')
for m, (rs, ps, n) in sorted(every.items(), key=lambda x: -len(x[1][0])):
    if m and m.startswith('redefinition of'):
        print('| %d | %d | %s | %s |' % (len(rs), len(first.get(m, ())), cell(m)[:200], ', '.join('`%s:%d`' % p for p, _ in ps.most_common(3) if p)))

print('\n## Readers refused although their image parses\n')
kinds = collections.defaultdict(set)
total = collections.Counter()
where = collections.defaultdict(collections.Counter)
for r in ref:
    if r['reason'] != 'diagnostic' and r.get('reader'):
        e = r.get('evidence') or {}
        k = '%s: %s' % (r['reason'], e.get('kind'))
        kinds[k].add(r['reader'])
        total[k] += 1
        p = e.get('pre') or {}
        where[k][(short(p.get('path')), p.get('line'), p.get('node'), p.get('what'))] += 1
print('distinct readers: %d\n\n| Readers | Findings | Reason: kind | Most frequent place, node | One reader |\n|---|---|---|---|---|' % len(set().union(*kinds.values()) if kinds else ()))
for k, v in sorted(kinds.items(), key=lambda x: -len(x[1])):
    (p, l, node, what), n = where[k].most_common(1)[0]
    print('| %d | %d | %s | `%s:%s` %s %s (%d) | `%s` |' % (len(v), total[k], k, p, l, node, cell(what or ''), n, min(map(who, v))))
none = [r for r in ref if not r.get('reader')]
print('\nrefutations without a reader: %s' % dict(collections.Counter(r['reason'] for r in none)))
for r in none:
    t, e = r.get('target'), r.get('evidence') or {}
    print('- %s: %s %s' % (r['reason'], e.get('name') or '', '`%s:%d` `%s`' % (short(t['path']), *lines(t['path'], t['lo'])) if isinstance(t, dict) else ''))

print('\n## Openings not written\n')
for o in s.get('unwritten_openings') or []:
    for u in o['units']:
        p = u.get('opening') or {}
        print('- after plan %s: `%s:%d`, `%s`: `%s`' % (o.get('map_round'), short(p.get('path')), lines(p['path'], p['lo'])[0], u.get('reason'), u.get('name')))
print('\nsites by class: `%s`' % json.dumps(s.get('counts')))

print('\n## The next judgment, as far as the log has it\n')
state = collections.defaultdict(dict)
for line in open(out + '/rounds/run.log', errors='replace'):
    m = re.match(r'\S+ slip: \[judgment (\d+)\] verify (.*?): .*, (ok|diagnosed)$', line.rstrip())
    if m:
        state[int(m[1])][short(m[2])] = m[3]
begun = {name.get(r): (e.get('message'), shown(e)) for r, e in errors if e.get('first')}
for n in sorted(state)[1:]:
    a, c = state[n - 1], state[n]
    print('judgment %d: finished %d of %d. The same readers in judgment %d and in this one: %s; not finished, by their state in judgment %d: %s' % (
        n, len(c), len(a), n - 1, {'%s -> %s' % k: v for k, v in collections.Counter((a[f], c[f]) for f in c).items()}, n - 1, dict(collections.Counter(a[f] for f in a if f not in c))))
    if n == 2:
        now = [f for f in c if a[f] == 'diagnosed' and c[f] == 'ok']
        print('\n| Images that parse now | Their first error in judgment 1 |\n|---|---|')
        for m, k in collections.Counter((begun.get(f) or ('(file not matched)',))[0] for f in now).most_common(12):
            print('| %d | %s |' % (k, cell(m)[:240]))
        still = collections.Counter((begun.get(f) or ('(file not matched)',))[0] for f in c if c[f] == 'diagnosed')
        print('\n| Images that still do not parse | Their first error in judgment 1 |\n|---|---|')
        for m, k in still.most_common(8):
            print('| %d | %s |' % (k, cell(m)[:240]))
