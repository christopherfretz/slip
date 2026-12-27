import json,sys
S='$BUILD/622-scratch/'; tags=sys.argv[2].split(','); std=sys.argv[1]; pat=sys.argv[3] if len(sys.argv)>3 else ''
D={}
for t in tags:
    for l in open(S+t+'.jsonl'):
        d=json.loads(l)
        if d['std']==std: D[t,d['case'],d['mode']]=d
def v(x):
    if x is None: return '-'
    o=[]
    for k in('clang19','gcc13','gcc14','gcc16'):
        y=x.get(k); o.append('x' if isinstance(y,str) else str(y))
    return '/'.join(o)
seen=[]
for (t,c,m) in D:
    if c not in seen and pat in c: seen.append(c)
for c in seen:
    b=next(d for (t,k,m),d in D.items() if k==c)['before']; print(f'{c}  before {v(b)}')
    for t in tags:
        print('   %-9s'%t[-6:],' | '.join('%s %s %s %s%s'%(m[:3],d['stop'],v(d['after']),d['verdict'] or '','' if d['state']!='WRONG' else ' **WRONG**') if (d:=D.get((t,c,m))) else m[:3]+' ?' for m in('judged','ladders','ordinary')))
