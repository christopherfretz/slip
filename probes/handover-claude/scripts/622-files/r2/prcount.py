import json,collections
SKIP={'ch-constexpr-pick','ch-plain','cu-c-target-legacy','cs-m-plain'}
rd=lambda t:{(d['case'],d['std'],d['mode']):d for d in map(json.loads,open(t+'.jsonl')) if d['case'] not in SKIP}
a,b=rd('f1main'),rd('f2a'); V={}
for m in('judged','ladders','ordinary'):
    T=collections.Counter(); L=collections.defaultdict(list)
    for (c,s,md),x in a.items():
        if md!=m or s!='20' or (c,s,md) not in b: continue
        y=b[c,s,md]; T[x['state'],y['state']]+=1; L[x['state'],y['state']].append(c)
    print(m,sum(T.values()),dict(T))
    print('  lost:',L['same','nothing']); print('  wrong still:',L['WRONG','WRONG'])
    V[m]=set(L['same','nothing'])
print('programs',len({k[0] for k in b}))
# by standard
S=collections.defaultdict(dict)
for (c,s,m),d in b.items(): S[c,m][s]=(d['state'],d['verdict'])
for k,v in S.items():
    if len(set(v.values()))>1: print('std differs',k,v)
