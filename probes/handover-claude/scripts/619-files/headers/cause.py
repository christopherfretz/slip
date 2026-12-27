import os,subprocess,json
W=os.path.dirname(os.path.abspath(__file__))+'/w8'; I='$BUILD/gcc16/usr/local/include/c++/16.1.0'; S='$BUILD/target/617g/release/slip'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
X=['-nostdinc++','-isystem',I,'-isystem',I+'/x86_64-linux-gnu','-isystem',I+'/backward']; G='$BUILD/gcc16/g++-16'
for tag,args,hs in(('gcc14-20',['g++-14','-std=c++20'],['vector','algorithm']),('gcc14-23',['g++-14','-std=c++23'],['vector','memory','algorithm']),('gcc16-23',[G,'-std=c++23']+X,['vector','string','memory']),('gcc16-26',[G,'-std=c++26','-freflection']+X,['vector','meta'])):
  for h in hs:
    d=f'{W}/{tag}-{h}'; s=d+'/src'; os.makedirs(s)
    open(s+'/m.cpp','w').write(f'#include <{h}>\nnamespace legacy {{ struct S {{ int a; int b; }}; }}\nint sum(legacy::S s) {{ return s.a + s.b; }}\nint main() {{ return sum({{3, 4}}); }}\n')
    json.dump([{'directory':s,'file':'m.cpp','arguments':args+['-c','m.cpp']}],open(d+'/cdb.json','w'))
    subprocess.run([S,'migrate','run','-j','1','--from','legacy','--to','acme','--db','cdb.json','--owned','src','--store','store','--relative-to','src','--patch','p.patch','--summary','sum.json'],cwd=d,env=env,stdout=open(d+'/log','w'),stderr=subprocess.STDOUT)
    out=[]
    def walk(o):
        if isinstance(o,dict):
            if 'published_not_verified' in o and o['published_not_verified']: out.append(o['published_not_verified'])
            for v in o.values(): walk(v)
        elif isinstance(o,list):
            for v in o: walk(v)
    if os.path.exists(d+'/sum.json'): walk(json.load(open(d+'/sum.json')))
    print(tag,h,json.dumps(out[0])[:900].replace(d,'') if out else 'verified or nothing',flush=True)
