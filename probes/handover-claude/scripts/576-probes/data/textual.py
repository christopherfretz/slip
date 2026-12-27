import json,re,sys
for n in('occ-slice.json','occ-closure.json'):
    r=json.load(open(n)); fs={}
    for u,(h,x) in r.items():
        for f in x[2]: fs.setdefault(f,set()).add(u)
    fs={f:v for f,v in fs.items() if f.startswith('/')}
    print('##',n,'files read',len(fs),'under llvm',sum(f.startswith('$BUILD/corpus') for f in fs),'relative/pseudo',{f for u,(h,x) in r.items() for f in x[2] if not f.startswith('/')})
    k=0
    for f,v in sorted(fs.items()):
        t=open(f,errors='replace').read()
        for m in re.finditer(r'\bnamespace\s+(?:\[\[.*?\]\]\s*)?\w+\s*=[^;]*;|\busing\s+enum\b[^;]*;',t):
            k+=1; print(len(v),f,t.count('\n',0,m.start())+1,' '.join(m[0].split())[:120])
    print('textual hits',k)
