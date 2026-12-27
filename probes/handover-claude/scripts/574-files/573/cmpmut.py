import subprocess, os
ms=[m for m in ["none","M1","M1B","M2","NS","M2,UE","M2,M1,UE","M2,W","M2,W,TIE"] if os.path.exists(f"mut-{m}.out")]
rows={}
for m in ms:
    for l in subprocess.run(["python3","tab.py",f"mut-{m}.out"],capture_output=True,text=True).stdout.splitlines():
        p=l.split(); c,st=p[0],p[1]
        v='V' if 'verify exit 0' in l else ('nv' if 'not_ver' in l else '')
        s={'refusal_free':'ok','verify_rejected':'VREJ','base_verified':'base','fold_error':'FOLD'}.get(st,st)
        rows.setdefault(c,{})[m]=s+':'+('u' if 'unrelated=moved' in l else '-')+('e' if 'elsewhere=moved' in l else '-')+v
print(' '*48+''.join(m.ljust(11) for m in ms))
for c,r in rows.items(): print(c.ljust(48)+''.join(r.get(m,'?').ljust(11) for m in ms))
