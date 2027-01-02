#!/usr/bin/env python3
"""same-names.py BUILD_UNMOVED BUILD_MOVED: the symbols that clang's libraries AND LLVM's own libraries define.

Of these, the ones that are so in the moved tree only. The linker reports two strong definitions; where one of the two is
weak (an inline or implicit member) it keeps one of them silently, and callers of the other class get the wrong function.
"""
import collections, glob, subprocess, sys

def table(build):
    own, other = collections.defaultdict(set), collections.defaultdict(set)
    for a in sorted(glob.glob(build + '/lib/lib*.a')):
        base = a.split('/')[-1]
        side = own if base.startswith('libclang') else other if base.startswith('libLLVM') else None
        if side is None: continue
        member = ''
        for l in subprocess.run(['nm', '--defined-only', a], capture_output=True, text=True).stdout.splitlines():
            if l.endswith('.o:'): member = l[:-1]; continue
            f = l.split()
            if len(f) == 3 and f[1] in 'TDBRVWuGS': side[f[2]].add((f[1], base, member))
    return own, other

def both(build):
    own, other = table(build)
    return {s: (own[s], other[s]) for s in own.keys() & other.keys()}

u, m = both(sys.argv[1]), both(sys.argv[2])
new = sorted(m.keys() - u.keys())
names = dict(zip(new, subprocess.run(['c++filt'], input='\n'.join(new), capture_output=True, text=True).stdout.splitlines()))
print(f'symbols defined on both sides: unmoved {len(u)}, moved {len(m)}, in the moved tree only {len(new)}\n')
for s in new:
    k = lambda x: ', '.join(sorted({f'{a} {c}' for a, b, c in x})[:3]) + (f' and {len(x) - 3} more' if len(x) > 3 else '')
    print(f'- `{names[s]}`: clang: {k(m[s][0])}; LLVM: {k(m[s][1])}')
