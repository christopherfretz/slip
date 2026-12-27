import os,subprocess,json,re,collections
W=os.path.dirname(os.path.abspath(__file__))+'/w5'; I='$BUILD/gcc16/usr/local/include/c++/16.1.0'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
X=['-nostdinc++','-isystem',I,'-isystem',I+'/x86_64-linux-gnu','-isystem',I+'/backward']; G='$BUILD/gcc16/g++-16'
B={'main':'$BUILD/target/617m/release/slip','619t':'$BUILD/619-scratch/a/slip-tw'}
def run(b,tag,args,h,lad):
    d=f'{W}/{b}-{tag}-{h}-{"lad" if lad else "ord"}'; s=d+'/src'; os.makedirs(s)
    open(s+'/m.cpp','w').write(f'#include <{h}>\nnamespace legacy {{ struct S {{ int a; int b; }}; }}\nint sum(legacy::S s) {{ return s.a + s.b; }}\nint main() {{ return sum({{3, 4}}); }}\n')
    json.dump([{'directory':s,'file':'m.cpp','arguments':args+['-c','m.cpp']}],open(d+'/cdb.json','w'))
    subprocess.run([B.get(b,b),'migrate','run','-j','1','--from','legacy','--to','acme','--db','cdb.json','--owned','src','--store','store']+(['--site-ladders','--judge-rounds','10'] if lad else [])+['--relative-to','src','--patch','p.patch','--summary','sum.json'],cwd=d,env=env,stdout=open(d+'/log','w'),stderr=subprocess.STDOUT)
    return d,(os.path.exists(d+'/p.patch') and os.path.getsize(d+'/p.patch')>0)
for tag,args in(('clang19-17',['clang++-19','-std=c++17']),('clang19-20',['clang++-19','-std=c++20']),('clang19-23',['clang++-19','-std=c++23']),('gcc14-20',['g++-14','-std=c++20']),('gcc14-23',['g++-14','-std=c++23']),('gcc16-23',[G,'-std=c++23']+X),('gcc16-26',[G,'-std=c++26','-freflection']+X)):
  for h in('vector','string','memory','algorithm','meta'):
    if h=='meta' and '26' not in tag: continue
    r=[run(b,tag,args,h,True)[1] for b in B]
    print(f'{tag:11} {h:10} ladders: main',"published" if r[0] else "NOTHING",'| 619 trial',"published" if r[1] else "NOTHING",flush=True)
