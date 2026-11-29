# Per probe: the non-equal units (bar `make` and `<order>`-less noise) in each
# mode: R/r = Rule 13 on/off (r13_off=false/true), n/N = net off/on.
# WRONG: a mode with no non-equal unit other than the `make` declarations.
import re, sys, collections
rows = collections.defaultdict(lambda: collections.defaultdict(list))
probes = []
for line in open(sys.argv[1]):
    m = re.match(r'\s*VERDICT (\S+) tables=true r13_off=(\w+) net=(\w+): (.*) => (.*)$', line)
    if not m: continue
    p, r, n, u, v = m.groups()
    if p not in probes: probes.append(p)
    mode = ('r' if r == 'true' else 'R') + ('N' if n == 'on' else 'n')
    if v != 'equal':
        rows[p][mode].append(f"{u}={v[:40]}")
for p in probes:
    out = []
    for mode in ('Rn', 'RN', 'rn', 'rN'):
        lst = [x for x in rows[p][mode] if not re.match(r'(int|char) (NA::NB::)?make|make\(', x.split('=')[0])]
        out.append(f"{mode}[{len(lst)}]")
    flag = [m for m in ('Rn','RN','rn','rN') if not [x for x in rows[p][m] if not re.match(r'.*\bmake\b', x.split('=')[0])]]
    print(f"{p}: {' '.join(out)} NOCHANGE={flag if flag else 'none'}")
    if '-v' in sys.argv:
        for mode in ('Rn', 'RN', 'rn', 'rN'):
            for x in rows[p][mode]: print(f"   {mode} {x}")
