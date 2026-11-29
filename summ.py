import re, sys
# Parse SLIP_DIGEST_DUMP output (one thread): per (dir, own) the lists and the B <order> unit.
txt = open(sys.argv[1], errors="replace").read().splitlines()
res = {}; pend = []; cur = None
for l in txt:
    m = re.match(r"  lists (\S+) (.*?): (.*)$", l)
    if m:
        pend.append((m.group(1), m.group(2), m.group(3))); continue
    m = re.match(r"--- (\S+): \d+ rules, (.*)$", l)
    if m:
        cur = (m.group(1), m.group(2))
        res[cur] = {"lists": [x[2] for x in pend if x[0] == cur[0]], "order": None}
        pend = []; continue
    m = re.match(r"  B \S+ <order> \[.*?\] flags=(\d+) (.*)$", l)
    if m and cur:
        res[cur]["order"] = (int(m.group(1)), m.group(2))
only = sys.argv[2] if len(sys.argv) > 2 else ""
for (d, own), v in sorted(res.items()):
    if only not in d: continue
    o = v["order"]
    od = "INDET " + re.sub(r'.*\("([^"]*)"\).*', r"\1", o[1]) if o and o[0] & 1 else "det"
    print(f"{d.replace('rules/owned/','')} [{own[:30]}]: {od}; {'; '.join(v['lists']) or 'lists empty'}")
