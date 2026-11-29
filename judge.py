# Groups each unit with its <...> subunits; flags a net-on mode (Rule 13 on
# or off) that is all-equal for a unit whose Rule-13-on net-off verdict
# shows a change.  Prints per probe a one-line result.
import re, sys, collections
rows = collections.defaultdict(lambda: collections.defaultdict(set))
probes = []
for line in open(sys.argv[1]):
    m = re.match(r'\s*VERDICT (\S+) tables=true r13_off=(\w+) net=(\w+): (.*) => (.*)$', line)
    if not m: continue
    p, r, n, u, v = m.groups()
    if p not in probes: probes.append(p)
    mode = ('r' if r == 'true' else 'R') + ('N' if n == 'on' else 'n')
    base = re.sub(r'::<[a-z_]+>.*$', '', u)
    v = 'eq' if v == 'equal' else 'CH' if v == 'CHANGED' else 'IN' if v.startswith('INDET') else v[:3]
    rows[(p, base)][mode].add(v)
def agg(s): return 'IN' if 'IN' in s else ('eq' if s == {'eq'} else 'CH')
for p in probes:
    bad = []; changed = []; refused_r = []; refused_R = []
    for (q, u), d in rows.items():
        if q != p: continue
        a = {m: agg(d[m]) for m in d}
        if a.get('Rn') != 'eq': changed.append(u)
        for m in ('RN', 'rN'):
            if a.get('Rn') != 'eq' and a.get(m) == 'eq': bad.append(f"{m}:{u}")
        if a.get('rN') == 'IN': refused_r.append(u)
        if a.get('RN') == 'IN': refused_R.append(u)
    print(f"{p}: changed={len(changed)} refused(r13 off,net on)={len(refused_r)} refused(r13 on,net on)={len(refused_R)} WRONG={bad if bad else 'none'}")
