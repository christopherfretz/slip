import json,sys,pathlib
base=pathlib.Path(sys.argv[1]); want=sys.argv[2:]
for d in sorted(base.iterdir()):
    if want and not any(d.name.startswith(w) for w in want): continue
    log=(d/"verify.log")
    if not log.exists(): continue
    L=log.read_text().splitlines(); print("==",d.name)
    i=0
    while i<len(L):
        l=L[i]
        if l.startswith("finding "):
            f=next((x.strip() for x in L[i+1:i+4] if x.strip().startswith(("field","cause"))),"")
            print("  ",l.replace("observers 1","")[:210],"|",f)
        elif l.startswith(("not_waived","one_sided","substitution att","  attempt","  unplaced","error")): print("  ",l[:200])
        i+=1
