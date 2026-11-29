#!/usr/bin/env python3
"""cmp.py HEAD.summ MUT.summ : probes whose result changed; flags caught->silent."""
import re, sys
def load(p):
    r = {}; cur = None
    for l in open(p):
        m = re.match(r'(zz_\S+): B-indet-main=(\d+) B-indet-ops=(\d+) A-indet=(\d+)', l)
        if m: cur = m.group(1); r[cur] = [int(m.group(2)) + int(m.group(3)), int(m.group(4)), []]; continue
        if cur and l.strip(): r[cur][2].append(l.strip())
    return r
h, m = load(sys.argv[1]), load(sys.argv[2])
print(f"head {len(h)} mut {len(m)}")
for k in sorted(h):
    if k not in m: print("MISSING", k); continue
    if h[k] != m[k]:
        flag = "CAUGHT->SILENT" if h[k][0] > 0 and m[k][0] == 0 else "changed"
        print(f"{flag} {k}: head B={h[k][0]} A={h[k][1]} -> mut B={m[k][0]} A={m[k][1]}")
        if flag != "changed" or len(sys.argv) > 3:
            for l in m[k][2][:6]: print("     mut:", l[:220])
