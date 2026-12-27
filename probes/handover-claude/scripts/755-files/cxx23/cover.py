# cover.py <summary.json> <details.json> <db> <list out>: beside each reader accepted for equal rows, the command whose comparison covered it
import json,sys,collections,os
q=json.load(open(sys.argv[1])); d=json.load(open(sys.argv[2])); db=json.load(open(sys.argv[3]))
def f(o):
    if isinstance(o,dict):
        for k,v in o.items():
            if k=='accepted_for_equal_rows': yield v
            else: yield from f(v)
    elif isinstance(o,list):
        for x in o: yield from f(x)
A=[r for L in f(q) for r in L]
n=collections.Counter(e['file'] for e in db); U=collections.defaultdict(list)
for i,(p,v,x) in enumerate(d['units']): U[p].append((i,v,x))
print('commands',len(d['units']),dict(collections.Counter(v for _,v,_ in d['units'])),'files with more than one command',[k for k,c in n.items() if c>1])
ok=collections.Counter(); bad=[]; mains=set()
with open(sys.argv[4],'w') as o:
    for r in sorted(A,key=lambda r:r['main']):
        c=U.get(r['main'],[]); mains.add(r['main']); vs=[v for _,v,_ in c]
        w='REFUSED' if not vs or any(v!='equal' for v in vs) else 'covered' if any(x.get('naming_moved') for _,_,x in c) else 'NOT COVERED (nothing emitted names a moved entity)'; ok[w]+=1
        if w=='REFUSED': bad.append((r['main'],vs))
        o.write('\t'.join([w,r['main'],r['observer'][:12],','.join(f'command {i}: {v}' for i,v,_ in c) or 'no command','; '.join(f"{x['cause'][12:]} ({x['kind']}) x{x['keys']}" for x in r['rows'])])+'\n')
print('accepted by the rule',len(A),dict(ok)); print('REFUSED',bad)
print('others',collections.Counter(v for p,v,_ in d['units'] if p not in mains)); print([(os.path.basename(p),v) for p,v,_ in d['units'] if p not in mains and v!='equal'])
T=lambda x:x.get('emitted',0)
S=set(mains); com=[(p,v,x) for p,v,x in d['units'] if v!='not compiled']; eq=[t for t in com if t[0] in S]
print('compiled commands',len(com),'nothing emitted',[os.path.basename(p) for p,_,x in com if not T(x)])
for nm,L in(('commands',com),('equal-rows readers',eq)):
    print(nm,len(L),'emit something',sum(T(x)>0 for _,_,x in L),'emit an entity naming a moved one (name or body)',sum(x.get('naming_moved',0)>0 for _,_,x in L))
print('something but nothing moved',[(os.path.basename(p),x['emitted'],p in S) for p,_,x in com if T(x) and not x.get('naming_moved')])
print('assembly sources',[os.path.basename(p) for p,v,_ in d['units'] if v=='not compiled'])
