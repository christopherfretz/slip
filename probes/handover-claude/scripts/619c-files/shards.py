# shards.py <store>: outcome per unit, by status and first error; and how many units read <compare>/<expected>/print
import sys,subprocess,json,collections,glob,os
S='$BUILD/target/main/release/slip'; c=collections.Counter(); bad=[]; h=collections.Counter()
fs=[os.path.join(d,f) for d,_,x in os.walk(sys.argv[1]+'/shards') for f in x]
for f in fs[:int(sys.argv[2]) if len(sys.argv)>2 else None]:
    d=json.loads(subprocess.run([S,'dump',f],capture_output=True,text=True).stdout)
    s=d['sections']; o=s['outcome']; c[o['status']]+=1
    p=[i['path'] for i in s['inputs']]
    for n in ('compare','bits/ranges_base.h','expected','bits/stl_pair.h'):
        h[n]+=any(q.endswith('/c++/14/'+n) for q in p)
    if o['status']!='ok': bad.append((next((q for q in p if q.endswith(('.cpp','.cc','.c'))),'?'),o['errors'],o['message'][:300]))
print(len(fs),dict(c),dict(h))
for b in sorted(bad): print(b)
