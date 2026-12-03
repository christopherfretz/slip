import json, sys, collections
g = json.load(open(sys.argv[1]))
runs = collections.Counter(); bins = collections.Counter()
for u in g["units"]:
    if u["mode"] == "run-custom-build": runs[u["pkg_id"].split("/")[-1]] += 1
    if u["mode"] == "build" and "bin" in u["target"]["kind"]: bins[(u["pkg_id"].split("/")[-1], u["target"]["name"])] += 1
print(" units", len(g["units"]), "| build-script runs >1:", {k: v for k, v in runs.items() if v > 1}, "| all runs:", dict(runs), "| bin units >1:", {k: v for k, v in bins.items() if v > 1}, "| bins:", sorted(bins))
