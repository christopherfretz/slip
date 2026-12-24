# far.py <std> <label> : chains that cross files, and files that fail one after the other; the limits come from T755CAP and T755SHARE
import re,sys,subprocess,os,json,shutil,time
std=sys.argv[1]; lab=sys.argv[2]; BIN=sys.argv[3]; ONLY=sys.argv[4] if len(sys.argv)>4 else '.'
O='#pragma once\n#define NS_OPEN namespace legacy {\n#define NS_CLOSE }\n'
def hdr(i,n,last):  # file i: kept Ki calls ai1, ai1 -> ... -> ain -> (next file's K, which is declared before) or a value
    t='#pragma once\n#include "dep/d.h"\n'+('' if last else f'#include "own/h{i+1}.h"\n')+'namespace legacy {\n'
    for j in range(n,0,-1):
        body=f'a{i}_{j+1}(t)' if j<n else ('int(sizeof(t)) + 1' if last else f'K{i+1}<T>{{}}.f(t)')
        t+=f'template <class T> int a{i}_{j}(T t) {{ return {body}; }}\n'
    return t+f'}}\nNS_OPEN\ntemplate <class T> struct K{i} {{ int f(T t) {{ return a{i}_1(t); }} }};\nNS_CLOSE\n'
def cross(files,n):
    F={f'own/h{i}.h':hdr(i,n,i==files) for i in range(1,files+1)}
    F['own/a.cpp']='#include "own/h1.h"\nint other();\nnamespace legacy { struct V { int v = 1; }; }\nint main() { legacy::V v; return legacy::K1<int>{}.f(3) + v.v + other(); }\n'
    F['own/b.cpp']='namespace legacy { struct Far { int n = 4; }; }\nint other() { return legacy::Far{}.n; }\n'; return F
def par(files,n):   # independent files, all fail at once: own/fI.cpp
    F={}; 
    for i in range(1,files+1): F[f'own/f{i}.cpp']=hdr(i,n,True)+f'int g{i}() {{ return legacy::K{i}<int>{{}}.f(3); }}\n'
    F['own/a.cpp']=''.join(f'int g{i}();\n' for i in range(1,files+1))+'int other();\nint main() { return other()'+''.join(f' + g{i}()' for i in range(1,files+1))+'; }\n'
    F['own/b.cpp']='namespace legacy { struct Far { int n = 4; }; }\nint other() { return legacy::Far{}.n; }\n'; return F
P={'one-10':cross(1,10),'one-11':cross(1,11),'one-45':cross(1,45),'cross-2x9':cross(2,9),'cross-5x9':cross(5,9),'cross-9x5':cross(9,5),'cross-20x2':cross(20,2),'cross-45x1':cross(45,1),'par-5x9':par(5,9),'par-5x12':par(5,12)}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','TM_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def find(o,k):
  if isinstance(o,dict):
    if k in o: yield o[k]
    for v in o.values(): yield from find(v,k)
  elif isinstance(o,list):
    for v in o: yield from find(v,k)
for n,F in P.items():
    if not re.search(ONLY,n): continue
    d=f'@WORK@/w/far-{lab}/{std}-{n}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep'); open(d+'/dep/d.h','w').write(O)
    for f,t in F.items(): open(d+'/'+f,'w').write(t)
    C=[f for f in F if f.endswith('.cpp')]
    json.dump([{'directory':d,'file':d+'/'+f,'arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/'+f]} for f in C],open(d+'/cdb.json','w'))
    v=lambda:[subprocess.run([d+'/x']).returncode if subprocess.run([c,'-std='+std,'-I'+d,*[d+'/'+f for f in C],'-o',d+'/x'],capture_output=True).returncode==0 else 'noc' for c in('clang++-19','g++-13','g++-14')]
    x=v(); t0=time.time(); subprocess.run([BIN,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,'--judged-control','--judge-rounds','40'],cwd=d,env=env,capture_output=True)
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')); y=None
    if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); y=v()
    st=[w for z in find(q,'stays') for w in z]; kinds=[w['units'][0]['reason']+':'+str(len(w['units'])) for w in st]
    import itertools
    kk=[f'{k}x{len(list(g))}' for k,g in itertools.groupby(kinds)]
    im=max([len(z) for z in find(q,'blame') if isinstance(z,list)] or [0])
    print(std,lab,n,q.get('stop_reason'),x,'->',y,'WRONG' if y and y!=x else '','files',re.findall(r'^\+\+\+ own/(\S+)',p,re.M),'images',im,'stays',kk,list(find(q,'kept_lookups')),f'{time.time()-t0:.0f}s',flush=True)
