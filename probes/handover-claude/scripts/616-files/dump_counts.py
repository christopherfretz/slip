"""dump_counts.py <store> : from the map.0 shards: per cause readers/keys; per class readers/units"""
import json,subprocess,sys,pathlib,collections
from concurrent.futures import ThreadPoolExecutor
st=pathlib.Path(sys.argv[1]); fs=[f for f in st.rglob('*.shard')]
def one(f):
    p=subprocess.run(['$BUILD/616-scratch/slip-main','dump',str(f)],capture_output=True,text=True)
    if p.returncode: return None
    d=json.loads(p.stdout)['sections'] if False else json.loads(p.stdout)
    s=d['sections']; h=s['header']
    c={x['name']:x['value'] for x in s.get('counters',[]) if x['name'].startswith(('digest.cause','digest.indet'))}
    g=collections.Counter()
    def walk(o):
        if isinstance(o,dict):
            if 'indeterminate' in o and 'class' in o and isinstance(o['indeterminate'],int): g[o['class']]+=o['indeterminate']
            for v in o.values(): walk(v)
        elif isinstance(o,list):
            for v in o: walk(v)
    walk({k:v for k,v in s.items() if k.startswith('digest')})
    m=(s.get('inputs') or [{}])[0].get('path')
    return (h.get('phase'),h.get('round'),h.get('observer'),s['outcome']['status'],c,dict(g),m)
with ThreadPoolExecutor(12) as ex: R=[r for r in ex.map(one,fs) if r]
json.dump(R,open(sys.argv[2],'w'))
print(len(fs),len(R),collections.Counter((r[0],r[1],r[3],bool(r[4])) for r in R))
