import sys,json; sys.argv0=0
import clos
from concurrent.futures import ThreadPoolExecutor
lab,slip,src=sys.argv[1:4]
W={(r['name'],r['std']) for r in map(json.loads,open(src)) if r['st']=='WRONG'}
P=[p for p in clos.progs(sorted({s for _,s in W})) if (p[0],p[1]) in W]
with ThreadPoolExecutor(2) as e:
    for r in e.map(clos.one,[(p,slip,m) for p in P for m in('ord','lad')]): print(lab,r['name'],r['std'],r['mode'],r['st'],r['pre'],r.get('post'),r.get('stop'),r.get('rej')[-1:] if r.get('rej') else '',r.get('pins'),r.get('nv')[-1:] if r.get('nv') else '',flush=True)
