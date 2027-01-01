#!/usr/bin/env python3
"""Writes the new name at the places that Slip's own map found, for some of the ten names.

    apply-names.py CLAIMS.json NAMES OLD_ROOT ROOT COMMIT NAME...  --part slip|hand [--log FILE]

CLAIMS.json is from claims.py, NAMES the file of `rename` lines, OLD_ROOT the
tree that run read, ROOT a git tree whose COMMIT has the same files. Files of
ROOT may have other edits since COMMIT: a place is found again by its line's
text, so those edits must not touch the same token.
`--part slip` writes the places by Slip's map, `--part hand` those in a macro's
body, and the name's line in NodeNames.h; only this part is logged.

  by Slip's map   a place every reader would replace
  macro body      a place Slip refuses with `macro_body`: the same one token, hand edit
  list entry      a place that Slip would replace, but where the macro also pastes
                  the argument: NOT written, CLANG_NODE_NAME gives the class there
"""
import collections
import bisect
import json
import re
import subprocess
import sys

argv = sys.argv[1:]
log, i = None, argv.index('--part')
part = argv[i + 1]
del argv[i:i + 2]
if '--log' in argv:
    i = argv.index('--log')
    log = open(argv[i + 1], 'a')
    del argv[i:i + 2]
claims, names, old_root, root, commit, want = argv[0], argv[1], argv[2], argv[3], argv[4], argv[5:]
lines = [x.split() for x in open(names) if x.startswith('rename ')]
# The macros of the node lists, and those that take a node's name and paste it.
LIST_FILES = ('/StmtNodes.inc', '/TypeNodes.inc', '/StmtDataCollectors.inc')
PASTE = {'DEF_TRAVERSE_STMT', 'DEF_TRAVERSE_TYPE', 'DEF_TRAVERSE_TYPELOC', 'KIND_TO_KIND_ID', 'SKIP'}
edits, count, files = collections.defaultdict(dict), collections.Counter(), collections.defaultdict(set)
for i, f, lo, hi, cs in json.load(open(claims)):
    old, new = lines[i][1].split('::')[-1], lines[i][2]
    if old not in want:
        continue
    rel = f[len(old_root.rstrip('/')) + 1:]
    how = {(c[0], c[1]) for c in cs}
    macros = {json.loads(c[3])['name'] for c in cs if c[3]}
    if ('refuse', 'macro_body') in how:
        kind = 'macro body'
    elif any(s == 'replace' for s, _ in how):
        kind = 'list entry' if rel.endswith(LIST_FILES) or macros & PASTE else "by Slip's map"
        if {s for s, _ in how} != {'replace'}:
            print('readers disagree: %s %s' % (rel, sorted(how)))
    else:
        continue
    count[old, kind] += 1
    files[old, kind].add(rel)
    if kind == {'slip': "by Slip's map", 'hand': 'macro body'}[part]:
        edits[rel][lo] = (hi, old, new, kind)
    if log and part == 'hand' and kind != "by Slip's map":
        text = subprocess.run(['git', '-C', root, 'show', '%s:%s' % (commit, rel)], capture_output=True, check=True).stdout
        log.write('%s:%d\t%s\t%s\n' % (rel, text.count(b'\n', 0, lo) + 1, old, kind))
for rel, places in sorted(edits.items()):
    was = subprocess.run(['git', '-C', root, 'show', '%s:%s' % (commit, rel)], capture_output=True, check=True).stdout
    now = open(root + '/' + rel, 'rb').read()
    a, b = was.split(b'\n'), now.split(b'\n')
    # Lines added above (an #include) move a place down; a place's n-th occurrence on its line stays the n-th.
    shift, out = len(b) - len(a), list(b)
    first = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), len(a)) if shift else len(a)
    starts, at = [], 0
    for x in a:
        starts.append(at)
        at += len(x) + 1
    by_line = collections.defaultdict(list)
    for lo, e in places.items():
        by_line[bisect.bisect_right(starts, lo) - 1].append((lo, e))
    for n, es in by_line.items():
        line = a[n]
        m = n if n < first else n + shift
        todo = collections.defaultdict(set)
        for lo, (hi, old, new, kind) in es:
            assert was[lo:hi] == old.encode(), (rel, lo, was[lo:hi], old)
            token = re.compile(rb'(?<!\w)%s(?:_clang)?(?!\w)' % old.encode())
            k = [x.start() for x in token.finditer(line)].index(lo - starts[n])
            todo[old, new].add((k, len(token.findall(line))))
        for (old, new), ks in todo.items():
            token = re.compile(rb'(?<!\w)%s(?:_clang)?(?!\w)' % old.encode())
            total = {t for _, t in ks}.pop()
            assert len(token.findall(out[m])) == total, (rel, n + 1, line, out[m])
            pick, k = {x for x, _ in ks}, iter(range(total))
            out[m] = token.sub(lambda x: new.encode() if next(k) in pick else x[0], out[m])
    open(root + '/' + rel, 'wb').write(b'\n'.join(out))
if part == 'hand':
    p = root + '/src/clang/include/clang/Basic/NodeNames.h'
    for old in want:
        if (old, 'list entry') in count:
            s = open(p).read()
            key = '#define CLANG_NODE_NAME_2('
            open(p, 'w').write(s.replace(key, '#define CLANG_NODE_IS_%s ~, %s_clang\n%s' % (old, old, key), 1))
for k in sorted(count):
    print('%-16s %-14s %5d places in %4d files' % (*k, count[k], len(files[k])))
