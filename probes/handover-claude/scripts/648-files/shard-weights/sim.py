import json,re,collections,subprocess,sys
S='$BUILD/648-scratch/'
def table(sha):
    t=subprocess.run(['git','-C','$BUILD/wt/648s2','show',sha+':bench/ci-shards.toml'],capture_output=True,text=True).stdout
    T=dict(default=30.0,fixed={},split={},tests={},binaries={}); sec=None
    for l in t.splitlines():
        l=l.split('#')[0].strip()
        if not l: continue
        m=re.match(r'\[(\w+)\]',l)
        if m: sec=m[1]; continue
        k,v=[x.strip() for x in l.split('=')]; k=k.strip('"')
        if sec is None:
            T[k]=float(v)
        else: T[sec][k]=True if v=='true' else float(v)
    return T
def weights(items,T):
    n=collections.defaultdict(lambda:[0,0]); bk=lambda i:'::'.join(i.split('::')[:3])
    for i in items:
        if bk(i)!=i:
            if i in T['tests']: n[bk(i)][0]+=T['tests'][i]
            else: n[bk(i)][1]+=1
    w={}
    for i in items:
        b=bk(i)
        if b==i: w[i]=T['binaries'].get(b,T['default'])
        elif i in T['tests']: w[i]=T['tests'][i]
        else: w[i]=max(.1,(T['binaries'].get(b,T['default'])-n[b][0])/n[b][1])
    return w
def key(i):
    p=i.split('::'); b='::'.join(p[:3]); return (b,) if b==i else (b,'::'.join(p[3:]))
def part(items,T):
    # derive Ord: enum variant Binary < Test
    w=weights(items,T); o=sorted(items,key=lambda i:(-w[i],len(key(i)),key(i)))
    load=[T['fixed'].get('kiln',0),0,0,0]; s=[[],[],[],[]]
    for i in o:
        b=min(range(4),key=lambda k:(load[k]+w[i],k)); load[b]+=w[i]; s[b].append(i)
    return s,load,w
def acc(r,k=1): return json.load(open(f'{S}ci/{r}/gate-kiln-{k}/accounting/kiln.{k}-of-4.json'))
if __name__=='__main__':
    for r,sha in(('main','f0f3e35521'),('head','befd4f7185')):
        T=table(sha); s,l,w=part(acc(r)['items'],T)
        print(r,[round(x) for x in l],[set(s[k])==set(x if isinstance(x,str) else x.get('item') or x.get('name') for x in acc(r,k+1)['ran']) for k in range(4)])
