# split.py <mainrows.json> <portrows.json> [names dir]: the count, main's records beside the port's, on ONE image; both from the judge's own shards
import json,sys,glob,re,collections
M,P=(json.load(open(a)) for a in sys.argv[1:3]); FORM=re.compile(r'bindings in the match of .*FindFirstPrinter<'); nm={}
for o in ('ff','few','few2'):
    for q in glob.glob(f'$BUILD/802-scratch/ends/{o}/one/*.log'):
        m=re.search(r'^peak_rss \d+ (.*)$',open(q).read(),re.M)
        if m: nm[q.split('/')[-1][:-4]]=m.group(1).split('/llvm/src/')[-1]
def cls(r): return 'accepted with equal undecided rows' if r['by_outcome'] else 'decided by the records' if r['kind']=='verified' else 'undecided, equal rows only' if not r['other'] and all(e for _,e,_ in r['und']) else 'a row differs' if r['kind'] else r['status']
C=collections.defaultdict(list); T=collections.Counter(); mu=pu=nd=fo=of=0; both=[n for n in M if n in P]
for n in both:
    m,p=M[n],P[n]; a,b=cls(m),cls(p); T[(a,b)]+=1; mu+=len(m['und']); pu+=len(p['und']); mk={k for k,_,_ in m['und']}; nd+=sum(not e for k,e,_ in p['und'] if k not in mk)
    f=[x for x in p['und'] if FORM.search(x[2])]; new=[x for x in p['und'] if x[0] not in mk]; nf=[x for x in new if FORM.search(x[2])]; fo+=bool(f); of+=bool(new) and len(new)==len(nf)
    if a!=b or a=='decided by the records': C[(a,b)].append((nm.get(n,n),len(m['und']),len(p['und']),'the form is the only undecided row' if f and len(f)==len(p['und']) else '',[x[:3:2] for x in p['other']][:4]))
print('main has',len(M),'| port has',len(P),'| both',len(both)); print('missing in the port, decided or accepted on main:',[n for n in M if n not in P and cls(M[n])!='undecided, equal rows only'])
for r,l in((M,'main, all it has'),(P,'port, all it has')): print(l,dict(collections.Counter(cls(x) for x in r.values())))
print('undecided rows in both: main',mu,'port',pu,'| new in the port and different on the two sides',nd,'| readers with the form',fo,'| readers whose only NEW rows are the form',of)
for (a,b),k in sorted(T.items()): print(f'  {k}  main: {a} | port: {b}')
for k,l in sorted(C.items()):
    print(*k,sep=' -> ')
    for x in sorted(l): print('   ',*x)
