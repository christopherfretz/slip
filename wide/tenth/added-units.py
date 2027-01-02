#!/usr/bin/env python3
"""Units that declare the library's names: one for each directory of LLVM's public headers, and one for a private header.

    added-units.py ROOT SLIP WORK OUT.json TABLE.md     (ROOT: what make-wide.sh made; WORK: a new directory)

A run finds a clash only with a name that some unit of its database declares. So for each directory below
src/llvm/include/llvm there is a file ROOT/wide/see-<Dir>.cpp, outside the owned directories, that only has `#include` lines. Its
command is that of one unit of the library of the same name (lib/<Dir>, or the nearest directory above it that has one, or
lib/Support), as the run's own database has commands: -std=gnu++23, libstdc++ 13, without -fno-lifetime-dse.

1. Each header alone, as a unit of its own, through `slip parse`. One that does not parse is dropped and listed.
2. The headers of a directory together. Where that does not parse: the shortest beginning of the list that fails is searched
   by halving, its last header is dropped and listed, and again, until the unit parses.
3. A header that failed alone may only need its neighbours before it: each is tried at the end of its directory's unit, and
   stays there if that parses (again all together, with step 2's search).
OUT.json gets the added units (to be appended to the run's database), TABLE.md the table.
"""
import json
import os
import re
import shlex
import subprocess
import sys

root, slip, work, out, table = (os.path.realpath(x) for x in sys.argv[1:6])
inc, lib = root + '/src/llvm/include', root + '/src/llvm/lib'
PRIVATE = [('private-Interpreter', 'ExecutionEngine/Interpreter', lib + '/ExecutionEngine/Interpreter/Interpreter.h')]
GCC = '--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13'
os.makedirs(work)

by_dir = {}
for e in sorted(json.load(open(os.path.join(root, 'build', 'compile_commands.json'))), key=lambda e: e['file']):
    if e['file'].startswith(lib + '/') and e['file'].endswith('.cpp'):
        by_dir.setdefault(os.path.dirname(e['file'])[len(lib) + 1:], e)


def unit(d, path, name):
    """The entry for the source `path`, with the command of a unit of lib/<d>."""
    while d and d not in by_dir:
        d = os.path.dirname(d)
    e = by_dir[d or 'Support']
    a = [x for x in shlex.split(e['command']) if x != '-fno-lifetime-dse']
    a = ['-std=gnu++23' if x.startswith('-std=') else x for x in a]
    a.insert(1, GCC)
    a[a.index('-o') + 1] = name + '.cpp.o'
    a[-1] = path
    return {'directory': e['directory'], 'arguments': a, 'file': path, 'output': 'wide/%s.cpp.o' % name}, d or 'Support'


turn = 0


def parse(entries):
    """{source: first error line} of those that `slip parse` does not take."""
    global turn
    turn += 1
    db, store = '%s/db.%d.json' % (work, turn), '%s/store.%d' % (work, turn)
    json.dump(entries, open(db, 'w'), indent=0)
    p = subprocess.run(['bash', '-c', 'tm_build "$@"', '_', slip, 'parse', '--db', db, '--store', store],
                       capture_output=True, text=True, errors='replace', env=dict(os.environ, SLIP_HARNESS='1'))
    open('%s/err.%d' % (work, turn), 'w').write(p.stdout + '\n' + p.stderr)
    bad = {}
    for x in p.stderr.split('\n'):
        if re.match('slip: (diagnosed|rejected|failed|crashed|timed out|lost|killed)', x):
            for f in re.findall(r'(/\S+?\.cpp)(?=[:\s]|$)', x):
                bad.setdefault(f, x.split(f, 1)[1].strip(': ')[:200])
    known = {e['file'] for e in entries}
    bad = {f: v for f, v in bad.items() if f in known}
    if p.returncode and not bad:
        sys.exit('slip parse: exit %d and no unit named, see %s/err.%d' % (p.returncode, work, turn))
    print('turn %d: %d units, %d do not parse (exit %d)' % (turn, len(entries), len(bad), p.returncode), flush=True)
    return bad


dirs = {}
for d, _, fs in os.walk(inc + '/llvm'):
    for f in fs:
        if f.endswith('.h'):
            dirs.setdefault(os.path.relpath(d, inc + '/llvm'), []).append(os.path.relpath(os.path.join(d, f), inc))
