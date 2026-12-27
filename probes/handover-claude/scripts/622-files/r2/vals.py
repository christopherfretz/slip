# every image that the judged control publishes on merge B and not on WP-622 alone: values with four compilers, -O0 and -O2
import json,subprocess,os,glob,concurrent.futures as cf
S='$BUILD/622-scratch/'; J=lambda t:{(d['case'],d['std'],d['mode']):d for d in map(json.loads,open(S+t+'.jsonl'))}
a=J('m1'); T=[]
seen=set()
for t in('b636d','b636'):
    for k,d in J(t).items():
        if k[1]=='23' and k not in seen and d['state']!='nothing' and a[k]['state']=='nothing': seen.add(k); T.append((t,k))
def v(w,k):
    out={}
    for side in('src','img/src'):
        s=f'{w}/{side}'; tus=sorted(f'{s}/{f}' for f in os.listdir(s) if f.endswith('.cpp'))
        for cc in('clang++-19','clang++-22','g++-13','g++-14'):
            for o in('-O0','-O2'):
                e=f'{w}/v-{side[:3]}-{cc}{o}'
                r=subprocess.run([cc,'-std=c++'+k[1],o,'-w','-I'+s,'-o',e]+tus,capture_output=True,text=True)
                out[side[:3],cc,o]=subprocess.run([e]).returncode if r.returncode==0 else 'NO'
                if r.returncode==0: os.remove(e)
    return out
def one(x):
    t,k=x; return k,v(f'{S}p-{t}/{k[0]}-{k[1]}-{k[2]}',k)
bad=0; f=open(S+'vals.jsonl','w')
with cf.ThreadPoolExecutor(6) as ex:
    for k,o in ex.map(one,T):
        vs=set(map(str,o.values())); ok=len(vs)==1 and 'NO' not in vs; bad+=not ok
        f.write(json.dumps([k,{'|'.join(q):r for q,r in o.items()}])+'\n')
        if not ok: print('DIFF',k,{'|'.join(q):r for q,r in o.items()})
print(len(T),'images, not one value in all:',bad)
