#!/usr/bin/env python3
"""What the brief of the fourth pass asks for and the older scripts do not print.

    fourth.py OUT ROOT SLIP [LIST.json]

An error's place is an offset in the IMAGE. Its line there is read from the image's text
in the store, its line in the source through the edits of the overlay (`slip dump`).

LIST is OUT/rounds/conflicts.json, or the list of a judgment when the run was
stopped. Needs no list for parts 1 and 2 of the judgment file.

1. W1: first errors at a qualified name in a macro argument, and the items
   `place_read_two_ways`: count, by file, the five places with most readers, one in full;
2. W2: images whose FIRST error is `expected namespace name` or an undeclared
   `clang`: count, three examples with the line of the source and the steps file's reading;
3. W3: workers and memory over time in the judgment, from samples.tsv;
4. W4: the list of the judgment beside the final list;
5. every item that names one of the eighteen renamed names, the ten in full;
6. the N roots that block most readers, one item in full JSON each, with the source;
7. the first errors of the images that do not parse, 15, with one example each;
8. the items and rows at SemaConcept.h:277 (`clang::subsumes`).
"""
import collections
import glob
import json
import os
import re
import subprocess
import sys

out, root = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
final = out + '/rounds/conflicts.json'
first_list = out + '/rounds/conflicts.judgment-1.json'
path = sys.argv[4] if len(sys.argv) > 4 else final if os.path.exists(final) else first_list
c = json.load(open(path)) if os.path.exists(path) else {}
items = c.get('items') or []
TEN = ('StringLiteral', 'Type', 'ArrayType', 'FunctionType', 'PointerType', 'VectorType', 'BinaryOperator', 'UnaryOperator', 'ConstantExpr', 'Value')
EIGHT = ('CallingConv', 'SyncScope', 'format', 'TargetOptions', 'isASCII', 'Module', 'isDigit', 'isHexDigit')
short = lambda x: str(x).replace(root + '/', '').replace(out + '/', 'OUT/')  # noqa: E731
cell = lambda x: short(x).replace('|', '\\|').replace('\n', ' ')  # noqa: E731
count = lambda i: (i.get('readers') or {}).get('count') or 0  # noqa: E731
place = lambda i: '%s:%s' % (short((i.get('place') or {}).get('file')), (i.get('place') or {}).get('line'))  # noqa: E731
full = lambda i, n=6000: '```json\n%s\n```' % short(json.dumps({k: v for k, v in i.items() if k != 'report'}, indent=1))[:n]  # noqa: E731
text = {}


def body(p):
    q = p if p.startswith('/') else root + '/' + p
    if q not in text:
        text[q] = open(q, 'rb').read() if os.path.isfile(q) else b''
    return text[q]


def overlay():
    """path -> (content id of the image's text, its spans), from the start of the overlay's dump."""
    got = sorted(glob.glob(out + '/store/overlays/*.ovly'), key=os.path.getmtime)
    if not got:
        return {}
    p = subprocess.Popen([sys.argv[3], 'dump', got[0]], stdout=subprocess.PIPE, env=dict(os.environ, SLIP_HARNESS='1'))
    buf, end = [], b''
    while b'"spellings"' not in end:
        x = p.stdout.read(1 << 20)
        if not x:
            break
        buf.append(x)
        end = (end[-20:] + x)
    p.kill()
    p.wait()
    t = b''.join(buf)
    k = t.index(b'[', t.index(b'"files"'))
    files = json.JSONDecoder().raw_decode(t[k:].decode())[0]
    return {f['path']: (f['post']['content'], f['spans']) for f in files if f.get('post')}


image = overlay()
post = {}


def both(p, lo):
    """(line in the source, line in the image, text of the image's line) of an offset in the image."""
    if p not in image:
        n = body(p).count(b'\n', 0, lo) + 1
        return n, n, row(p, n)
    if p not in post:
        post[p] = open('%s/store/blobs/%s' % (out, image[p][0]), 'rb').read()
    b, shift = post[p], 0
    pre = None
    for s in image[p][1]:
        if s['post_lo'] > lo:
            break
        if lo < s['post_hi']:
            pre = s['pre_lo']
            break
        shift = s['pre_hi'] - s['post_hi']
    pre = lo + shift if pre is None else pre
    a, z = b.rfind(b'\n', 0, lo) + 1, b.find(b'\n', lo)
    return body(p).count(b'\n', 0, pre) + 1, b.count(b'\n', 0, lo) + 1, b[a:z if z >= 0 else len(b)].decode(errors='replace').strip()[:200]


