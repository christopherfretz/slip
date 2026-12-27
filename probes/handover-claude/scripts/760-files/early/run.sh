#!/bin/bash
# bash run.sh [out dir]: writes every program (src = as it is, img = legacy renamed to acme in the owned files) and prints its value
# with clang++-19, g++-13 and g++-14, before -> after the move, per standard. "error" = does not compile. A run takes about a minute.
python3 -I - "$(cd "$(dirname "$0")"; pwd)" "${1:-/tmp/early}" <<'P'
import sys,os,subprocess,re
from concurrent.futures import ThreadPoolExecutor
here,out=sys.argv[1:]; g={}; exec(open(here+'/programs.py').read(),g); C=['clang++-19','g++-13','g++-14']
def value(d,t,c,s,k):
    x=f'{d}/{k}'; q=subprocess.run([c,'-std=c++'+s,'-w',f'-I{d}/{t}',f'{d}/{t}/m.cpp','-o',x],capture_output=True,text=True)
    if q.returncode: return 'error'
    return str(subprocess.run([x]).returncode)
def one(a):
    n,p=a; d=out+'/'+re.sub('[^a-z0-9]+','-',n.lower())
    for t in('src','img'):
        for f,x in p['files'].items():
            os.makedirs(os.path.dirname(f'{d}/{t}/{f}'),exist_ok=True)
            open(f'{d}/{t}/{f}','w').write(x.replace('legacy','acme') if t=='img' and not f.startswith('dep/') else x)
    r=[]
    for s in('17','20','23'):
        if int(s)<p['std']: continue
        v=['%s->%s'%tuple(value(d,t,c,s,f'{t}-{c}-{s}') for t in('src','img')) for c in C]; r.append((s,v))
    return n,r
print(f"{'program':44} std  "+'  '.join(f'{c:12}' for c in C))
with ThreadPoolExecutor(8) as e:
    for n,r in e.map(one,g['P'].items()):
        same=len({tuple(v) for _,v in r})==1
        for s,v in ([('all' if len(r)==3 else '20+',r[0][1])] if same else r): print(f'{n:44} {s:4} '+'  '.join(f'{x:12}' for x in v))
P
