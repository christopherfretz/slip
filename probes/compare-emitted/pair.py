#!/usr/bin/env python3
"""python3 pair.py --from legacy --to acme [--stay NAME] [--cc g++-13] <before.cpp> <after.cpp> -- <compiler flags>

One program and its image. Everything in the namespace moved except the entities named by --stay (repeatable; `legacy::h`, or
`legacy::h(int)` for one overload). Prints equal / differs / undecided / "before|after does not compile", then JSON details."""
import json, re, subprocess, sys
import compare


class All(compare.Moved):
    def __init__(self, a, b, stay=()):
        self.a, self.b, self.keep, self.stay = a, b, set(stay), sorted(stay)
        self.hidden = {re.sub(r'[(<].*', '', q).rsplit('::', 1)[-1] for q in stay}
        self.pat = re.compile(r'(?<![\w:])(?:::)?' + re.escape(a) + '::')

    def decide(self, text, i):
        path = compare.PATH.match(text, i)
        if not path:
            return None
        s = re.findall(compare.SEG, path[0])
        for k in range(1, len(s) + 1):
            q = '::'.join(s[:k])
            if q in self.keep:
                return False
            if k == len(s) and any(x.startswith(q + '(') and compare.params(x[len(q):]) == compare.params(text[i + len(q):]) for x in self.keep if '(' in x):
                return False
        return True


def pair(before, after, moved, cc, flags):
    t = []
    for w, f in (('before', before), ('after', after)):
        r = subprocess.run([cc, '-w', *(['-fno-verbose-asm'] if 'clang' in cc else []), *flags, '-S', f, '-o', '-'], capture_output=True, text=True, errors='replace')
        if r.returncode:
            return f'{w} does not compile', {'error': [l for l in r.stderr.split('\n') if 'error' in l][:3]}
        t.append(r.stdout)
    return compare.compare(*t, moved)


if __name__ == '__main__':
    a, flags = sys.argv[1:], []
    if '--' in a:
        a, flags = a[:a.index('--')], a[a.index('--') + 1:]
    o = {'--cc': ['g++-13'], '--stay': [], '--from': [], '--to': []}
    while len(a) > 2:
        o[a[0]].append(a[1])
        a = a[2:]
    v, i = pair(*a, All(o['--from'][0], o['--to'][0], o['--stay']), o['--cc'][-1], flags)
    print(v)
    print(json.dumps(i))
