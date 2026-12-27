"""cmp622.py <tag a> <tag b> [std...]: every cell whose state or verdict differs, and the totals"""
import json,sys,collections
S='$BUILD/622-scratch/'
def rd(t): return {(d['case'],d['std'],d['mode']):d for d in map(json.loads,open(S+t+'.jsonl'))}
a,b=rd(sys.argv[1]),rd(sys.argv[2]); std=sys.argv[3:] or ['17','20','23']
v=lambda d:' | '.join(str(d['after'][k])[:40] for k in ('clang19','gcc14')) if d['after'] else '-'
T=collections.Counter()
for k in a:
    if k not in b or k[1] not in std: continue
    x,y=a[k],b[k]; T[(k[2],x['state'],x['verdict'],'->',y['state'],y['verdict'])]+=1
    if (x['state'],x['verdict'])!=(y['state'],y['verdict']): print(*k,':',x['state'],x['verdict'],v(x),x['stop'],'->',y['state'],y['verdict'],v(y),y['stop'])
print()
for k,n in sorted(T.items(),key=str): print(n,*k)
