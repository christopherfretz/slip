# binding.py <dir> <db> [rtti]: of the readers held for an entity or lambda in a function, the binding and the kind of each changed name (classes.py's sets; a local name is placed by rule 3 and not among them)
import sys,os,re,json,collections as C,io,contextlib
O=sys.argv[1]; src=open(os.path.dirname(os.path.abspath(__file__))+'/classes.py').read()
src=src[:src.index("json.dump(R")]; exec(src)
def bind(p):
    B={};T={};D=set();SZ={}
    for l in open(p,errors='replace'):
        m=re.match(r'\s*\.(globl|global|weak|local|comm)\s+([\w.$]+)',l)
        if m: B.setdefault(m[2],set()).add({'globl':'global','comm':'comm'}.get(m[1],m[1]))
        m=re.match(r'\s*\.type\s+([\w.$]+),\s*[@%](\w+)',l)
        if m: T[m[1]]=m[2]
        m=re.match(r'(_Z[\w.$]+):',l)
        if m: D.add(m[1])
    return B,T,D
tot=C.Counter(); per=[]; ex=C.defaultdict(C.Counter); loc=C.Counter(); L=0
for r in R:
    n=r['n']; f=[f'{O}/{s}/{n}.s' for s in 'si']; (a,la),(b,lb)=map(read,f)
    l1={s for s in a-b if s in la}|{s for s in b-a if s in lb}; printed(l1)
    if any(IN_FUNCTION(s) for s in l1): L+=1
    kinds=set()
    for ss,p in ((a-b-la,f[0]),(b-a-lb,f[1])):
        ss=[s for s in ss if cls(s) in ('local entity or lambda in a function','guard')]
        if not ss: continue
        B,T,D=bind(p)
        for s in ss:
            bd='+'.join(sorted(B.get(s,{'none'}))) if s in D or 'comm' in B.get(s,()) else 'not defined here'
            pr=P[s]
            if s.startswith('_ZGV'): k='guard'
            elif s.startswith('_ZZ') and T.get(s) in ('object','gnu_unique_object'): k='static local'
            elif T.get(s) in ('object','gnu_unique_object'): k='static data of a template'
            elif re.match(r'_ZZ.*(Ul|\$_)',s) : k='lambda operator'
            elif s.startswith('_ZZ'): k='member of a local class'
            elif '{lambda' in pr or "'lambda" in pr or '$_' in s: k='template over a lambda'
            else: k='template over a local entity'
            kinds.add((bd,k)); ex[bd,k][s]+=1
    if kinds: per.append((n,sorted(kinds))); 
    for k in kinds: tot[k]+=1
print(len(R),'readers;',len(per),'held;',L,'have a changed LOCAL name of this class (placed by rule 3)')
for k,v in tot.most_common(): print('  ',v,k,'e.g.',ex[k].most_common(1)[0][0][:150])
print('  sets:',C.Counter(tuple(k for k in ks) for _,ks in per).most_common(12))
sl={k for k in tot if k[1] in('static local','guard')}
print('  held only by static locals and guards',sum(set(ks)<=sl for _,ks in per),'; by something else',sum(not set(ks)<=sl for _,ks in per))