seen_line = {}


def at(p, lo):
    """The line in the source; the image's line is kept in seen_line."""
    n, m, t = both(p, lo)
    seen_line.setdefault((p, n), (m, t))
    return n


def row(p, n):
    k = body(p).split(b'\n')
    return k[n - 1].decode(errors='replace').strip()[:200] if 0 < n <= len(k) else ''


def source(p):
    f, n = (p or {}).get('file') or '', (p or {}).get('line')
    if not n or not body(f):
        return
    print('\n```cpp')
    for k in range(max(1, n - 2), n + 3):
        print('%s%5d  %s' % ('>' if k == n else ' ', k, row(f, k)))
    print('```')


names = {}
if os.path.exists(out + '/summary.json'):
    names = {u['observer']: short(u['main_path']) for u in json.load(open(out + '/summary.json')).get('units') or []}
who = lambda r: names.get(r, r[:12])  # noqa: E731

errors = []
lads = sorted(glob.glob(out + '/rounds/site-ladders-*.json'))
if lads:
    d = json.load(open(lads[-1]))
    ref = ((d.get('site_ladders') or d).get('blame') or [{}])[-1].get('refutations') or []
    for r in ref:
        e = r.get('evidence') or {}
        if r.get('reason') == 'diagnostic' and e.get('first') and r.get('reader'):
            s = [x for x in e.get('sites') or [] if x.get('path')]
            s = sorted(s, key=lambda x: x.get('kind') != 'Caret')[:1]
            m = str(e.get('message'))
            p = (s[0]['path'], at(s[0]['path'], s[0]['lo'])) if s else None
            k = re.match(r'(\S+?):(\d+):(\d+): (.*)', m, re.S)
            if k:
                m, p = k[4], (k[1], int(k[2]))
            errors.append((r['reader'], m, p))
else:
    ref = []
bad = {r['reader'] for r in ref if r.get('reason') == 'diagnostic' and r.get('reader')}
print('judgment file `%s`; images not parsed %d, with a first error %d; list `%s`, %d items' % (
    os.path.basename(lads[-1]) if lads else '-', len(bad), len({r for r, _, _ in errors}), os.path.basename(path), len(items)))


def family(title, test):
    hit = [x for x in errors if test(x[1])]
    print('\n%s: %d images by first error' % (title, len({r for r, _, _ in hit})))
    at_ = collections.Counter((m, p) for _, m, p in hit)
    for (m, p), n in at_.most_common(3):
        print('- %d images, `%s`: %s' % (n, '%s:%d' % (short(p[0]), p[1]) if p else '-', cell(m)[:200]))
        if p:
            print('  - the source: `%s`' % cell(row(*p)))
            if p in seen_line:
                print('  - the image, line %d: `%s`' % (seen_line[p][0], cell(seen_line[p][1])))
            print('  - one reader: `%s`' % min(who(r) for r, x, q in hit if (x, q) == (m, p)))


print('\n## 1. W1: a qualified name in a macro argument\n')
family('forward declaration with a nested name', lambda m: 'nested name specifier' in m)
family('a paste that makes no token', lambda m: 'pasting formed' in m)
two = sorted((i for i in items if i.get('kind') == 'place_read_two_ways'), key=lambda i: -count(i))
print('\n`place_read_two_ways`: %d items, roots %d, by file %s\n' % (len(two), sum(i.get('order') == 1 for i in two),
      dict(collections.Counter(short((i.get('place') or {}).get('file')) for i in two).most_common(12))))
for i in two[:5]:
    print('- %d readers, `%s`: `%s`; %s' % (count(i), place(i), cell(row((i.get('place') or {}).get('file') or '', (i.get('place') or {}).get('line') or 0)), cell(i.get('message'))[:300]))
if two:
    print('\n' + full(two[0]))

print('\n## 2. W2: a directive or qualifier that names `clang`\n')
family('expected namespace name', lambda m: 'expected namespace name' in m)
family("undeclared identifier 'clang'", lambda m: "undeclared identifier 'clang'" in m)
family("any other first error that names 'clang' alone", lambda m: re.search(r"'clang'", m) and "undeclared identifier 'clang'" not in m)

