import re, sys, os
M = os.path.dirname(os.path.abspath(__file__))
def blocks(name):
    out = {}
    cur = None
    try:
        lines = open(os.path.join(M, name + ".log"), errors="replace").read().split("\n")
    except FileNotFoundError:
        return None
    for l in lines:
        m = re.match(r'^(rules/[^ ]+): \[([^]]*)\] ?(.*)$', l)
        if m:
            cur = (m.group(1), m.group(2)); out.setdefault(cur, []).append(m.group(3)); continue
        if l.startswith("note: run with") or l.startswith("thread '") or l.startswith("failures:") or l.startswith("rules: "):
            cur = None; continue
        if cur is not None and l.strip():
            out[cur].append(l)
    tests = set(re.findall(r'^test (\S+) \.\.\. FAILED', "\n".join(lines), re.M))
    return {k: sorted(v) for k, v in out.items()}, tests
base, btests = blocks("BASE")
for name in sys.argv[1:]:
    r = blocks(name)
    if r is None: print(name, "no log"); continue
    b, t = r
    newfail = sorted(k for k in b if k not in base)
    changed = sorted(k for k in b if k in base and b[k] != base[k])
    fixed = sorted(k for k in base if k not in b)
    shipped = [k for k in newfail + changed if "/zz_" not in k[0]]
    mine = [k for k in newfail + changed if "/zz_" in k[0]]
    print(f"== {name}: tests failed (new vs base): {sorted(t - btests)}; base-failing tests now passing: {sorted(btests - t)}")
    print(f"   shipped dirs killed ({len(shipped)}): " + ", ".join(f"{k[0].split('/',1)[1]}" for k in shipped[:12]) + (" ..." if len(shipped) > 12 else ""))
    print(f"   my zz probes changed ({len(mine)}): " + ", ".join(f"{k[0].split('/')[-1]}{'(new)' if k in newfail else '(changed)'}" for k in mine))
    if fixed: print(f"   base-failing now passing: " + ", ".join(k[0].split('/')[-1] for k in fixed))
