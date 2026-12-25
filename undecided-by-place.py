# Undecided rows of one `slip verify --report` by kind and by place.
# usage: python3 -I places.py report.json <source root>
import json, re, sys, collections as C
r = json.load(open(sys.argv[1])); root = sys.argv[2].rstrip("/") + "/"
rows = [x for x in r["findings"]["groups"] if "cause" in x]
def kind(n):
    for p, k in (("bindings in alias ", "alias"), ("bindings in deduction", "deduction"),
                 ("bindings in the satisfaction", "satisfaction"), ("bindings in base clause", "base_clause"),
                 ("bindings in the base-clause", "base_clause"), ("bindings in partial", "partial_match"),
                 ("bindings in the match", "partial_match"), ("bindings in default", "default_arg"),
                 ("bindings in the default", "default_arg"), ("<substitution unkeyed", "sentinel")):
        if n.startswith(p): return k
    return "OTHER " + " ".join(n.split()[:4])
def short(f): return f[len(root):] if f.startswith(root) else f
def place(x):
    w = (x.get("where") or {}).get("pre")
    return f'{short(w["file"])}:{w["line"]}' if w else "(no place)"
word = lambda x: x["cause"].split("/")[-1]
first = {}
def tally(key, n=None):
    keys, tot, rd = C.Counter(), C.Counter(), C.defaultdict(int)
    for x in rows:
        k = key(x); keys[k] += 1; tot[k] += x["observers"]; rd[k] = max(rd[k], x["observers"]); first.setdefault((key, k), x)
    for k, t in tot.most_common(n): yield k, keys[k], t, rd[k], first[(key, k)]
total = sum(x["observers"] for x in rows)
print(f"{total} undecided rows, {len(rows)} keys, equal on both sides: {sum(x['pre'] == x['post'] for x in rows)} keys\n")
print("BY KIND: reason/kind, keys, rows, one example (place, name)")
for k, n, t, m, x in tally(lambda x: f"{word(x)}/{kind(x['name'])}"): print(f"{k:32} {n:6} {t:7}  {place(x)}  {x['name'][:150]}")
print("\nBY PLACE, first 40: place, keys, rows, share of all rows, kinds")
kp = C.defaultdict(C.Counter)
for x in rows: kp[place(x)][kind(x["name"])] += x["observers"]
run = 0
for k, n, t, m, x in tally(place, 40):
    run += t; print(f"{k:75} {n:5} {t:6} {100*t/total:5.1f} %  sum {100*run/total:4.1f} %  max readers of one key {m:2}  {dict(kp[k].most_common(3))}")
print("\nBY FILE, first 20")
for k, n, t, m, x in tally(lambda x: place(x).rsplit(":", 1)[0], 20): print(f"{k:75} {n:5} {t:6} {100*t/total:5.1f} %")
own = C.Counter()
for x in rows:
    p = place(x); own["standard library" if "/c++/" in p else "system header" if p.startswith("/usr/") else "gtest" if "third-party" in p else "llvm"if not p.startswith("(") else p] += x["observers"]
print("\nWHERE:", {k: f"{v} ({100*v/total:.1f} %)" for k, v in own.most_common()})
print("places in all:", len(kp))
moved = C.Counter()
for x in rows: moved["name of the migrated project in it" if re.search(r"\bllvm::", x["name"]) else "none"] += x["observers"]
print("ROW'S NAME:", {k: f"{v} ({100*v/total:.1f} %)" for k, v in moved.items()})
