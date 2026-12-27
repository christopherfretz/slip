# lg.py baseTable/bin newTable/bin: lost / gained over the cells of both
import sys,collections,re
def L(a):
    f,b=a.rsplit('/',1); D={}
    for l in open(f):
        p=l.split(' ',4)
        if len(p)==5 and p[3]==b and ' -> ' in p[4]: D[tuple(p[:3])]=p[4].strip()
    return D
A,B=L(sys.argv[1]),L(sys.argv[2]); print(len(A),len(B),'both',len(set(A)&set(B)))
def st(r):
    v=re.match(r'(\S+) -> (\S+)',r); f=r.split(' | ')[1]
    return 'none' if v[2]=='-/-' else ('WRONG' if v[1]!=v[2] else ('op' if 'op.h' in f else 'other'))
c=collections.Counter(); ex=collections.defaultdict(set)
for k in set(A)&set(B):
    t=(st(A[k]),st(B[k])); c[t]+=1
    if t[0]!=t[1]: ex[t].add(k[0]+'/'+k[2])
for t,n in sorted(c.items()): print(n,t, sorted(ex[t])[:60] if t in ex and t!=('other','op') else '')
