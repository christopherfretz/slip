"""can the judge's refusal meet an accepted (residue) set? c.cpp = a reader that is always refused"""
import os,subprocess,json,shutil,sys
P={
'inl_macro':('#pragma once\ninline namespace legacy { inline int s() { return 0; } }\n','#include "h.h"\n#define CALL_S s()\nnamespace legacy { inline int m() { return 1; } }\ninline int u() { return CALL_S; }\n','stay legacy::s()\n'),
'inl_macro_offer':('#pragma once\ninline namespace legacy { inline int s() { return 0; } }\n','#include "h.h"\n#define CALL_S s()\nnamespace legacy { inline int m() { return 1; } template<class T> int pick(T t){return 1;} int pick(int t){return t;} }\ninline int u() { return CALL_S; }\ntemplate<class T> int call(T t){ return legacy::pick(t);} int inst(){return call(42);}\n','stay legacy::s()\n'),
'inl_dep':('#pragma once\ninline namespace legacy { template<class T> int s(T) { return 0; } inline int s(int){return 1;} }\n','#include "h.h"\nnamespace legacy { inline int m() { return 1; } }\ntemplate<class T> int u(T t) { return s(t); }\nint i(){return u(1);}\n','stay legacy::s\n'),
'q_dep':('#pragma once\nnamespace legacy { template<class T> int s(T) { return 0; } inline int s(int){return 1;} }\n','#include "h.h"\nnamespace legacy { inline int m() { return 1; } }\ntemplate<class T> int u(T t) { return legacy::s(t); }\nint i(){return u(1);}\n','stay legacy::s\n'),
'q_dep_split':('#pragma once\nnamespace legacy { template<class T> int s(T) { return 0; } inline int s(int){return 1;} }\n','#include "h.h"\n#define CALL_S s()\ninline namespace zz{}\nnamespace legacy { inline int m() { return 1; } }\ntemplate<class T> int u(T t) { return legacy::s(t); }\nint i(){return u(1);}\n','stay legacy::s(int)\n'),
}
CC={'empty':'namespace acme { }\nint c(){return 1;}\n','none':'int c(){return 1;}\n'}
JR=os.environ.get('OPT','--judge-rounds 3 --residue-budget 5').split()
S=os.environ.get('SLIP','$BUILD/target/472f/debug/slip'); std='c++20'
for n,(h,m,pol) in P.items():
  for cn,c in CC.items():
    d=f'$BUILD/631r/b/{n}-{cn}'
    if os.path.isdir(d): shutil.rmtree(d)
    os.makedirs(d+'/src')
    for f,t in(('h.h',h),('m.cpp',m),('c.cpp',c)): open(d+'/src/'+f,'w').write(t)
    open(d+'/pol','w').write(pol)
    json.dump([dict(directory=d+'/src',file=f'{d}/src/{u}',command=f'clang++-19 -std={std} -c {u}') for u in('m.cpp','c.cpp')],open(d+'/cdb.json','w'))
    env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
    r=subprocess.run([S,'migrate','run','-j','1','--from','legacy','--to','acme',*JR,'--db',d+'/cdb.json','--owned',d+'/src','--policy',d+'/pol','--store',d+'/store','--summary',d+'/s.json','--patch',d+'/p.patch'],capture_output=True,text=True,env=env)
    if r.returncode: print(n,cn,'RC',r.returncode,r.stderr[-300:]); continue
    s=json.load(open(d+'/s.json'))
    print(n,cn,s['stop_reason'],'published' if s['overlay'] else 'nothing',[(x['stop_reason'],x['edit_set_state'],x['pins_added'],x['frozen_added'],len((x.get('publication') or {}).get('rejected') or [])) for x in s['rounds']],'judge',len(s.get('judge_passes') or []),flush=True)
