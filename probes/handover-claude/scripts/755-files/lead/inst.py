import subprocess,os,json,shutil,itertools
B={'main22edb':'$BUILD/753-scratch/slip-main','450pin':'$BUILD/f13/slip-450','450+461':'$BUILD/f13/slip-450-461','445(609j)':'$BUILD/target/609j/release/slip','465':'$BUILD/target/710/release/slip','453':'$BUILD/target/622/release/slip'}
def prog(dep,own): return dep,own
RIV='namespace acme { template <class T> constexpr int to_u(T *) { return 50; } }\n'
CALL='namespace legacy { enum E { A }; template <class T> constexpr int to_u(T) { return 7; } }\ntemplate <class T> int use(T v) { return to_u(v); }\nint now() { return use((legacy::E *)nullptr); }\nint main() { return now(); }\n'
P={'tmpl-ptr':(RIV,CALL),
 'nontmpl-direct':(RIV,'namespace legacy { enum E { A }; template <class T> constexpr int to_u(T) { return 7; } }\nint main() { return to_u((legacy::E *)nullptr); }\n'),
 'plain-overload':('namespace acme { inline int h(const void *) { return 50; } }\n','namespace legacy { enum E { A }; inline int h(...) { return 7; } }\ntemplate <class T> int use(T v) { return h(v); }\nint main() { return use((legacy::E *)nullptr); }\n'),
 'value-class':('namespace acme { template <class T> constexpr int g(T &) { return 50; } }\n','namespace legacy { struct E {}; template <class T> constexpr int g(const T &) { return 7; } }\ntemplate <class T> int use(T v) { return g(v); }\nint main() { return use(legacy::E{}); }\n')}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d,std):
    o=[]
    for c in('clang++-19','g++-13'):
        r=subprocess.run([c,'-std='+std,'-I'+d,d+'/own/a.cpp','-o',d+'/x'],capture_output=True); o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
for b,S in B.items():
  for n,(dep,own) in P.items():
    for m,a in (('ordinary',[]),('engine',['--judged-control','--judge-rounds','40'])):
      std='c++20'; d=f'$BUILD/scratch/w755u/i/{b}-{n}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
      open(d+'/dep/d.h','w').write('#pragma once\n'+dep); open(d+'/own/a.cpp','w').write('#include "dep/d.h"\n'+own)
      json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
      v=val(d,std)
      for cw in (['--closed-world'],[]):
        r=subprocess.run([S,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep',*cw,'--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=env,capture_output=True,text=True)
        if os.path.exists(d+'/q'): break
      p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
      af=None
      if p: t=subprocess.run(['patch','-s','-p0','-i','p'],cwd=d,capture_output=True,text=True); af=val(d,std) if t.returncode==0 else 'patch?'
      print(b,n,m,'rc',r.returncode,q.get('stop_reason'),v,'->',af,('WRONG' if af and af!=v else ''),(r.stderr[-150:] if not q else ''),flush=True)
