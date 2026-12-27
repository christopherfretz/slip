"""Compares the reduced matrix of main and of the head."""
import re,collections
S='$BUILD/577-scratch/'
def rd(*fs):
    o={}
    for f in fs:
        try: L=open(S+f)
        except OSError: continue
        for l in L:
            p=l.split()
            if len(p)>8 and p[2] in('ord','lad'): o[p[1],p[2],p[3]]=(p[0],p[5],p[6],' '.join(p[8:10]),re.search(r"\[[^\]]*\]",l)[0],re.sub(r'/\S+','',l.split(']')[-1])[:90].strip())
    return o
a=rd('mx-main-23.log','mx-main-23b.log','mx-main-1720.log'); b=rd('mx-head-23.log','mx-new-23b.log','mx-new-1720.log')
print('runs main',len(a),'head',len(b),'programs',len({k[0] for k in b}),'at 17/20',len({k[0] for k in b if k[2]!='23'}))
print('STOP main',sum(v[0]=='STOP' for v in a.values()),'programs',len({k[0] for k,v in a.items() if v[0]=='STOP'}),'; STOP head',sorted({k[:2] for k,v in b.items() if v[0]=='STOP'}),'; WRONG',[k for k,v in list(a.items())+list(b.items()) if v[0]=='WRONG'])
g=collections.defaultdict(list)
for k in b:
    if k in a and a[k]!=b[k] and a[k][0]!='STOP': g[k[0],k[1],a[k],b[k]].append(k[2])
print('differs from main, main not a stop:')
for (n,m,x,y),s in sorted(g.items()): print(' ',n,m,s,x[1:5],'->',y[1:5])
v=collections.defaultdict(set)
for k,x in b.items(): v[k[:2]].add(x)
print('standards disagree:',[k for k,x in v.items() if len(x)>1])
print('nonzero exit at head:',sorted({(k[0],k[1],x[1],x[2]) for k,x in b.items() if x[1]!='0'}))
import sys
if 'table' in sys.argv:
    for n in dict.fromkeys(k[0] for k in b):
        print(n,'|',' | '.join(' '.join((a.get((n,m,'23')) or '-----')[i] for i in (1,3))+' -> '+' '.join((b.get((n,m,'23')) or '-----')[i] for i in (1,3)) for m in('ord','lad')))
