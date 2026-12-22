#!/usr/bin/env python3
"""usage: slip dump <W>/verify-store/overlays/<overlay>.ovly > ov.json; marks.py ov.json <report>
Joins each failed spelling of a verify report with the overlay's obligations by (file, lo, hi, key)
and says whether its roles are all candidate-only. Only a failed row that is NOT candidate-only gives
`spelling` to every reader that opened the file (slip_verify run/migration.rs)."""
import collections, json, sys
C = collections.Counter
ov, r = json.load(open(sys.argv[1])), json.load(open(sys.argv[2]))
sec = {**ov["sections"], **ov["sections"]["overlay"]}
files = [f["path"] for f in sec["files"]]
name = lambda p: p if isinstance(p, str) else bytes.fromhex(p["hex"]).decode(errors="replace")
at = {}
for i, s in enumerate(sec["spellings"]):
    f = s["file"]; f = name(files[f]) if isinstance(f, int) else name(f)
    at[(f, s["lo"], s["hi"], s["key"])] = i
roles = collections.defaultdict(list)
for x in sec.get("spelling_roles", []): roles[x["spelling"]].append(x)
n, out = C(), []
for x in r["spellings"]["failed"]:
    i = at.get((name(x["file"]), x["lo"], x["hi"], x["key"]))
    rs = roles.get(i, [])
    mark = ("NO OBLIGATION FOUND" if i is None else "no role: unconditional" if not rs else
            "candidate_only" if all(y["candidate_only"] for y in rs) else "ALSO UNCONDITIONAL")
    kind = "dependent" if "dependent" in x["name"] else "expansion" if x["name"].startswith("expansion at") else "other"
    n[(kind, mark)] += 1
    if (kind, mark) != ("dependent", "candidate_only"): out.append((kind, mark, name(x["file"]), x["lo"], x["hi"], x["observers"], x["name"][:120]))
print("overlay obligations", len(at), "with roles", len(roles), "| failed", len(r["spellings"]["failed"]))
for k, v in sorted(n.items()): print(" ", *k, v)
for o in out: print("   ", *o)
