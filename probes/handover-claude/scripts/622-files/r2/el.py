import re,importlib.util,sys,os
src=open('$BUILD/622-scratch/att.py').read().split('only=sys.argv')
g={}; exec(src[0],g); P=g['P']; P.clear()
for c in open('$BUILD/wt/622/crates/slip_cli/tests/verify/wp622_cases/entity_lines.txt').read().split('=== ')[1:]:
    ps=c.split('--- '); n,want=ps[0].strip().split('\nwant '); f=dict(p.split('\n',1) for p in ps[1:])
    P[n.replace(' ','-')]=(f['pre'],f['post'],f['rule'],{})
sys.argv=['x']; exec('only=sys.argv'+src[1],g)
