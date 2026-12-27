import sys; sys.path.insert(0,'$BUILD/617-scratch'); import json,shutil,pathlib,ord2 as o
I='#include "dep/d.h"\nnamespace std { namespace meta { using info = decltype(^^int); } }\n'
P={'inside':('c++20','namespace acme { struct Dep { char c[9]; }; }\nstruct Dep { char c; };\n','#include "dep/d.h"\nnamespace legacy { int h() { int n = 1; Dep (*a)[n] = 0; return sizeof *a == 1 ? 7 : 50; } }\nint main() { return legacy::h(); }\n'),
'static50':('c++26','namespace acme { void on_open(); }\nvoid on_open();\n',I+'template <std::meta::info E> int hits = 0;\ninline int read_open() { return hits<^^on_open> == 1 ? 7 : 50; }\nnamespace legacy { int h() { hits<^^on_open>++; return ::read_open(); } }\nint main() { return legacy::h(); }\n'),
'addr50':('c++26','namespace acme { struct Dep {}; }\nstruct Dep {};\n',I+'template <std::meta::info E> int id = 0;\nint *outer() { return &id<^^Dep>; }\nnamespace legacy { int h() { return &id<^^Dep> == ::outer() ? 7 : 50; } }\nint main() { return legacy::h(); }\n')}
P['static7']=(P['static50'][0],'void on_open();\n',P['static50'][2]); P['addr7']=('c++26','struct Dep {};\n',P['addr50'][2])
for n,(std,dep,main) in P.items():
  for tag,slip in(('main','$BUILD/target/main-48cf25e600/release/slip'),('u5','$BUILD/617-scratch/slip-u5')):
    for m in('ord','lad'):
      w=pathlib.Path(f'$BUILD/617-scratch/lad/{n}.{tag}.{m}'); shutil.rmtree(w,ignore_errors=True); (w/'s/dep').mkdir(parents=True); (w/'s/dep/d.h').write_text(dep); (w/'s/m.cpp').write_text(main)
      (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-c','m.cpp']+(['-freflection'] if std=='c++26' else [])}]))
      q=o.sh([slip,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','s/dep','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders','--judge-rounds','20'] if m=='lad' else [])],w)
      j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}
      print(n,tag,m,'PUB' if (w/'p').exists() and (w/'p').read_text().strip() else '-',j.get('stop_reason'),j.get('stayer_census',{}).get('pinned_by_class'),[ (x.get('cause'),x.get('round')) for x in j.get('frozen_observers',[])],[(r['stop_reason'],r.get('judge') , [(y.get('findings'),y.get('causes')) for y in (r.get('publication') or {}).get('rejected',[])]) for r in j.get('rounds',[])],q.stderr[-200:] if q.returncode else '',flush=True)
      shutil.rmtree(w/'st',ignore_errors=True)
