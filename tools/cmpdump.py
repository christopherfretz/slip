import sys, collections
def load(p):
    d = collections.defaultdict(list); cur = None
    import re
    text = re.sub(r"test \w+ has been running for over \d+ seconds\n", "", open(p, errors="replace").read())
    for line in text.splitlines(True):
        if line.startswith("--- "):
            cur = line[4:].split(": kiln")[0].strip(); continue
        if "has been running for over" in line:
            line = line.split("test ")[0] if not line.startswith("test ") else ""
            if not line: continue
        if cur and line.startswith("  "):
            if "counter Counter" in line and "--counters" not in sys.argv: continue
            d[cur].append(line.rstrip())
        elif cur and not line.startswith("  "):
            cur = None
    return d
a, b = load(sys.argv[1]), load(sys.argv[2])
only_a = sorted(set(a) - set(b)); only_b = sorted(set(b) - set(a))
print("dirs/sides only in main:", len(only_a), only_a[:20])
print("dirs/sides only in head:", len(only_b), [x for x in only_b if "wp211" not in x][:20], "(+wp211:", len([x for x in only_b if "wp211" in x]), ")")
n = 0
for k in sorted(set(a) & set(b)):
    if a[k] != b[k]:
        n += 1
        sa, sb = set(a[k]), set(b[k])
        print("CHANGED", k)
        for l in sorted(sa - sb)[:12]: print("   main:", l)
        for l in sorted(sb - sa)[:12]: print("   head:", l)
print("changed:", n, "of", len(set(a) & set(b)))
