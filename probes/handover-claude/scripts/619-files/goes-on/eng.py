import sys,os,json,subprocess,shutil,re,importlib
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$BUILD/hdr-scratch/gon'); P={}
for m in('gon','four'): P.update(importlib.import_module(m).P)
S={'774':'$BUILD/hdr-scratch/slip-774','main':'$BUILD/772/slip-main-7da4ef7ff6'}
M={'engine':['--judged-control'],'ladders':['--site-ladders'],'ordinary':[]}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'; R='$BUILD/hdr-scratch/w/four'; shutil.rmtree(R,ignore_errors=True)
def go(a):
    b,m,std,e,cc=a; d=f'{R}/{b}-{m}-{std}-{e}-{cc}'; os.makedirs(d+'/s/dep'); dep,pre=P[e][:2]
    open(d+'/s/dep/d.h','w').write(dep); open(d+'/s/m.cpp','w').write('#include "dep/d.h"\n'+pre)
    json.dump([dict(directory=d+'/s',file='m.cpp',arguments=[cc,'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13','-std='+std,'-c','m.cpp'])],open(d+'/c.json','w'))
    p=subprocess.run([S[b],'migrate','run','--closed-world','--db','c.json','--from','legacy','--to','acme','--owned','s','--readonly','s/dep','--store','st','-j','1','--patch','p','--summary','q','--relative-to','s','--judge-rounds','40',*M[m]],cwd=d,env=env,capture_output=True,text=True)
    try: q=json.load(open(d+'/q')).get('stop_reason')
    except Exception: q='ERR '+(p.stderr or p.stdout)[-200:]
    pub=os.path.exists(d+'/p') and os.path.getsize(d+'/p'); v='-'
    if pub:
        shutil.copytree(d+'/s',d+'/i'); r=subprocess.run(['patch','-p1','-s','-i','../p'],cwd=d+'/i',capture_output=True,text=True)
        if r.returncode: r=subprocess.run(['patch','-p0','-s','-i','../p'],cwd=d+'/i',capture_output=True,text=True)
        v=[]
        for x in 'si':
            c=subprocess.run(['g++-13','-std='+std,'-w','m.cpp','-o',f'../{x}.x'],cwd=f'{d}/{x}',capture_output=True); v.append('NB' if c.returncode else subprocess.run([f'{d}/{x}.x']).returncode)
    return b,m,std,e,cc,q,'PUBLISHED' if pub else '-',v
J=[(b,m,s,e,'g++-13') for e in P for s in('c++20','c++23') for m in M for b in S]
with ThreadPoolExecutor(12) as ex:
    for r in ex.map(go,J): print(*r)