print('\n## 3. W3: the judgment over time\n')
log = open(out + '/rounds/run.log', errors='replace').read() if os.path.exists(out + '/rounds/run.log') else ''
ts = lambda m: int(m[1]) * 3600 + int(m[2]) * 60 + int(m[3])  # noqa: E731
begin = re.search(r'^(\d\d):(\d\d):(\d\d) slip: \[', log, re.M)
a = re.search(r'^(\d\d):(\d\d):(\d\d) slip: \[judgment 1\] start', log, re.M)
b = re.search(r'^(\d\d):(\d\d):(\d\d) slip: \[judgment 1\] (?:done|failed)', log, re.M)
if a and os.path.exists(out + '/samples.tsv'):
    lo = (ts(a) - ts(begin)) % 86400
    hi = (ts(b) - ts(begin)) % 86400 if b else 10 ** 9
    rows = [[int(x) for x in l.split('\t')] for l in open(out + '/samples.tsv') if l[:1].isdigit()]
    r = [x for x in rows if lo <= x[0] <= hi]
    print('judgment from minute %.1f to %s, %d samples' % (lo / 60, '%.1f' % (hi / 60) if b else 'the stop', len(r)))
    print('\n| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |\n|---|---|---|---|---|')
    for k in range(0, int((r[-1][0] - lo) / 120) + 1 if r else 0):
        v = [x for x in r if 120 * k <= x[0] - lo < 120 * (k + 1)]
        if v:
            print('| %d to %d | %.1f | %d | %.1f | %.1f |' % (2 * k, 2 * k + 2, sum(x[3] for x in v) / len(v), max(x[3] for x in v),
                                                          max(x[5] for x in v) / 1024, max(x[6] for x in v) / 1024))
    if r:
        print('\nworkers mean %.1f, most %d; largest worker (its own high-water mark) %.1f GiB; all processes %.1f GiB' % (
            sum(x[3] for x in r) / len(r), max(x[3] for x in r), max(x[5] for x in r) / 1024, max(x[6] for x in r) / 1024))
