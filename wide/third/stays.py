#!/usr/bin/env python3
"""The stays of each fold, and who drags whom, from OUT/store/stay-explain.<round>.

    stays.py OUT ROOT

For each fold: stayers by rule and arm; the ends of the recorded `via=` paths
(an entity that stays by a rule of its own) with the number of followers each
holds; and whether the named classes stay. The fold records for a follower the
FIRST path it found, no more. Without a stay-explain file for a fold, that
fold is not in the table.
"""
import collections
import glob
import os
import re
import sys

out, root = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
NAMED = ('clang::IncrementalParser', 'clang::Value', 'clang::ReplCodeCompleter', 'clang::ASTContext', 'clang::SourceLocation',
         'clang::Type', 'clang::Expr', 'clang::Stmt', 'clang::Decl', 'clang::Redeclarable')
files = glob.glob(out + '/store/**/stay-explain.*', recursive=True)
files.sort(key=lambda p: (os.path.getmtime(p), int(re.search(r'(\d+)$', p)[1])))
print('stay-explain files: %d' % len(files))
for path in files:
    rows, other, gave_up = {}, collections.Counter(), 0
    for line in open(path, errors='replace'):
        c = line.rstrip('\n').split('\t')
        if len(c) < 6 or not c[4].startswith('via='):
            other[c[0]] += 1
            continue
        rule, arm, name, key, via, at = c[:6]
        # Only a follower's `via` is a tie; an S2 stay lists its own members there.
        ties = [x.rsplit('=', 1)[-1] for x in via.split(':', 1)[1].split(';') if x] if rule in ('S7', 'PhysicalFriend') else []
        if rule == '-':  # no stay: a mover that the end of the run gave up
            gave_up += 1
            continue
        rows[key] = (rule, re.sub(r'\[.*', '', arm), name, ties, at.replace(root + '/', ''))
    print('\n## `%s`: %d entities stay, %d movers given up at the end%s\n' % (os.path.basename(path), len(rows), gave_up, ', other lines %s' % dict(other) if other else ''))
    by = collections.Counter((r[0], r[1]) for r in rows.values())
    print('| Entities | Rule | Arm |\n|---|---|---|')
    for (a, b), n in by.most_common():
        print('| %d | %s | %s |' % (n, a, b))

    def end(key):
        seen = set()
        while key in rows and rows[key][3] and key not in seen:
            seen.add(key)
            key = rows[key][3][0]
        return key
    held = collections.Counter()
    for k in rows:
        e = end(k)
        if e != k:
            held[e] += 1
    print('\nstay by a rule of their own: %d; followers: %d\n' % (sum(end(k) == k for k in rows), sum(held.values())))
    print('| Followers | Root | Rule | Place |\n|---|---|---|---|')
    for k, n in held.most_common(15):
        r = rows.get(k)
        print('| %d | `%s` | %s | %s |' % (n, r[2] if r else k, '%s:%s' % r[:2] if r else 'not a stayer', r[4] if r else '-'))
    names = {r[2]: r for r in rows.values()}
    print('\nnamed classes: ' + '; '.join('%s %s' % (n, 'stays (%s:%s)' % names[n][:2] if n in names else 'moves or is not listed') for n in NAMED))
    pins = collections.Counter(r[4] for r in rows.values() if r[0] == 'S6')
    print('pins by place: ' + (', '.join('`%s` %d' % x for x in pins.most_common(8)) or 'none'))