group = {('see-' + ('Top' if d == '.' else d.replace('/', '-'))): ('IR' if d == '.' else d, sorted(h)) for d, h in dirs.items()}
for n, d, h in PRIVATE:
    group['see-' + n] = (d, [h])
text = lambda hs: ''.join('#include "%s"\n' % h for h in hs)  # noqa: E731

os.makedirs(work + '/one')
single, which = [], {}
for g, (d, hs) in sorted(group.items()):
    for i, h in enumerate(hs):
        name = '%s.%d' % (g, i)
        p = '%s/one/%s.cpp' % (work, name)
        open(p, 'w').write(text([h]))
        single.append(unit(d, p, name)[0])
        which[p] = (g, h)
drop = {}
for p, why in parse(single).items():
    drop[which[p]] = ('alone', why)
keep = {g: [h for h in hs if (g, h) not in drop] for g, (d, hs) in group.items()}


def source(g):
    return '%s/wide/%s.cpp' % (root, g)


def entry(g, hs, path=None, name=None):
    path = path or source(g)
    open(path, 'w').write(text(hs))
    return unit(group[g][0], path, name or g)[0]


os.makedirs(work + '/some')


def settle(groups):
    """Parses these units; while one fails, drops the header at which it does."""
    bad = parse([entry(g, keep[g]) for g in sorted(groups) if keep[g]])
    todo = {g: bad[source(g)] for g in groups if source(g) in bad}
    while todo:
        todo = narrow(todo)


def narrow(todo):
    low, high, why = {g: 0 for g in todo}, {g: len(keep[g]) for g in todo}, dict(todo)
    while any(high[g] - low[g] > 1 for g in todo):  # the first `low` headers parse together, the first `high` do not
        tried = {}
        for g in todo:
            if high[g] - low[g] > 1:
                m = (low[g] + high[g]) // 2
                n = '%s.%d.%d' % (g, turn, m)
                tried[g] = (m, entry(g, keep[g][:m], '%s/some/%s.cpp' % (work, n), n))
        r = parse([e for _, e in tried.values()])
        for g, (m, e) in tried.items():
            if e['file'] in r:
                high[g], why[g] = m, r[e['file']]
            else:
                low[g] = m
    for g in todo:
        h = keep[g].pop(high[g] - 1)
        drop[g, h] = ('with those before it', why[g])
    bad = parse([entry(g, keep[g]) for g in sorted(todo) if keep[g]])
    return {g: bad[source(g)] for g in todo if source(g) in bad}


settle(keep)
late = []
for g, h in sorted(drop):
    if drop[g, h][0] == 'alone':
        n = '%s.late.%d' % (g, len(late))
        late.append((g, h, entry(g, keep[g] + [h], '%s/some/%s.cpp' % (work, n), n)))
r = parse([e for _, _, e in late]) if late else {}
back = [(g, h) for g, h, e in late if e['file'] not in r]
for g, h, e in late:
    if e['file'] in r:
        drop[g, h] = ('alone, and after the others of its directory', r[e['file']])
for g, h in back:
    del drop[g, h]
    keep[g].append(h)
if back:
    settle({g for g, _ in back})
print('headers that parse only after their neighbours: %d' % len(back))

units = [entry(g, keep[g]) for g in sorted(keep) if keep[g]]
json.dump(units, open(out, 'w'), indent=0)
clean = lambda s: s.replace(root + '/', '').replace(work + '/', '').replace('|', '\\|').replace('`', "'")  # noqa: E731
with open(table, 'w') as f:
    total = sum(len(h) for _, h in group.values())
    f.write('# The added units\n\n%d units, %d headers included, %d dropped, of %d.\n\n' % (
        len(units), sum(map(len, keep.values())), len(drop), total))
    f.write('| Unit | Headers included | Dropped | Command of |\n|---|---:|---:|---|\n')
    for g in sorted(group):
        f.write('| `%s.cpp` | %d | %d | `lib/%s` |\n' % (
            g, len(keep[g]), sum(k[0] == g for k in drop), unit(group[g][0], '/x.cpp', 'x')[1]))
    f.write('\n## The dropped headers\n\n| Header | Does not parse | First error |\n|---|---|---|\n')
    for (g, h), (how, why) in sorted(drop.items(), key=lambda x: x[0][1]):
        f.write('| `%s` | %s | %s |\n' % (clean(h), how, clean(why)))
print('added units: %d, headers %d, dropped %d' % (len(units), sum(map(len, keep.values())), len(drop)))
