import json,sys,re,collections
D='$NOTES/579-files/'
K=('exit','published','stop','pins','diff','pre','post','verify')
def load(f):
    out={}
    for l in open(f):
        r=json.loads(l); r['err']=re.sub(r'^.*slip: ','',r.get('err','')) if 'mainok' not in r['prog'] else 'X'; out[(r['prog'],r['mode'])]=r
    return out
def wrong(A): return sorted(k for k,r in A.items() if r.get('published') and (r['pre']!=r['post'] or r['verify']!='verified'))
def d(name,A,B):
    ks=sorted(set(A)&set(B)); ch=[]
    for k in ks:
        x={q:(A[k].get(q),B[k].get(q)) for q in K+('err','jr') if A[k].get(q)!=B[k].get(q)}
        if x: ch.append((k,x))
    print(f'== {name}: common {len(ks)}, only-left {len(set(A)-set(B))}, only-right {len(set(B)-set(A))}, changed {len(ch)}')
    for k,x in ch: print('  ',*k,json.dumps(x)[:700])
if __name__=='__main__':
    L={}
    for a in sys.argv[1:]:
        n,f=a.split('='); L[n]=load(f)
        print(n,len(L[n]),'published',sum(bool(r.get('published')) for r in L[n].values()),'wrong',wrong(L[n]))
    ns=list(L)
    for i in range(0,len(ns)-1): 
        for j in range(i+1,len(ns)): d(f'{ns[i]} -> {ns[j]}',L[ns[i]],L[ns[j]])
