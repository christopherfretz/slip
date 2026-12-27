import json,glob,sys,collections,re
def load(t):
    d=collections.defaultdict(list)
    for f in glob.glob(f'$BUILD/tokdef/log-{t}-migrate_run/*-*'):
        try: q=json.load(open(f))
        except Exception: continue
        if 'mode' not in q: continue
        k=re.sub(r'-\d+-\d+$','',q['dir'].rsplit('/',1)[-1])
        lim=[a for i,a in enumerate(q['args']) if i and q['args'][i-1]=='--judge-rounds']
        d[(k,q['mode'],tuple(q['std']),tuple(lim))].append((q['stop'],q['n'],q['patch']))
    return d
a,b=map(load,sys.argv[1:3]); same=0; diff=[]
for k in sorted(set(a)&set(b),key=str):
    if sorted(map(str,a[k]))==sorted(map(str,b[k])): same+=1
    else: diff.append((k,a[k],b[k]))
print('same',same,'diff',len(diff),'only',len(set(a)-set(b)),len(set(b)-set(a)))
for k,x,y in diff: print(k[0],k[1],k[2],k[3],x,'->',y)
