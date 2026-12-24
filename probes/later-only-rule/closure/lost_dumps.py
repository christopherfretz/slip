"""leaf.py <pin dump> <new dump>: for each satisfaction key with an unresolved row that the pin certifies and the new head does not, the skipped places it relies on"""
import re,sys,collections as C
def load(f):
    H=C.defaultdict(dict); D=C.defaultdict(set); S=C.defaultdict(list); U=set()
    for l in open(f,errors='replace'):
        l=re.sub(r'/\S*?/include/c\+\+/13/','',l.rstrip('\n'))
        m=re.match(r'keys  key=(.*?) (rows=\S+ .*|skipped=.*|skipped-at=.*|delegation=.*|unaccounted-\S+=.*)$',l)
        if m:
            k,v=m[1],m[2]
            if v.startswith('rows='): H[k]['r']=v
            elif v.startswith('skipped='): H[k]['s']=v
            elif v.startswith('skipped-at'): S[k].append(v)
            elif v.startswith('delegation='): D[k].add(v[11:])
            else: S[k].append(v)
        elif '(unresolved)' in l:
            m=re.search(r'key=(sat:.*?>)(?= (?:adl|routes|how|unsat|spec)|$)',l)
            if m: U.add(m[1])
    return H,D,S,U
a,b=load(sys.argv[1]),load(sys.argv[2]); T=C.Counter(); E={}; n=0
for k in sorted(b[3]):
    if 'cert=1' in a[0].get(k,{}).get('r','') and 'cert=0' in b[0].get(k,{}).get('r',''):
        n+=1; seen={k}; q=[k]; L=set()
        while q:
            x=q.pop()
            if any('skipped-at' in s or 'unacc' in s for s in b[2].get(x,[])): L|={(('own' if x==k else re.sub('<.*','',x)),s) for s in b[2][x]}
            for y in b[1].get(x,()):
                if y not in seen: seen.add(y); q.append(y)
        for y in L: T[y]+=1; E[y]=k
print('keys with a failed lookup that lost the certificate',n)
for y,c in T.most_common(25): print(c,*y,'| e.g.',re.sub(r'std::|__detail::','',E[y])[:110])
