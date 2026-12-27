import sys,opr4,g
from g import ThreadPoolExecutor,go
for n in list(g.P):
    if n!='wrong-early': del g.P[n]
for s in ('17','20','23'):
    if sys.argv[1]=='hand': print(go(('hand','wrong-early',s)))
    else:
        for m in ('eng','lad'): print(go(('run','wrong-early',s,sys.argv[2],'m',m)))
