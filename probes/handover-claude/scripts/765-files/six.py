import subprocess as sp,os,shutil,json
S='$BUILD/753-scratch/dump/'; CC=('clang++-19','g++-13','g++-14')
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
def vals(d):
    o=[]
    for c in CC:
        r=sp.run([c,'-w','-std=c++20','-I'+d+'/dep',d+'/own/main.cpp','-o',d+'/x'],capture_output=True); o.append(sp.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
for n in('source_late','other_class','deduction','requires','later_class','later_alias'):
  for form in('as is','function first'):
    dep=open(S+n+'/dep.h').read(); m=open(S+n+'/main.cpp').read()
    if form!='as is':
        inc='#define SECOND\n#include "dep.h"\n'; assert inc in m; m=m.replace(inc,'')
        k=m.index('int run()'); m=m[:k]+inc+m[k:]
    res=[]
    for mo,a in M.items():
        d=f'{os.getcwd()}/w/{n}-{form[:2]}-{mo}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
        open(d+'/dep/dep.h','w').write(dep); open(d+'/own/main.cpp','w').write(m)
        json.dump([{'directory':d,'file':d+'/own/main.cpp','arguments':['clang++-19','-std=c++20','-I'+d+'/dep','-c',d+'/own/main.cpp']}],open(d+'/c.json','w'))
        v=vals(d)
        sp.run(['$BUILD/764-scratch/slip-main-daaebf90b6','migrate','run','--db',d+'/c.json','--from','legacy','--to','acme','--owned',d+'/own','--readonly',d+'/dep','--closed-world','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',d,*a],env=env,capture_output=True)
        w=None
        if os.path.exists(d+'/p') and os.path.getsize(d+'/p'): sp.run(['patch','-s','-p0','-i',d+'/p'],cwd=d,check=True); w=vals(d)
        res.append(f'{mo} {w}')
    # hand image
    d=f'{os.getcwd()}/w/hand'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
    open(d+'/dep/dep.h','w').write(dep); open(d+'/own/main.cpp','w').write(m.replace('legacy','acme'))
    print(n,'|',form,'|',v,'| hand',vals(d),'|',' | '.join(res),flush=True)
