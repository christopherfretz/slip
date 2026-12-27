import json,sys,collections
R=json.load(open(sys.argv[1]))
by=collections.defaultdict(list)
for r in R: by[r[0],str(r[1])].append(r)
for k in sorted(by):
    rs=by[k]; c=collections.defaultdict(lambda:[0,0]); g=collections.defaultdict(lambda:[0,0])
    for r in rs:
        for n,v in r[4].items():
            if not v: continue
            if n.startswith('digest.causes.') or n=='digest.indeterminate': c[n][0]+=1; c[n][1]+=v
        for n,v in r[5].items():
            if v: g[n][0]+=1; g[n][1]+=v
    print(k,len(rs),'readers  | class: readers,units', dict(g)); 
    for n,(a,b) in sorted(c.items()): print(f'     {a:5} readers {b:7} keys  {n}')
