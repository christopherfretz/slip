import sys
src=open('occ.py').read().split("units=sorted(")[0].replace("sys.argv[1]","'$BUILD/results/slices/llvm-mason-928699-1797922463278173367/summary.json.gz'")
exec(src)
r=json.load(open('occ-closure.json')); bad=[u for u,(h,x) in r.items() if h is None]
for u in bad:
    es=by[u]; H=[];F=set()
    for i,e in enumerate(es):
        by['tmp']=[e]; _,h,x=scan('tmp'); H+= [tuple(k) for k in (h or [])]; F|=set(x[2]) if h is not None else set(); print(u.split('/')[-1],i,'tokens',x[0] if h is not None else x,'hits',len(h) if h is not None else None, e['command'].split(' -o ')[1][:60])
    r[u]=[sorted(set(H)),[0,len(F),sorted(F),0]]
json.dump(r,open('occ-closure.json','w'))
c=collections.defaultdict(set)
for u,(h,x) in r.items():
    for k in h or []: c[tuple(k)].add(u)
for k,v in sorted(c.items()): print(len(v),k)
