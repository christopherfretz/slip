#!/usr/bin/env python3
"""Hand edits of old names in code that only a build with assertions compiles, from the errors of gcc-all.sh or gcc-check.py with -UNDEBUG.

    left-edits.py ROOT ERRORS LOG NAME...    ERRORS: lines with `path:line:column: error: 'NAME' ...`; LOG gets `file:line<TAB>name`, appended

Only the token NAME exactly at the place of an error is written, as NAME_clang.
"""
import collections
import re
import sys

root, errors, log, want = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
places = collections.defaultdict(set)
for x in open(errors, errors='replace'):
    m = re.match(r'\s*(\S+?):(\d+):(\d+): error: [‘\'](\w+)[’\']', x)
    if m and m[4] in want:
        places[m[1]].add((int(m[2]), int(m[3]), m[4]))
n = 0
with open(log, 'a') as out:
    for f, ps in sorted(places.items()):
        rel = f.replace(root.rstrip('/') + '/', '')
        rel = rel if rel.startswith(('src/', 'build/')) else 'src/clang/' + rel
        lines = open(root + '/' + rel, encoding='utf-8', newline='').read().split('\n')
        for a, c, name in sorted(ps, reverse=True):
            s = lines[a - 1]
            if not re.match(r'%s(?!\w)' % name, s[c - 1:]):
                print('not at its place: %s:%d:%d %s' % (rel, a, c, name))
                continue
            lines[a - 1] = s[:c - 1] + name + '_clang' + s[c - 1 + len(name):]
            out.write('%s:%d\t%s\n' % (rel, a, name))
            n += 1
        open(root + '/' + rel, 'w', encoding='utf-8', newline='').write('\n'.join(lines))
print('%d places in %d files' % (n, len(places)))
