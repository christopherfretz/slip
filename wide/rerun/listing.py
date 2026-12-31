#!/usr/bin/env python3
"""What wide/all/blocking.py does not print of a run with a list, from its own files.

    listing.py OUT ROOT      ROOT: the folder of the stand-in

1. the counts of the list; items by label, class and kind;
2. the places that ended or stretched the old run (Registry.cpp:75, ASTFwd.h:17,
   Attr.h:35): items there, openings not written there, pins that name them; and
   every item of the kind `place_read_two_ways` (10 in full);
3. the pins by the plan they came before, and by opening;
4. the readers not accepted, by the pass's own words for each, and by the reasons
   of their refutations (distinct readers);
5. images that do not parse: the first error of each reader, the 10 most
   frequent with one example each;
6. the stayers by rule beside the old run's.
Needs OUT/rounds/conflicts.json and OUT/summary.json; without a list, parts 3
and 6 are printed from the summary alone.
"""
import collections
import json
import os
import re
import sys

out, root = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
s = json.load(open(out + '/summary.json'))
path = out + '/rounds/conflicts.json'
c = json.load(open(path)) if os.path.exists(path) else {}
items = c.get('items') or []
short = lambda x: str(x).replace(root + '/', '').replace(out + '/', 'OUT/')  # noqa: E731
count = lambda i: (i.get('readers') or {}).get('count') or 0  # noqa: E731
cell = lambda x: short(x).replace('|', '\\|').replace('\n', ' ')  # noqa: E731
last = (s.get('rounds') or [{}])[-1]
ladders = last.get('site_ladders') or {}
control = ladders.get('judged_control') or {}
lines = {}


def line_of(p, lo):
    if p not in lines:
        try:
            lines[p] = open(p, 'rb').read()
        except OSError:
            lines[p] = b''
    return '%s:%d' % (short(p), lines[p].count(b'\n', 0, lo) + 1)


print('## The list\n')
roots = [i for i in items if i.get('order') == 1]
print('items %d, roots %d, conflicts %s, gaps %s, classes `%s`' % (
    len(items), len(roots), c.get('conflict'), c.get('gap'), json.dumps(c.get('classes'))))
print('\nreaders `%s`; tool gaps %s' % (json.dumps(c.get('readers')), len(c.get('tool_gaps') or [])))
t = collections.defaultdict(list)
for i in items:
    t[(i.get('label'), i.get('class'), i.get('kind'))].append(i)
print('\n| Items | Roots | Most readers of one item | Label / class / kind |\n|---|---|---|---|')
for k, v in sorted(t.items(), key=lambda x: -len(x[1])):
    print('| %d | %d | %d | %s |' % (len(v), sum(i.get('order') == 1 for i in v), max(map(count, v)), ' / '.join(map(str, k))))

print('\n## The places of the old run\n')
NAMED = ('ASTMatchers/Dynamic/Registry.cpp', 75), ('AST/ASTFwd.h', 17), ('AST/Attr.h', 35)
openings = collections.defaultdict(list)
for o in control.get('openings_not_written') or []:
    openings[line_of(o['path'], o['lo'])].append((o['said'], [m['name'] for m in o['movers']]))
for name, line in NAMED:
    at = '%s:%d' % (name, line)
    here = [i for i in items if ((i.get('place') or {}).get('file') or '').endswith(name)]
    exact = [i for i in here if i['place'].get('line') == line]
    o = [x for k, v in openings.items() if k.endswith(at) for x in v]
    print('- `%s`: %d items at the line, %d in the file; opening not written: %s' % (
        at, len(exact), len(here), ', '.join('%s with %d movers' % (a, len(b)) for a, b in o) or 'no'))
    for i in exact[:3]:
        print('  - %s / %s, order %s, %d readers: %s' % (i['class'], i['kind'], i['order'], count(i), short(i.get('message'))[:300]))
