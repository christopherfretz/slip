import glob,json,subprocess,sys,collections as C
from concurrent.futures import ThreadPoolExecutor
f=lambda p:(p,json.loads(subprocess.run(['nice','$BUILD/755-scratch/slip-e-1482c6ac5d','dump',p],capture_output=True).stdout)['sections'])
n=0; bad=[]; k=C.Counter(); st=C.Counter()
with ThreadPoolExecutor(4) as e:
    for p,s in e.map(f,glob.glob(sys.argv[1])):
        n+=1; st[json.dumps(s.get('outcome'))[:80]]+=1; c={x['name']:x['value'] for x in s['counters']}
        for q in('digest.operands.names.unclaimed','digest.instantiated.unheld'):
            if c.get(q) is None: k[q,'absent']+=1
            elif c[q]: bad.append((q,c[q],p[-40:]))
            else: k[q,0]+=1
print(n,dict(st),dict(k),bad)
