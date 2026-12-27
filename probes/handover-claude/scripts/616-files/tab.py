import sys,re,collections
d=collections.OrderedDict()
for f in sys.argv[1:]:
    for l in open(f):
        m=re.match(r'^(\S+)\s+(ord|jud|r9|ind)\s+(.*)',l)
        if not m: continue
        n,k,r=m.groups()
        r='WRONG' if r.startswith('***') else 'pub' if r.startswith('published') else 'none' if r.startswith('nothing') else r[:14]
        b=n[:-2] if n.endswith('.r') else n
        d.setdefault(b,{})[(f,k,n.endswith('.r'))]=r
ks=[(f,k) for f in sys.argv[1:] for k in ('ord','jud','r9','ind')]
for b in sorted(d):
    print(f'{b:24}',' '.join(f"{f[:3]}/{k}:{d[b].get((f,k,False),'-')}/{d[b].get((f,k,True),'-')}" for f,k in ks if (f,k,False) in d[b] or (f,k,True) in d[b]))
