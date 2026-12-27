"""C++23 matrix: cmp2.py <old log> <new log>: what differs."""
import sys,re
S='$BUILD/577-scratch/'
def rd(f):
    o={}
    for l in open(S+f):
        p=l.split()
        if len(p)>8 and p[2] in('ord','lad'): o[p[1],p[2],p[3]]=(p[0],p[5],p[6],' '.join(p[8:10]),re.search(r"\[[^\]]*\]",l)[0])
    return o
a,b=rd(sys.argv[1]),rd(sys.argv[2]); print(len(a),len(b),'runs; only in one:',sorted(set(a)^set(b))[:8])
for n,x in (('old',a),('new',b)): print(n,'stops',sum(v[0]=='STOP' for v in x.values()),'programs',len({k[0] for k,v in x.items() if v[0]=='STOP'}),'wrong',[k for k,v in x.items() if v[0]=='WRONG'])
d=[k for k in b if k in a and a[k]!=b[k]]; print('differ',len(d),'; old not a stop:')
q=[k for k in d if a[k][0]!='STOP']; print('programs',len({k[0] for k in q}))
for k in q: print(' ',k,a[k],'->',b[k])
print('new stops',[k for k in b if b[k][0]=='STOP'],'; new stop where old none',[k for k in b if b[k][0]=='STOP' and a.get(k,(0,))[0]!='STOP'])
