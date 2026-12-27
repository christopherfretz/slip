import json,sys,re,collections
for k in sys.argv[1:]:
    s=json.load(open(k+"/summary.json")); v=json.load(open(k+"/verify-report.json"))
    print(k,"keys",[x for x in s if "pend" in x or "skip" in x]); print("verify keys",list(v))
    c=s.get("carried_pending") or []; print("carried",len(c),s.get("carried_pending_by_cause"))
    by=collections.defaultdict(set)
    for x in c:
        for u in x["causes"]: by[u].add(x["observer"])
    print({u:len(o) for u,o in by.items()}, "places",collections.Counter((x["place"]["file"].split("src/llvm/")[-1],x["place"]["line"]) for x in c if any("owned-macro" in u for u in x["causes"])))
    t=json.dumps(v); print("causes in verify-report", collections.Counter(re.findall(r'ownership/[a-z-]+',t)))
    print("stats",json.dumps(v.get("observers"))[:500])
