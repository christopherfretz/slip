import json,os,pathlib,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
slip,eng='$BUILD/569-scratch/slip-567','$BUILD/scratch/inj/slip-eng'; W='$BUILD/wt/631'; S='4b25a1477207950ccbff81544ed13253cfba32f5'
def show(p): return subprocess.run(['git','-C',W,'show',f'{S}:probes/631/order/{p}'],capture_output=True,text=True,check=True).stdout
N=['swap','swap_dep','cross','cross_dep','sa_cross','grain','ctl']; SRC={n:{'dep/d.h':show(n+'/dep/d.h'),'m.cpp':show(n+'/pre/m.cpp')} for n in N}
def one(j):
    n,mode,std=j; d=pathlib.Path(f'r/{n}-{mode}-{std}').resolve(); shutil.rmtree(d,ignore_errors=True); s=d/'src'; (s/'dep').mkdir(parents=True)
    for f,t in SRC[n].items(): (s/f).write_text(t)
    c=s/'compile_commands.json'; c.write_text(json.dumps([{"directory":str(s),"file":str(s/'m.cpp'),"arguments":["/usr/bin/clang++-19",f"-std=c++{std}",f"-I{s}",f"-I{s}/dep","-c",str(s/'m.cpp')]}]))
    p=subprocess.run([eng if mode=='eng' else slip,'migrate','run','--from','legacy','--to','acme','-j','1','--db',c,'--owned',s,'--readonly',s/'dep','--store',d/'st','--patch',d/'p','--summary',d/'s.json','--relative-to',s]+{'ord':[],'lad':['--site-ladders','--judge-rounds','10'],'eng':['--judged-control','--judge-rounds','40']}[mode],capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'),timeout=600)
    Z=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {'stop_reason':p.stderr[-150:]}; z=Z.get('stayer_census') or {}; o=[]
    for x,post in((s,0),(d/'im',1)):
        if post:
            t=(d/'p').read_text() if (d/'p').exists() else ''
            if not t: o.append('unpublished'); continue
            shutil.copytree(s,x); subprocess.run(['patch','-p0','-s','-d',str(x)],input=t,text=True)
        for cc in('clang++-19','g++-14'):
            q=subprocess.run([cc,f'-std=c++{std}','-w',f'-I{x}',f'-I{x}/dep',str(x/'m.cpp'),'-o',str(d/'x')],capture_output=True); o.append('REJ' if q.returncode else subprocess.run([str(d/'x')]).returncode)
    return n,mode,std,Z.get('stop_reason'),'movers',z.get('movers'),'pre',o[:2],'post',o[2:]
with ThreadPoolExecutor(5) as x:
    for r in x.map(one,[(n,m,s) for n in N for m in('ord','lad','eng') for s in('17','20','23')]): print(*r,flush=True)
