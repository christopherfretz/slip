#!/usr/bin/env python3
"""A stand-in `slip`: runs the old publishing build and gives verify's report the `migration_verdicts` rows of the whole kept report
(SCOPED=both), or the same without the pending ownership rows (SCOPED=mismatch)."""
import json, os, subprocess, sys
a = sys.argv[1:]; r = subprocess.run(["$BUILD/bin76/slip-pub-rel", *a]).returncode
if a[:1] == ["verify"]:
    p = a[a.index("--report") + 1]; v = json.load(open(p)); mode = os.environ["SCOPED"]
    bad = {x["observer"] for x in v["not_verified"]}
    if mode == "mismatch": v["agreement"]["ownership_pending"] = []
    v["migration_verdicts"] = [{"observer": o, "verdict": "unverified" if o in bad else "verified", "sites": [],
        "reasons": (["mismatch", "ownership"] if mode == "both" else ["mismatch"]) if o in bad else []} for o in v["selected_observers"]]
    json.dump(v, open(p, "w"), separators=(",", ":"))
sys.exit(r)