peaks = [int(x) for x in re.findall(r'\[judgment 1\] \w+ \S+: [\d.]+ s, cpu [\d.]+ s, peak (\d+) MiB', log)]
if peaks:
    peaks.sort()
    print('peak of one worker by the log: least %.1f, middle %.1f, most %.1f GiB (%d jobs)' % (
        peaks[0] / 1024, peaks[len(peaks) // 2] / 1024, peaks[-1] / 1024, len(peaks)))

print('\n## 4. W4: the list of the judgment beside the final list\n')
both = [json.load(open(p)) if os.path.exists(p) else None for p in (first_list, final)]
print('| | judgment 1 | final |\n|---|---|---|')
get = lambda d, f: '-' if d is None else f(d)  # noqa: E731
for title, f in (('items', lambda d: len(d['items'])), ('roots', lambda d: sum(i.get('order') == 1 for i in d['items'])),
                 ('conflicts', lambda d: d.get('conflict')), ('gaps', lambda d: d.get('gap')), ('classes', lambda d: '`%s`' % json.dumps(d.get('classes'))),
                 ('readers', lambda d: '`%s`' % json.dumps(d.get('readers')))):
    print('| %s | %s | %s |' % (title, get(both[0], f), get(both[1], f)))
if all(both):
    x, y = ({i['id'] for i in d['items']} for d in both)
    print('\nids only in the judgment\'s list %d, only in the final one %d' % (len(x - y), len(y - x)))
    for d, ids, t in ((both[0], x - y, 'judgment'), (both[1], y - x, 'final')):
        for i in [i for i in d['items'] if i['id'] in ids][:6]:
            print('- only in the %s list: %s / %s, order %s, %d readers, `%s`: %s' % (t, i['class'], i['kind'], i['order'], count(i), place(i), cell(i.get('message'))[:200]))
for p in (first_list, first_list[:-4] + 'txt', final, final[:-4] + 'txt'):
    print('- `%s`: %s' % (os.path.basename(p), '%d bytes' % os.path.getsize(p) if os.path.exists(p) else 'absent'))

print('\n## 5. The renamed names in the list\n')
for group, names_ in (('ten', TEN), ('eight of the first report', EIGHT)):
    for n in names_:
        q = re.compile(r"(?<![\w])(?:clang|llvm)::%s(?:_clang)?(?![\w:])|redefinition of '%s(?:_clang)?'|'%s_clang'" % (n, n, n))
        msg = [i for i in items if q.search(str(i.get('message') or i.get('causes')))]
        sub = [i for i in items if any(re.fullmatch(r'(?:clang|llvm)::%s(?:_clang)?' % n, str(e.get('name'))) and e.get('role') == 'subject' for e in i.get('entities') or [])]
        conf = [i for i in msg + sub if i.get('label') == 'conflict']
        print('- `%s` (%s): in the text of %d items, subject of %d, conflicts %d' % (n, group, len(msg), len(sub), len(conf)))
        if group == 'ten':
            for i in sorted({i['id']: i for i in conf or msg[:1]}.values(), key=lambda i: -count(i))[:3]:
                print('\n' + full(i) + '\n')
for f in ('steps.proposed', 'steps.next'):
    p = out + '/rounds/' + f
    k = open(p).read().split('\n') if os.path.exists(p) else []
    hit = [x for x in k if any(re.search(r'::%s(?:_clang)?(?!\w)' % n, x) for n in TEN + EIGHT)]
    print('\n`%s`: %s lines by first word %s; lines with a renamed name %d: %s' % (f, len([x for x in k if x.strip()]), dict(collections.Counter(x.split()[0] for x in k if x.strip())), len(hit), '; '.join('`%s`' % x for x in hit[:20])))

print('\n## 6. The 25 roots that block most readers\n')
roots = sorted((i for i in items if i.get('order') == 1), key=lambda i: (-count(i), str(i.get('message'))))
later = collections.Counter(i.get('after') for i in items if isinstance(i.get('after'), str))
print('| # | Readers | Later errors | Root | Place |\n|---|---|---|---|---|')
for n, i in enumerate(roots[:25], 1):
    print('| %d | %d | %d | %s / %s: %s | `%s` |' % (n, count(i), later[i.get('id')], i.get('class'), i.get('kind'), cell(i.get('message') or i.get('causes'))[:300], place(i)))
for n, i in enumerate(roots[:25], 1):
    print('\n### %d. %d readers, `%s`\n' % (n, count(i), place(i)))
    print(full(i))
    source(i.get('place'))

print('\n## 7. The 15 most frequent first errors\n')
form = collections.defaultdict(list)
for r, m, p in errors:
    form[m].append((r, p))
print('different texts %d\n\n| Images | First error | Its most frequent place | Images there | The line in the source | The line in the image | One reader |\n|---|---|---|---|---|---|---|' % len(form))
for m, v in sorted(form.items(), key=lambda x: -len(x[1]))[:15]:
    p, n = collections.Counter(x[1] for x in v).most_common(1)[0]
    print('| %d | %s | %s | %d | %s | %s | `%s` |' % (len(v), cell(m)[:260], '`%s:%d`' % (short(p[0]), p[1]) if p else '-', n,
          '`%s`' % cell(row(*p))[:140] if p and row(*p) else '-', '`%s`' % cell(seen_line[p][1])[:160] if p in seen_line else '-', min(who(r) for r, q in v if q == p)))
print('\nfirst errors by file of their place: ' + ', '.join('`%s` %d' % (short(f), n) for f, n in collections.Counter(p[0] if p else '-' for _, _, p in errors).most_common(12)))

print('\n## 8. `clang::subsumes`, SemaConcept.h:277\n')
sub = [i for i in items if 'SemaConcept.h' in str((i.get('place') or {}).get('file')) or 'subsumes' in str(i.get('message'))]
print('items at SemaConcept.h or that name `subsumes`: %d' % len(sub))
for i in sorted(sub, key=lambda i: -count(i))[:3]:
    print('\n' + full(i, 8000))
    source(i.get('place'))
rows_ = [r for r in ref if 'subsumes' in json.dumps(r) or 'SemaConcept.h' in json.dumps(r)]
print('\nrefutations that name it: %d, by reason %s' % (len(rows_), dict(collections.Counter(r.get('reason') for r in rows_))))
if rows_:
    print('\n```json\n%s\n```' % short(json.dumps(rows_[0], indent=1))[:4000])
