import json,collections,sys
rd=lambda t:{(d['case'],d['std'],d['mode']):d for d in map(json.loads,open('$BUILD/622-scratch/'+t+'.jsonl'))}
a,b=map(rd,sys.argv[1:3]); T=collections.Counter()
for k in b:
    if k in a:
        x,y=a[k],b[k]; q=(k[2],x['state'],x['verdict'],y['state'],y['verdict']); T[q]+=1
        if q[1:3]!=q[3:5] and (y['state'],y['verdict'])!=('same','verified') : print(*k,*q[1:],y['stop'],y.get('stale'))
[print(c,k) for k,c in sorted(T.items(),key=str)]
