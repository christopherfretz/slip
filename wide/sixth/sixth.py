#!/usr/bin/env python3
"""What the brief of the sixth pass asks for beyond fourth.py and fifth.py.

    sixth.py OUT ROOT SLIP

1. images by first error beside the fifth pass; 2. every error stored, by text form; 3. the fields of the summary;
4. units whose digest is different; 5. refused readers by reason; 6. the list by class, kind and label.
"""
import io
import os
import sys

argv, keep = list(sys.argv), sys.stdout
sys.stdout = io.StringIO()
p4 = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../fourth/fourth.py')
exec(compile(open(p4).read(), p4, 'exec'))
sys.stdout = keep
print('## 1. Images by first error\n\n| First error | Fifth pass | This pass |\n|---|---|---|')
told = set()
for t, n, f in (
        ('`expected namespace name`', 624, lambda m, p: 'expected namespace name' in m),
        ('at `ASTMatchersMacros.h`', 116, lambda m, p: p and p[0].endswith('ASTMatchersMacros.h')),
        ("another that says `'clang'` is gone", 1, lambda m, p: "'clang'" in m),
        ('ambiguous', 1, lambda m, p: 'ambiguous' in m)):
    hit = {r for r, m, p in errors if f(m, p)} - told
    told |= hit
    print('| %s | %d | %d |' % (t, n, len(hit)))
print('| any other | 0 | %d |\n| images not parsed | 742 | %d |' % (len({r for r, _, _ in errors} - told), len(bad)))

print('\n## 2. Every stored error, by its text without the names\n\n| Errors | Images | Form | One text |\n|---|---|---|---|')
forms = collections.defaultdict(list)
for r in ref:
    if r.get('reason') == 'diagnostic':
        m = re.sub(r'^\S+?:\d+:\d+: ', '', str((r.get('evidence') or {}).get('message')))
        forms[re.sub(r"'[^']*'", "'…'", m)].append((r.get('reader'), m))
for k, v in sorted(forms.items(), key=lambda x: -len(x[1]))[:40]:
    print('| %d | %d | %s | %s |' % (len(v), len({r for r, _ in v}), cell(k)[:160], cell(v[0][1])[:200]))

summ = json.load(open(out + '/summary.json')) if os.path.exists(out + '/summary.json') else {}
print('\n## 3. Fields of the summary\n')


def find(d, k):
    if isinstance(d, dict):
        if k in d:
            yield d[k]
        for v in d.values():
            yield from find(v, k)
    elif isinstance(d, list):
        for v in d:
            yield from find(v, k)


for k in ('stay_roots_total', 'stay_followers_total', 'stay_roots', 'released_by_digest', 'digest_table', 'digest_unknown_reasons'):
    v = next(find(summ, k), 'absent')
    if k == 'released_by_digest' and isinstance(v, dict):
        v = {a: len(b) if isinstance(b, (list, dict)) else b for a, b in v.items()}
    print('- `%s`: `%s`' % (k, cell(json.dumps(v))[:1500]))

print('\n## 4. Units whose digest is different\n')
seen = 0
last = json.load(open(lads[-1])) if lads else {}
for r in ref:
    if 'digest' in str(r.get('reason')) or 'digest_different' in json.dumps(r)[:400]:
        seen += 1
        print('### %s, `%s`\n\n```json\n%s\n```\n' % (r.get('reason'), who(r.get('reader') or '?'), short(json.dumps(r, indent=1))[:6000]))
print('rows: %d' % seen)

print('\n## 5. Refutations by reason: readers, and those whose image parses\n\n| Reason | Rows | Readers | Of them, the image parses |\n|---|---|---|---|')
why = collections.defaultdict(list)
for r in ref:
    e = r.get('evidence') or {}
    why[str(r.get('reason')) + (': ' + str(e.get('verdict') or e.get('kind')) if r.get('reason') != 'diagnostic' else '')].append(r.get('reader'))
for k, v in sorted(why.items(), key=lambda x: -len(x[1])):
    print('| %s | %d | %d | %d |' % (cell(k), len(v), len(set(v)), len(set(v) - bad)))

print('\n## 6. The list\n\n| Items | Roots | Readers of the roots, most | Class | Kind | Label |\n|---|---|---|---|---|---|')
by = collections.defaultdict(list)
for i in items:
    by[i.get('class'), i.get('kind'), i.get('label')].append(i)
for k, v in sorted(by.items(), key=lambda x: -len(x[1])):
    rs = [i for i in v if i.get('order') == 1]
    print('| %d | %d | %d | %s | `%s` | %s |' % (len(v), len(rs), max(map(count, rs), default=0), *k))
