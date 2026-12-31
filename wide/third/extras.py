#!/usr/bin/env python3
"""What the brief of the third pass asks for and the older scripts do not print.

    extras.py OUT ROOT

1. every conflict of the list by name; whether a renamed name is still in one;
2. the four openings of the run before: written, or what the tool says, and the pins there;
3. `place_read_two_ways`: the count by file and the one with most readers in full;
4. readers refused although their image parses, by reason, with distinct readers;
5. images that do not parse: the 15 most frequent FIRST errors, by message with
   the names in quotes kept, one reader each.
"""
import collections
import json
import os
import re
import sys

out, root = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
c = json.load(open(out + '/rounds/conflicts.json'))
s = json.load(open(out + '/summary.json'))
items = c.get('items') or []
short = lambda x: str(x).replace(root + '/', '').replace(out + '/', 'OUT/')  # noqa: E731
cell = lambda x: short(x).replace('|', '\\|').replace('\n', ' ')  # noqa: E731
count = lambda i: (i.get('readers') or {}).get('count') or 0  # noqa: E731
place = lambda i: '%s:%s' % (short((i.get('place') or {}).get('file')), (i.get('place') or {}).get('line'))  # noqa: E731
RENAMED = ('CallingConv', 'SyncScope', 'format', 'TargetOptions', 'isASCII', 'Module', 'isDigit', 'isHexDigit')
OPENINGS = ('AST/ASTFwd.h', 17), ('AST/Type.h', 111), ('UncheckedOptionalAccessModel.cpp', 38), ('FlowSensitive/SolverTest.h', 17)
text = {}


def line_of(p, lo):
    if p not in text:
        text[p] = open(p, 'rb').read() if os.path.exists(p) else b''
    return '%s:%d' % (short(p), text[p].count(b'\n', 0, lo) + 1)


print('## Conflicts, each named\n')
conf = [i for i in items if i.get('label') == 'conflict']
print('| Readers | Order | Class / kind | Text | Place | Entities |\n|---|---|---|---|---|---|')
for i in sorted(conf, key=lambda i: -count(i)):
    print('| %d | %s | %s / %s | %s | `%s` | %s |' % (count(i), i.get('order'), i.get('class'), i.get('kind'),
          cell(i.get('message') or i.get('causes'))[:300], place(i),
          cell(', '.join(dict.fromkeys(str(e.get('name')) for e in i.get('entities') or [])))[:240]))
bad = [(n, i) for n in RENAMED for i in conf
       if re.search(r'(?<![\w])(clang|llvm)::%s(?![\w])|redefinition of \'%s\'' % (n, n), json.dumps(i.get('message') or i.get('causes')))]
print('\nconflicts that name a renamed name: %d' % len(bad))
for n, i in bad:
    print('\n`%s`:\n```json\n%s\n```' % (n, short(json.dumps({k: v for k, v in i.items() if k != 'report'}, indent=1))[:4000]))

print('\n## The four openings\n')
last = (s.get('rounds') or [{}])[-1]
lad = last.get('site_ladders') or {}
said = collections.defaultdict(list)
for o in (lad.get('judged_control') or {}).get('openings_not_written') or []:
    said[line_of(o['path'], o['lo'])].append((o['said'], [m['name'] for m in o['movers']]))
pins = collections.defaultdict(lambda: collections.defaultdict(set))
for r in lad.get('unwritten_openings') or []:
    for u in r['units']:
        o = u.get('opening') or {}
        if o.get('path'):
            pins[line_of(o['path'], o['lo'])][u.get('reason')].add(u['key'])
for f, n in OPENINGS:
    at = '%s:%d' % (f, n)
    now = [x for k, v in said.items() if k.endswith(at) for x in v]
    p = {a: len(b) for k, v in pins.items() if k.endswith(at) for a, b in v.items()}
    print('- `%s`: %s; pins it gave in any plan round: %s' % (at, '; '.join('NOT written, `%s`, %d movers (%s)' % (
        a, len(b), ', '.join('`%s`' % x for x in b[:4])) for a, b in now) or 'not among the unwritten openings of the last plan', p or 'none'))
rest = {k: v for k, v in said.items() if not any(k.endswith('%s:%d' % o) for o in OPENINGS)}
print('- other openings not written: %d' % len(rest))
for k, v in rest.items():
    for a, b in v:
        print('  - `%s`: `%s`, %d movers: %s' % (k, a, len(b), ', '.join('`%s`' % x for x in b[:4])))

print('\n## `place_read_two_ways`\n')
two = [i for i in items if i.get('kind') == 'place_read_two_ways']
print('%d items, by file: %s' % (len(two), dict(collections.Counter(short((i.get('place') or {}).get('file')) for i in two).most_common(8))))
if two:
    print('\n```json\n%s\n```' % short(json.dumps({k: v for k, v in max(two, key=count).items() if k != 'report'}, indent=1))[:5000])

print('\n## Readers refused, the image parses\n')
main = {u['observer']: u['main_path'] for u in s.get('units') or []}
ref = ((lad.get('blame') or [{}])[-1]).get('refutations') or []
notparsed = {r['reader'] for r in ref if r.get('reason') == 'diagnostic'}
by = collections.defaultdict(set)
for r in ref:
    if r['reader'] not in notparsed:
        e = r.get('evidence') or {}
        by['%s: %s' % (r.get('reason'), e.get('kind') or e.get('reason') or e.get('said') or '-')].add(r['reader'])
print('distinct readers: %d\n\n| Readers | Reason | One reader |\n|---|---|---|' % len(set().union(*by.values()) if by else ()))
for k, v in sorted(by.items(), key=lambda x: -len(x[1])):
    print('| %d | %s | `%s` |' % (len(v), cell(k)[:200], short(main.get(min(v), min(v)))))

print('\n## The 15 most frequent first errors\n')
form, lack = collections.defaultdict(list), set(notparsed)
for r in ref:
    e = r.get('evidence') or {}
    if r.get('reason') == 'diagnostic' and e.get('first') and r['reader'] in lack:
        lack.discard(r['reader'])
        p = (e.get('sites') or [{}])[0]
        form[e.get('message')].append((r['reader'], line_of(p['path'], p['lo']) if p.get('path') else '-'))
print('images not parsed %d, of them with a named first error %d, different texts %d\n' % (len(notparsed), len(notparsed) - len(lack), len(form)))
print('| Images | First error | Most frequent place (near, not exact) | One reader |\n|---|---|---|---|')
for m, v in sorted(form.items(), key=lambda x: -len(x[1]))[:15]:
    w = collections.Counter(x[1] for x in v).most_common(1)[0]
    print('| %d | %s | `%s` (%d) | `%s` |' % (len(v), cell(m)[:300], w[0], w[1], short(main.get(v[0][0], v[0][0]))))
