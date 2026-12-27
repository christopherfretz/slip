import sys; sys.argv=['x']; sys.path.insert(0,'$BUILD/779-scratch')
import w636 as w
def own(p):
    q=dict(p); q['m.cpp']=q['m.cpp'].replace('int n();\nint main() {','int own() { return 0; } }\nint n();\nint main() {').replace('}\nint own','int own').replace('+ n();','+ n() + legacy::own();'); return q
w.P['earlyown6']=own(w.early(6)); w.P['mixown6']=own(w.mix(6)); w.P['ownt']=w.base(10); w.P['ownmix']=w.mix(10); w.P['ownnest']=w.nest(10,True)
from concurrent.futures import ThreadPoolExecutor
J=[(n,s,b,t) for n,bs in (('earlyown6',(8,9,10)),('mixown6',(8,9,10)),('ownt',(8,)),('ownmix',(5,6,7,8)),('ownnest',(6,7,8,9))) for s in ('c++20',) for b in bs for t in w.EXE]
with ThreadPoolExecutor(6) as ex:
    for a,r in ex.map(w.run,J): print(*a,*(r if isinstance(r,tuple) else (r,)),flush=True)
