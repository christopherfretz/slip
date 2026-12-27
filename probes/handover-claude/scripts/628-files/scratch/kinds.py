import json,os,subprocess,collections,sys
from concurrent.futures import ThreadPoolExecutor
root,txt=sys.argv[1:3]
L=[l.split() for l in open(txt) if ' run=' in l]
def one(l):
    d=f"{root}/{l[1]}-{l[2]}-{'o' if l[3]=='ord' else 'l'}"; ks=[]; err=''
    for r,_,fs in os.walk(d+'/store/shards'):
        if '/verify' not in r: continue
        for f in fs:
            if f.endswith('.shard'):
                j=json.loads(subprocess.run(['./slip-f1a','dump',r+'/'+f],capture_output=True,text=True).stdout)['sections']
                k=j.get('verdict',{}).get('kind','none'); ks.append(k)
                if k=='none': err=json.dumps({x:y for x,y in j.items() if x not in('tool','inputs')})[:300]
    return l[0],l[1],tuple(sorted(ks)),err
with ThreadPoolExecutor(6) as e: R=list(e.map(one,L))
c=collections.Counter((a,k) for a,n,k,_ in R)
for k,v in sorted(c.items()): print(v,k)
seen=collections.Counter(n for a,n,k,e in R if 'none' in k); print(dict(seen))
print(next((e for *_,e in R if e),''))
