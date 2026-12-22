#!/usr/bin/env python3
"""usage: tiers.py <work dir> <report> [<earlier report>]
Counts the harness's outcomes from a verify report and the run's summary.json by the rules of
classify_unit, parse_report_outcomes and parse_migration_verdicts (xtask/src/corpus/migrate.rs).
Clang's verdicts are not in the work directory: every judged unit is taken as accepted by clang,
which holds only for an image that clang has already judged. So wrong and clang_rejected are not counted.
Exit 3: the harness would ask the second round with --strict-patterns."""
import collections, json, sys
C = collections.Counter

def die(m): print("CANNOT CLASSIFY:", m); sys.exit(2)

def verdicts(r, ids):
    if r["report"] != "slip.verify.v1": die("not a verify report")
    if set(r["selected_observers"]) != ids or r["observers"]["selected"] != len(ids): die("another selection")
    ok, waived = set(r["accepting_observers"]), {e["observer"] for e in r.get("verified_by_outcome", [])}
    if len(waived) != r["observers"].get("verified_by_outcome", 0): die("verified_by_outcome count")
    prior, fails = {}, set()
    for n in r["not_verified"]:
        o, st = n["observer"], n["state"]
        cause = st + (":" + n["message"] if n["message"] else "")
        if st == "unverifiable" and n["message"] == "residue": die("residue; needs the harness")
        ind = o in waived or 0 < n["findings"] == n["indeterminate"]
        prior[o] = ("rejected" if st == "not_parsed" or st == "mismatch" and not ind else "indeterminate", cause)
    if ok & set(prior) or ok | set(prior) != ids: die("the report does not cover the selection")
    if (r.get("patterns") or {}).get("residue_observers"): die("pattern residue; needs the harness")
    for name in ("stale", "ownership_pending"):
        for e in (r.get("agreement") or {}).get(name, []): prior[e["observer"]] = ("rejected", name)
    rows = r.get("migration_verdicts")
    if rows is None: die("no migration_verdicts")
    out = {}
    for m in rows:
        o, v, why = m["observer"], m["verdict"], m["reasons"]
        p = prior.get(o)
        if v in ("verified", "unchanged") and o in ok and not p and not why: out[o] = ("accepted", "")
        elif v == "verified_by_outcome" and o in waived and not why and p and p[0] == "indeterminate": out[o] = ("by_outcome", "")
        elif v == "unverified" and why:
            out[o] = p if p and p[0] == "rejected" else ("rejected" if "site_refuted" in why else "indeterminate", ",".join(why))
        else: die(f"row of {o}")
    if set(out) != ids: die("migration_verdicts do not cover the selection")
    return out

def classify(u, v):
    if u["final_map_failed"] or u["frozen"] or u["round0_status"] != "ok":
        if v and v[0] == "rejected": return "broken", "verify:" + v[1]
        if u["frozen"] and (v is None or v[0] == "accepted"): return "frozen", ""
        if u["edited"] or u["round0_status"] != "ok":
            if v is None or v[0] in ("indeterminate", "by_outcome"): return "indeterminate", v[1] if v else "verify_report"
    if u["final_map_failed"]: return "refused", "map_incomplete"
    if not u["edited"]:
        if u["refusal_reasons"]: return "refused", u["refusal_reasons"][0]
        return ("unchanged", "") if u["round0_status"] == "ok" else ("refused", "unparsed")
    if v is None: return "indeterminate", "verify_report"
    if v[0] == "accepted": return "verified", ""
    if v[0] == "by_outcome": return "verified_by_outcome", ""
    if u["final_refusal_reasons"]: return "refused", u["final_refusal_reasons"][0]
    return "verify_rejected" if v[0] == "rejected" else "indeterminate", v[1]

work, path = sys.argv[1:3]
s, r = json.load(open(work + "/summary.json")), json.load(open(path))
units = {u["observer"]: u for u in s["units"]}
ids = set(open(work + "/verify-observers").read().split())
if (r["plan"], r["overlay"]) != (s["plan"], s["overlay"]): die("another plan or overlay")
v = verdicts(r, ids)
last = (s["rounds"] or [{}])[-1]
sites = last.get("m4.rq.cert.plan", 0) + last.get("m4.rq.cert.post", 0)
if r["round"] == 1 and sites and s["closed_world"] and any("open_world_evidence_missing" in x[1].split(",") for x in v.values()):
    print("the harness repeats this with --strict-patterns"); sys.exit(3)
judged = {o for o, u in units.items() if u["edited"] or u["round0_status"] != "ok"}
got = {o: classify(u, v.get(o) if o in judged else None) for o, u in units.items()}
n = C(x[0] for x in got.values())
print("outcomes (total=%d):" % len(got), " ".join(f"{k}={n[k]}" for k in
      "verified verified_by_outcome refused verify_rejected indeterminate broken frozen unchanged".split()))
why = {m["observer"]: ",".join(m["reasons"]) for m in r["migration_verdicts"]}
print("spellings", {k: x for k, x in r["spellings"].items() if isinstance(x, int)}, "verdict", r["verdict"])
print("reasons of unverified readers, edited:", dict(C(why[o] for o in ids if why[o] and o in judged)),
      "unedited:", dict(C(why[o] for o in ids if why[o] and o not in judged)))
for o, (k, c) in sorted(got.items(), key=lambda x: units[x[0]]["main_path"]):
    if k in ("refused", "verify_rejected", "indeterminate", "broken") and o in judged:
        print(" ", k, units[o]["main_path"].split("/src/", 1)[-1], "cause", c, "verify", why.get(o))
