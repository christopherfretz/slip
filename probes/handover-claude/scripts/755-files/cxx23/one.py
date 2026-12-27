# one.py <bin label=path,...> <words> <stds> <headers> <modes>: one owned struct beside one standard header
import json,os,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
W='$BUILD/755-scratch/one/'; os.makedirs(W,exist_ok=True)
E={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; E['SLIP_HARNESS']='1'
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
G13=['--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13']
def one(t):
    (b,p),w,std,h,m=t; r=f'{W}{b}-{w}-{std}-{h or "none"}-{m}'; shutil.rmtree(r,ignore_errors=True); s=r+'/src'; os.makedirs(s)
    open(s+'/own.h','w').write('#pragma once\n'+(f'#include <{h}>\n' if h else '')+'namespace legacy { struct X { int v = 1; }; }\n'); open(s+'/m.cpp','w').write('#include "own.h"\nint main() { return legacy::X{}.v; }\n')
    fl=G13
    json.dump([{'directory':s,'file':s+'/m.cpp','arguments':[w,*fl,'-std='+std,'-I'+s,'-c',s+'/m.cpp']}],open(r+'/db.json','w'))
    subprocess.run([p,'migrate','run','--from','legacy','--to','acme','-j','1','--closed-world',*M[m],'--db',r+'/db.json','--owned',s,'--store',r+'/st','--summary',r+'/q','--relative-to',s,'--patch',r+'/p'],env=E,cwd=r,capture_output=True)
    q=json.load(open(r+'/q')) if os.path.exists(r+'/q') else {}
    inc=sorted({x for x in re.findall(r'c\+\+/(\d+)/',json.dumps(q))})
    pub=os.path.exists(r+'/p') and os.path.getsize(r+'/p')>0
    cs=sorted({(x.get('kind') or '')+'/'+str(x.get('cause')) for x in q.get('judge_unattributed_observers',[]) if isinstance(x,dict)})
    shutil.rmtree(r+'/st',ignore_errors=True)
    return f"{b} word {w:10} {std:8} <{h or '-'}> {m:8} {'PUBLISHED' if pub else 'nothing':9} {q.get('stop_reason')} libstdc++ {inc} {cs}"
a=sys.argv; T=[(tuple(b.split('=')),w,s,h.strip('-'),m) for b in a[1].split(',') for w in a[2].split(',') for s in a[3].split(',') for h in a[4].split(',') for m in a[5].split(',')]
with ThreadPoolExecutor(4) as ex:
    for x in ex.map(one,T): print(x,flush=True)
