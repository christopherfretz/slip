import os,subprocess,json,sys,shutil,collections
slip,lab=sys.argv[1:3]; W='$BUILD/644-scratch/hdr'; I='$BUILD/gcc16/usr/local/include/c++/16.1.0'; G='$BUILD/gcc16/g++-16'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
X=['-nostdinc++','-isystem',I,'-isystem',I+'/x86_64-linux-gnu','-isystem',I+'/backward']
C={'smallest':(['clang++-19','-std=c++20'],'inline void as(unsigned long n) { using A = int[n]; }'),'smallest23':(['clang++-19','-std=c++23'],'inline void as(unsigned long n) { using A = int[n]; }'),'gcc16-23-memory':([G,'-std=c++23']+X,'#include <memory>')}
for n,(args,head) in C.items():
  for lad in (0,1):
    d=f'{W}/{lab}-{n}-{lad}'; shutil.rmtree(d,ignore_errors=True); s=d+'/src'; os.makedirs(s)
    open(s+'/m.cpp','w').write(head+'\nnamespace legacy { struct S { int a; int b; }; }\nint sum(legacy::S s) { return s.a + s.b; }\nint main() { return sum({3, 4}); }\n')
    json.dump([{'directory':s,'file':'m.cpp','arguments':args+['-c','m.cpp']}],open(d+'/cdb.json','w'))
    q=subprocess.run([slip,'migrate','run','-j','1','--from','legacy','--to','acme','--db','cdb.json','--owned','src','--store','store']+(['--site-ladders','--judge-rounds','10'] if lad else [])+['--relative-to','src','--patch','p.patch','--summary','sum.json'],cwd=d,env=env,capture_output=True,text=True)
    S=json.load(open(d+'/sum.json')) if os.path.exists(d+'/sum.json') else {}
    pub=os.path.exists(d+'/p.patch') and os.path.getsize(d+'/p.patch')>0
    c=collections.Counter()
    def walk(o):
        if isinstance(o,dict):
            if 'cause' in o and 'rule' in o: c[(o['rule'],o.get('kind'),str(o['cause'])[:90],o.get('keys'))]+=1
            for v in o.values(): walk(v)
        elif isinstance(o,list):
            for v in o: walk(v)
    walk(S); print(n,'lad' if lad else 'ord','exit',q.returncode,'published' if pub else 'NOTHING',S.get('stop_reason'),q.stderr[-300:] if not S else ''); [print('   ',k,v) for k,v in c.most_common(20)]
    shutil.rmtree(d+'/store',ignore_errors=True)
