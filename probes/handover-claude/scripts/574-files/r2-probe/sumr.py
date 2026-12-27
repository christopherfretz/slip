import json,sys,os,re
for m in sys.argv[2:]:
    logs=open(f"/tmp/w574/{m}.txt").read()
    for b in re.split(r"(?m)^(?=== )",logs):
        if not b.strip(): continue
        c=b.split()[1].rstrip(":")
        if not re.match(sys.argv[1],c): continue
        s=json.load(open(f"/tmp/w574/o-{m}/{c}/summary.json")); t=s.get("directive_ties") or {}
        img=[l.strip()[7:90] for l in b.splitlines() if "image:" in l]
        print(m,c,"|",s.get("stop_reason"),"overlay" if s.get("overlay") else "NONE","ties",t.get("groups"),t.get("held_copies"),"nv",[(n["main"].split("/")[-1],n["reasons"]) for n in s.get("no_verdict") or []],"refut",[(r.get("cause"),r.get("why"),r.get("name"),bool(r.get("pin"))) for r in s.get("refutations") or []],img)