two = [i for i in items if i.get('kind') == 'place_read_two_ways']
print('\n`place_read_two_ways`: %d items\n' % len(two))
for i in two[:10]:
    print('```json\n%s\n```' % short(json.dumps({k: v for k, v in i.items() if k != 'report'}, indent=1)))
print('\nOpenings not written at the end: %d\n' % sum(map(len, openings.values())))
for k, v in sorted(openings.items(), key=lambda x: -len(x[1][0][1])):
    for said, movers in v:
        print('- `%s` %s, %d: %s' % (k, said, len(movers), ', '.join('`%s`' % m for m in movers[:3])))

print('\n## Pins by the plan they came before\n')
print('| Before plan | New pins | Why |\n|---|---|---|')
for h in control.get('holds') or []:
    print('| %s | %d | %s |' % (h['plan'], len(h['keys']), dict(collections.Counter(k.get('why') for k in h['keys']))))
print('\n| Map round | Opening | Said | New pins |\n|---|---|---|---|')
seen = set()
for r in ladders.get('unwritten_openings') or []:
    n = collections.Counter()
    for u in r['units']:
        if u['key'] not in seen:
            seen.add(u['key'])
            o = u.get('opening') or {}
            n[(line_of(o['path'], o['lo']) if o.get('path') else '-', u.get('reason'))] += 1
    for (where, said), k in n.most_common():
        print('| %s | `%s` | %s | %d |' % (r['map_round'], where, said, k))

print('\n## Readers not accepted\n')
words = collections.Counter(u.get('reasons') for u in control.get('unverified') or [])
print('| Readers | The pass says |\n|---|---|')
for k, n in words.most_common(40):
    print('| %d | %s |' % (n, cell(k)[:300]))
by, first = collections.defaultdict(set), {}
blame = ladders.get('blame') or []
for r in (blame[-1].get('refutations') or [] if blame else []):
    e = r.get('evidence') or {}
    what = r.get('reason')
    if what != 'diagnostic':
        what = '%s: %s' % (what, e.get('kind') or e.get('reason') or e.get('said') or '-')
    elif e.get('first'):
        first.setdefault(r['reader'], e)
    by[what].add(r['reader'])
print('\n| Distinct readers | Refuted by |\n|---|---|')
for k, v in sorted(by.items(), key=lambda x: -len(x[1]))[:40]:
    print('| %d | %s |' % (len(v), cell(k)[:300]))

print('\n## Images that do not parse\n')
main = {u['observer']: u['main_path'] for u in s.get('units') or []}
print('readers with an error %d, with a first error named %d\n' % (len(by.get('diagnostic', ())), len(first)))
form = collections.defaultdict(list)
for reader, e in first.items():
    p = (e.get('sites') or [{}])[0]
    form[(e.get('message'), line_of(p['path'], p['lo']) if p.get('path') else '-')].append(reader)
print('| Readers | First error | Place (line counted at the image\'s offset in the source: near, not exact) | One reader |\n|---|---|---|---|')
for (m, where), v in sorted(form.items(), key=lambda x: -len(x[1]))[:10]:
    print('| %d | %s | `%s` | `%s` |' % (len(v), cell(m)[:300], where, short(main.get(v[0], v[0]))))

print('\n## Stayers by rule\n')
OLD = {'S6:pin': 486, 'S7:dependent_to_primary': 377, 'S7:primary_to_dependent': 115, 'PhysicalFriend:physical_friend': 85,
       'S2:member': 8, 'S2:declared_only': 2, '-:abandoned': 13303}
now = (s.get('stayer_census') or {}).get('by_rule') or {}
print('| Rule | This run | Old run |\n|---|---|---|')
for k in sorted(set(OLD) | set(now), key=lambda k: -max(OLD.get(k, 0), now.get(k, 0))):
    print('| %s | %d | %d |' % (k, now.get(k, 0), OLD.get(k, 0)))
print('| all but `-:abandoned` | %d | 1073 |' % sum(n for k, n in now.items() if k != '-:abandoned'))
