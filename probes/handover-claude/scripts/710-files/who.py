import json,sys,re,glob,collections
for k in sorted(glob.glob("$BUILD/corpus/llvm/migrate/*/summary.json")):
    s=json.load(open(k)); c=[x for x in s.get("carried_pending") or [] if any("owned-macro" in u for u in x["causes"])]
    try: v=json.load(open(k.replace("summary","verify-report")))
    except Exception: v={}
    ids={x["observer"] for x in c}; t=json.dumps(s)
    mv=v.get("migration_verdicts") or {}
    print(k.split("/")[-2], s.get("stop_reason"), "readers",len(ids),"rows",len(c), "report causes", collections.Counter(re.findall(r'ownership/skipped-group[a-z-]+',json.dumps(v.get("causes"))+json.dumps(v.get("findings")))))
last=json.load(open(sys.argv[1]+"/verify-report.json")); s=json.load(open(sys.argv[1]+"/summary.json"))
ids={x["observer"] for x in s["carried_pending"]}
print(json.dumps(last["migration_verdicts"])[:900]); print(json.dumps(last["ownership"])[:1500]); print(json.dumps(last["causes"])[:600])
