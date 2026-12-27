#!/usr/bin/env python3
"""rows.py SLIP STORE OUT.json [--rounds N,N..] : per verify round, every reader's own verdict and the places of its not-waived rows.

Classes as in count_accepted.py. A finding is a not-waived row when
  - `not_waived` has rule r1 with the finding's kind (determinate rows, no key-kind choice), or
  - the finding's cause (`causes.findings`) is the cause of a not_waived entry of rule r4 and its two digests differ
    (r4 holds exactly the keys whose units are not equal in both images), or of rule r2 or r3.
`placed_as_keys` says whether the placed rows add up to the `keys` of not_waived.
"""
import collections, concurrent.futures, json, os, subprocess, sys
slip, store, out = sys.argv[1:4]
only = set(sys.argv[5].split(",")) if len(sys.argv) > 5 else None
env = dict(os.environ, SLIP_HARNESS="1")
def dump(p): return json.loads(subprocess.check_output([slip, "dump", p], env=env))["sections"]
root = os.path.join(os.path.dirname(os.path.realpath(__file__)), "tree") + "/"
short = lambda p: p.replace(root, "").replace("src/llvm/include/", "").replace("src/llvm/lib/", "llvm/lib/")
plan = next(os.path.join(store, "plans", f) for f in os.listdir(store + "/plans"))
names = {}
for o in dump(plan)["observers"]:
    f = o.get("main")
    f = f["path"] if isinstance(f, dict) else f or next(a for a in reversed(o["command"]["argv"]) if a.endswith((".cpp", ".c", ".cc")))
    names[o["id"]] = short(os.path.normpath(os.path.join(o["command"]["directory"], f)))
base = os.path.join(store, "shards", os.listdir(store + "/shards")[0])
def one(a):
    r, f = a
    s = dump(os.path.join(base, r, f))
    v, c = s.get("verdict") or {}, s.get("causes") or {}
    nw = c.get("not_waived") or []
    st = s["outcome"]["status"]
    cls = "not_parsed" if st != "ok" else "verified" if v.get("kind") == "verified" else "vbo" if v.get("kind") == "mismatch" and not nw else "rejected"
    row = {"reader": names.get(f.split(".")[0], f), "class": cls, "status": st, "verdict": v.get("kind"), "by_outcome": s.get("by_outcome") is not None}
    fs = v.get("findings") or []
    row["findings"] = {k: n for k, n in sorted(collections.Counter(x["kind"] for x in fs).items())}
    row["listed"], row["total"] = len(fs), v.get("total")
    if cls == "not_parsed": row["message"] = json.dumps(s["outcome"])[:600].replace(root, "")
    if cls == "rejected":
        row["not_waived"] = nw
        r1 = {n["kind"] for n in nw if n["rule"] == "r1"}
        soft = {n["cause"] for n in nw if n["rule"] in ("r2", "r3")}
        r4 = {n["cause"] for n in nw if n["rule"] == "r4"}
        cause = {x["finding"]: c["names"][x["cause"]] for x in c.get("findings") or []}
        places = collections.Counter()
        for i, x in enumerate(fs):
            if x["kind"] in r1 or cause.get(i) in soft or (cause.get(i) in r4 and x.get("pre") != x.get("post")):
                w = x.get("where") or {}
                w = w.get("post") or w.get("pre") or {}
                places[(x["kind"], f"{short(w.get('file') or x.get('file') or '?')}:{w.get('line', 0)}", w.get("node", ""), cause.get(i, ""))] += 1
        row["placed_as_keys"] = sum(places.values()) == sum(n["keys"] for n in nw)
        row["places"] = [[*k, n] for k, n in sorted(places.items())]
    return r, row
work = [(r, f) for r in sorted(os.listdir(base)) if r.startswith("verify.") and (not only or r.split(".")[1] in only) for f in sorted(os.listdir(f"{base}/{r}"))]
res = collections.defaultdict(list)
with concurrent.futures.ThreadPoolExecutor(3) as ex:
    for r, row in ex.map(one, work): res[r].append(row)
json.dump(res, open(out, "w"), indent=1, sort_keys=True)
for j, (r, rows) in enumerate(sorted(res.items()), 1):
    n = collections.Counter(x["class"] for x in rows)
    h = sum(any("Hashing.h:366" in p[1] for p in x.get("places", [])) for x in rows)
    print(f"{r}: readers {len(rows)} verified {n['verified']} vbo {n['vbo']} accepted {n['verified']+n['vbo']} rejected {n['rejected']} not_parsed {n['not_parsed']} | Hashing.h:366 in {h} | placed != keys in {sum(x.get("placed_as_keys") is False for x in rows)} | listed<total {sum(bool(x['total']) and x['listed'] < x['total'] for x in rows)}")
