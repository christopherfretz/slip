#!/usr/bin/env python3
"""built.py BUILD LOG BEGAN [PART]: which objects of clang were built, from a log of `make -k --output-sync=target`.

Counted: the C++ and C commands of the build folder whose output is below tools/clang, without the TableGen tools; PART `tests`
takes those of the unit tests, else they are left out. Built: the object is there and not older than BEGAN. Then the objects that
failed (a command was run and ended with an error), by their first error text, and the links that failed.
"""
import collections
import json
import os
import re
import sys

build, log, began = sys.argv[1], open(sys.argv[2], errors='replace').read().split('\n'), float(open(sys.argv[3]).read())
tests = len(sys.argv) > 4
want = {}
for e in json.load(open(build + '/compile_commands.json')):
    o = e.get('output') or ''
    if o.startswith('tools/clang/') and '/utils/TableGen/' not in o and (o.startswith('tools/clang/unittests/') == tests):
        want[o] = os.path.relpath(e['file'], os.path.dirname(build))
ok = {o for o in want if os.path.exists(build + '/' + o) and os.path.getmtime(build + '/' + o) >= began - 1}
failed, links, first, undefined, doubled = {}, [], None, collections.Counter(), collections.Counter()
for line in log:
    m = re.match(r'make\S*: \*\*\* \[.*?: (\S+)\] (?:Error|Killed|Terminated)(.*)', line)
    if m:
        if m[1].endswith('.o'):
            failed[m[1]] = first or ('?', 'no error text')
        elif not m[1].endswith(('/all', '/rule')):
            links.append((m[1], first))
        first = None
        continue
    m = re.match(r'(\S+?:\d+):\d+: (?:fatal )?error: (.*)', line)
    if m and not first:
        first = (os.path.relpath(m[1], os.path.dirname(build)) if m[1].startswith('/') else m[1], m[2])
    m = re.search(r'undefined reference to `(.*)\'', line)
    if m:
        undefined[m[1]] += 1
        first = first or ('link', line[-300:])
    m = re.search(r'multiple definition of `(.*?)\'', line)
    if m:
        doubled[m[1]] += 1
        first = first or ('link', line[-300:])
mine = {o: f for o, f in failed.items() if o in want}
print('objects %d, built %d, failed %d, not tried %d; failed outside clang %d' % (
    len(want), len(ok), len(mine), len(set(want) - ok - set(mine)), len(failed) - len(mine)))
by = collections.defaultdict(list)
for o, (at, text) in failed.items():
    by[re.sub(r'\b\d+\b', 'N', text)].append((want.get(o, o), at, text))
print('\n| Objects | First error | Example | At |\n|---|---|---|---|')
for _, v in sorted(by.items(), key=lambda x: -len(x[1])):
    print('| %d | `%s` | `%s` | `%s` |' % (len(v), v[0][2][:300].replace('|', '\\|'), v[0][0], v[0][1]))
print('\nlinks and other targets that failed: %d' % len(links))
for t, f in links:
    print('- `%s`: %s' % (t, (f[1][:300] if f else 'no error text')))
for name, c in (('undefined symbols', undefined), ('symbols defined twice', doubled)):
    print('\n%s: %d' % (name, len(c)))
    for s, n in c.most_common(60):
        print('- %d `%s`' % (n, s[:200]))
