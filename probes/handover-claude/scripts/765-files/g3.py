import subprocess as sp,os,shutil,json,re
exec(open('t.py').read().split("C=[(")[0])
base={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; base['SLIP_HARNESS']='1'
import sys
EXTRA=sys.argv[1]=='theirs'
B=[('main','$BUILD/764-scratch/slip-main-daaebf90b6',None)]+[(m,'$BUILD/765-scratch/slip-v9',m) for m in('naive','inv')]+[('445','$BUILD/target/609j/release/slip',None)]
if not EXTRA: B=[('445','$BUILD/target/609j/release/slip',None)]; rows=[rows[0],rows[2]]
else:
    rows=[(q[5].split('/')[-1]+':'+q[0],q) for q in json.load(open('$BUILD/765-scratch/nd_naive.json')) if q[5].split('/')[-1]+':'+q[0] in('late-users:function','late-ways:inline_namespace','zz-completed:base','source:source_later')]; rows=[(n,[q[0],q[1].replace('template <class T> constexpr int f(T','template <class T> inline int f(T'),'#include "d.h"\n'+q[2].replace('dep/'+q[0]+'.h','d.h'),'#include "d.h"\n'+q[3].replace('dep/'+q[0]+'.h','d.h')],0) for n,q in rows]
for n,a,z in rows:
  for bn,slip,mode in B:
    d=os.getcwd()+'/g'; shutil.rmtree(d,ignore_errors=True)
    for x in('own','dep'): os.makedirs(d+'/s/'+x); os.makedirs(d+'/p/s/'+x)
    # the destination's late function lives in a read-only header
    def split(t):
        ls=t.split('\n'); i=[k for k,l in enumerate(ls) if 'return 9' in l][0]; dep=ls[i]; ls[i]='#include "d.h"'; return dep,'\n'.join(ls)
    if EXTRA: dep,t,u=a[1],a[2],a[3]
    else: dep,t=split(a); _,u=split(z)
    for r in(d+'/s',d+'/p/s'): open(r+'/dep/d.h','w').write(dep+'\n')
    open(d+'/s/own/a.cpp','w').write(t); open(d+'/p/s/own/a.cpp','w').write(u)
    json.dump([{'directory':d+'/s','file':d+'/s/own/a.cpp','arguments':['clang++-19','-std=c++20','-I'+d+'/s/dep','-c',d+'/s/own/a.cpp']}],open(d+'/c.json','w'))
    env=dict(base); 
    if mode: env['ZZ765']=mode
    pub=[]
    for mn,mo in(('eng',['--judged-control','--judge-rounds','40']),('lad',['--site-ladders','--judge-rounds','20']),('ord',[])):
        sp.run([slip,'migrate','run','--db',d+'/c.json','--from','legacy','--to','acme','--owned',d+'/s/own','--readonly',d+'/s/dep','--closed-world','--store',d+'/st'+mn,'-j','2','--patch',d+'/pt'+mn,'--summary',d+'/q'+mn,'--declared',d+'/d'+mn+'.decl','--relative-to',d+'/s',*mo],env=env,capture_output=True,text=True)
        try: e=json.load(open(d+'/q'+mn)).get('stop_reason')
        except Exception as x: e='no summary'
        val='nothing'
        if os.path.exists(d+'/pt'+mn) and os.path.getsize(d+'/pt'+mn):
            shutil.copytree(d+'/s',d+'/i'+mn); sp.run(['patch','-s','-p0','-i',d+'/pt'+mn],cwd=d+'/i'+mn); val=[]
            for c in('clang++-19','g++-13'):
                r=sp.run([c,'-w','-std=c++20','-I'+d+'/i'+mn+'/dep',d+'/i'+mn+'/own/a.cpp','-o',d+'/x']); val.append(sp.run([d+'/x']).returncode if r.returncode==0 else 'CE')
        pub.append(f'{mn} {e} {val}')
    decl=[d+'/d'+m+'.decl' for m in('eng','lad','ord') if os.path.exists(d+'/d'+m+'.decl')]
    p=sp.run([slip,'parse','-j','1','--db',d+'/c.json','--store',d+'/vs','--owned',d+'/s/own','--readonly',d+'/s/dep'],env=env,capture_output=True,text=True)
    plan=[l[5:].strip() for l in p.stdout.splitlines() if l.startswith('plan ')][0]
    v='no decl'
    if decl:
        q=sp.run([slip,'verify','-j','1','--plan',plan,'--store',d+'/vs','--root',d+'/s','--post',d+'/p/s','--declared',decl[-1],'--findings','20'],env=env,capture_output=True,text=True)
        v=[l[:170] for l in(q.stdout+q.stderr).splitlines() if l.startswith(('verdict','finding','slip:'))]
    print(n,'|',bn,'|',' ; '.join(pub),'| hand image:',v,flush=True)
