import json,copy
from sim import *
import re
P=[json.loads(l) for l in open('$BUILD/648-scratch/pt/pt.jsonl')]
K=lambda p:('slip_refactor' if p['b'] in('relocate_blocks','relocate_refusals') else 'slip_cli')+'::test::'+p['b']
D={K(p)+('::'+p['t'] if p['t'] else ''):(p['cpu'],p['gcc']) for p in P}
C=.91; T=table('f0f3e35521')
MI,HI=set(acc('main')['items']),set(acc('head')['items']); U=sorted(MI|HI)
wm=weights(sorted(MI),T)
bk=lambda i:'::'.join(i.split('::')[:3])
truth={}
for i in U:
    if i in D:
        c,g=D[i]
        base=T['tests'].get(i) if i!=bk(i) else T['binaries'][i]
        truth[i]=(base if base else C*(c-g))+C*g
    else: truth[i]=wm.get(i,C*.1)
def show(n,T2):
    s,l,w=part(U,T2)
    L=[T['fixed']['kiln'] if k==0 else 0 for k in range(4)]
    for k in range(4): L[k]+=sum(truth[i] for i in s[k])
    print(n,'expected',[round(x) for x in l],'true',[round(x) for x in L],'spread',round(max(L)-min(L)),'max-mean',round(max(L)-sum(L)/4),'sum',round(sum(L)))
    return L
# without the change's cost: does main's own table balance?
def base_truth():
    s,l,w=part(U,T); return [round(sum(truth[i]-(C*D[i][1] if i in D else 0) for i in s[k])+(T['fixed']['kiln'] if k==0 else 0)) for k in range(4)]
print('main table, no gcc',base_truth())
show('main table',T)
N=copy.deepcopy(T)
ch=[];new=[]
for i,(c,g) in D.items():
    if i==bk(i):
        v=round(truth[i],1)
        if abs(v-T['binaries'][i])>=1: N['binaries'][i]=v; ch.append((i,T['binaries'][i],v))
    elif i in T['tests']:
        v=round(truth[i],1)
        if v!=T['tests'][i]: N['tests'][i]=v; ch.append((i,T['tests'][i],v))
    elif truth[i]>=10: N['tests'][i]=round(truth[i],1); new.append((i,round(truth[i],1)))
for b in('slip_cli::test::relocate_render_verify','slip_cli::test::migrate_run'):
    v=round(sum(truth[i] for i in U if bk(i)==b),1); 
    add=round(C*sum(g for i,(c,g) in D.items() if bk(i)==b),1); neu=round(sum(C*(D[i][0]-D[i][1]) for i in D if bk(i)==b and i not in MI),1)
    print(b,T['binaries'][b],'gcc',add,'new tests',neu,'->',round(T['binaries'][b]+add+neu,1),'(sum truth',v,')')
    N['binaries'][b]=round(T['binaries'][b]+add+neu,1)
show('proposed',N)
M=copy.deepcopy(T)
for b in N['binaries']: M['binaries'][b]=N['binaries'][b]
show('only [binaries]',M)
Q=copy.deepcopy(T)
for b in('slip_cli::test::verify','slip_refactor::test::relocate_refusals'): Q['binaries'][b]=N['binaries'][b]
show('only two whole',Q)
json.dump(dict(ch=ch,new=new),open('prop.json','w'),indent=0)
for x in ch: print(*x)
print('NEW'); [print(*x) for x in new]
