# symcmp.py <out of symrun> <from> <to>: compares the symbols of every unit before and after
import json,os,re,subprocess,sys,collections
O,F,T=sys.argv[1:4]; V='-v' in sys.argv
fs=json.load(open(O+'/files.json')); U={}
for i,_ in enumerate(fs):
    if os.path.exists(f'{O}/{i}.pre') and os.path.exists(f'{O}/{i}.post'): U[i]=[[l.split() for l in open(f'{O}/{i}.{t}')] for t in('pre','post')]
allr=sorted({l[0] for u in U.values() for x in u for l in x})
dm=dict(zip(allr,subprocess.run(['llvm-cxxfilt-19'],input='\n'.join(allr)+'\n',capture_output=True,text=True).stdout.splitlines()))
norm=lambda r: re.sub(r'\b%s::'%T,F+'::',dm[r]) if r.startswith('_Z') and dm[r]!=r else re.sub(r'(?<!\d)%d'%len(T)+T,lambda m:str(len(F))+F,r)
loose=lambda n: re.sub(r'(?<![\w>)])::','',re.sub(r'\b(?!std\b)[A-Za-z_]\w*::(?=[A-Za-z_~])','',n))
glob='TWVDBRUuC'
print('units',len(U),'of',len(fs),'symbols',len(allr),'not demangled',sum(r.startswith('_Z') and dm[r]==r for r in allr))
un=0; diff=collections.defaultdict(lambda:[set(),set()]); L=[collections.defaultdict(lambda:collections.defaultdict(set)) for _ in'ab']; tot=0; defs=0; bad=0
for i,(p,q) in U.items():
    P={norm(a):a for a,t in p if t in glob}; Q={norm(a):a for a,t in q if t in glob}; tot+=len(P); defs+=sum(t in glob and t!='U' for _,t in p)
    lost=P.keys()-Q.keys(); new=Q.keys()-P.keys(); bad+=bool(lost or new)
    for n in lost: diff[n][0].add(i)
    for n in new: diff[n][1].add(i)
    for k,X in enumerate((P,Q)):
        for n,a in X.items(): L[k][loose(n)][n].add(i)
print('symbols per unit, summed',tot,'definitions',defs,'| units with a difference',bad,'| names lost',sum(1 for v in diff.values() if v[0]),'new',sum(1 for v in diff.values() if v[1]))
split=[]; alike=[]
for l,ns in L[1].items():
    b=L[0].get(l,{})
    if set(ns)==set(b): continue
    (split if len(ns)>len(b) else alike).append((l,b,ns))
print('entities (name without qualifiers) with more symbols after than before',len(split),'| with as many, but another name',len(alike))
if V:
    for w,x in(('SPLIT',split),('ALIKE',alike)):
        for l,b,ns in x[:60]:
            print(w,l[:160]); [print('    before',len(u),n[:300]) for n,u in b.items()]; [print('    after ',len(u),n[:300]) for n,u in ns.items()]
