import re,json,subprocess,os,shutil,sys
from concurrent.futures import ThreadPoolExecutor
src=open('$BUILD/wt/802t/crates/slip_cli/tests/migrate_run/guide_constraint_rows.rs').read()
R='$BUILD/802-scratch/adl/g'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def const(n):
    m=re.search(r'const '+n+r': &str = "(.*?)";\n',src,re.S); return re.sub(r'\\\n\s*','',m.group(1)).replace('\\n','\n').replace('\\"','"')
def table(n):
    b=src[src.index('const '+n+':'):]; b=b[:b.index('\n];')]
    s=re.findall(r'"((?:[^"\\]|\\.)*)"',b,re.S); return [tuple(s[i:i+3]) for i in range(0,len(s),3)]
P={}
def ear(k,u): return const('EARLIER').replace('@K@',k),const('DEDUCES').replace('@USE@',u)
for n in('START','KEPT'):
    for a,k,u in table(n): P[f'{n}-{a}']=ear(k,u)
P['wrong-fold']=(const('TUP').replace('@','*'),const('USES_TUP'))
P['wrong-three']=(const('THREE'),const('USES_THREE'))
P['right']=(const('TUP').replace('@','%'),const('USES_TUP'))
P['small']=('',const('SMALL'))
B={'main':'$BUILD/results/slip-main-778508034c','port':'$BUILD/802-scratch/bin/slip-802trial'}
CC={'clang19':'/usr/bin/clang++-19','gcc13':'/usr/bin/g++-13'}
M={'engine':['--judged-control'],'ladders':['--site-ladders'],'ordinary':[]}
def val(cc,std,h,m,d):
    os.makedirs(d+'/dep',exist_ok=True); open(d+'/dep/shape.h','w').write(h); open(d+'/m.cpp','w').write('#include "dep/shape.h"\n'+m)
    p=subprocess.run([cc,'-std='+std,'-w',d+'/m.cpp','-o',d+'/x'],capture_output=True,text=True)
    return 'CE' if p.returncode else subprocess.run([d+'/x']).returncode
def one(j):
    k,cc,std,mode,b=j; h,m=P[k]; d=f'{R}/{k}-{cc}-{std}-{mode}-{b}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/src/dep')
    open(d+'/src/dep/shape.h','w').write(h); open(d+'/src/m.cpp','w').write('#include "dep/shape.h"\n'+m); open(d+'/policy','w').write('')
    json.dump([{'directory':d+'/src','file':d+'/src/m.cpp','arguments':[CC[cc],'-std='+std,'-c',d+'/src/m.cpp']}],open(d+'/db.json','w'))
    a=[B[b],'migrate','run','-j','1','--from','legacy','--to','acme','--judge-rounds','40',*M[mode]]
    for x,v in(('--policy','policy'),('--db','db.json'),('--owned','src'),('--readonly','src/dep'),('--store','store'),('--summary','summary.json'),('--patch','final.patch'),('--vfs','vfs.json'),('--declared','declared')): a+=[x,f'{d}/{v}']
    p=subprocess.run(a,capture_output=True,text=True,env=env)
    try: s=json.load(open(d+'/summary.json'))['stop_reason']
    except Exception: s='ERR '+p.stderr[-150:]
    pub=os.path.exists(d+'/final.patch') and os.path.getsize(d+'/final.patch')>0
    return j,s,pub
if __name__=='__main__':
    print(list(P))
    for k in P:
        h,m=P[k]; print(k,{(c,s):(val(CC[c],s,h,m,f'{R}/v/{k}{c}{s}a'),val(CC[c],s,h,m.replace('legacy','acme'),f'{R}/v/{k}{c}{s}b')) for c in CC for s in('c++20','c++23')})
    J=[(k,c,s,mo,b) for k in P for c in CC for s in('c++20','c++23') for mo in M for b in B]
    with ThreadPoolExecutor(8) as e: res={j:(s,p) for j,s,p in e.map(one,J)}
    for k in P:
      for c in CC:
        for s in('c++20','c++23'):
          for mo in M:
            a,b=res[k,c,s,mo,'main'],res[k,c,s,mo,'port']
            print(k,c,s,mo,'main',a,'port',b,'<<<<' if a!=b else '')
