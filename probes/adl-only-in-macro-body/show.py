# The end of a run, what moved, what stayed by which rule, and each error.
import json, sys

run = json.load(open(sys.argv[1]))
census = run["stayer_census"]
print("stop", run["stop_reason"] + ",", census["movers"], "of", census["movers"] + census["stayers"], "move")
for row in census.get("rows", []):
    print("    stays", row["name"], row["rule"])
seen = set()
def walk(x):
    if isinstance(x, dict):
        if x.get("reason") == "diagnostic" and "evidence" in x:
            at = x["evidence"]["sites"][0]
            line = "%s: %s:%s, blame %s" % (x["evidence"]["message"], at["path"].split("/")[-1], at["lo"], x.get("blame"))
            if line not in seen:
                seen.add(line)
                print("    first error", line)
        x = list(x.values())
    if isinstance(x, list):
        for v in x:
            walk(v)
walk(run["rounds"])
stays = [c for r in run["rounds"] for c in [((r.get("site_ladders") or {}).get("judged_control") or {}).get("stays")] if c]
if stays:
    print("    stays by a judgment", json.dumps(stays)[:600])
