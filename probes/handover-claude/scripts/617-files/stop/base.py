"""base.py <slip>...: the 13 reflection programs of wp617_not_written.rs (wrong and right header) and the array programs, what each mode publishes."""
import sys; A=sys.argv[1:]; sys.argv=['x']; sys.path.insert(0,'$BUILD/617-scratch'); import json,shutil,pathlib,re,ord2 as o
from concurrent.futures import ThreadPoolExecutor
t=open('$BUILD/wt/617u/crates/slip_cli/tests/migrate_run/wp617_not_written.rs').read()
S=r'"((?:[^"\\]|\\.)*)"'
un=lambda s: re.sub(r'\\\n\s*','',s).replace('\\n','\n').replace('\\"','"')
C={k:un(re.search(r'const %s: &str =\s*%s;'%(k,S),t,re.S).group(1)) for k in('INFO','STATIC','TAG','SAME_TAG')}
b=t[t.index('const REFLECTED'):t.index('/// Only GCC 16')]
P={}
k=[x for x in re.findall(r'"(?:[^"\\]|\\.)*"|\b[A-Z_]{3,}\b',b[b.index('= ['):],re.S)]
assert len(k)==52,len(k)
for i in range(0,52,4):
    g=lambda x: C[x] if x in C else un(x[1:-1]); n,d,tm,rest=(g(x) for x in k[i:i+4])
    main='#include "dep/d.h"\n'+C['INFO']+tm+rest+'int main() { return legacy::h(); }\n'
    P[n+'-wrong']=('c++26',f'namespace acme {{ {d} }}\n{d}\n',main); P[n+'-right']=('c++26',d+'\n',main)
D='struct Dep { int k() const { return 7; } };\n'
P['array-right']=('c++20',D,'#include "dep/d.h"\nnamespace legacy { int h(int n) { int a[n]; a[0] = 0; return Dep().k() + a[0]; } }\nint main() { return legacy::h(3); }\n')
print(len(P))
def one(a):
  (n,(std,dep,main)),slip,m=a
  w=pathlib.Path(f'$BUILD/617-scratch/base/{n}.{pathlib.Path(slip).name}.{m}'); shutil.rmtree(w,ignore_errors=True); (w/'s/dep').mkdir(parents=True); (w/'s/dep/d.h').write_text(dep); (w/'s/m.cpp').write_text(main)
  (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-c','m.cpp']+(['-freflection'] if std=='c++26' else [])}]))
  q=o.sh([slip,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','s/dep','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders','--judge-rounds','20'] if m=='lad' else [])],w)
  j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}; shutil.rmtree(w/'st',ignore_errors=True)
  return n,pathlib.Path(slip).name,m,'PUB' if (w/'p').exists() and (w/'p').read_text().strip() else '-',j.get('stop_reason'),q.stderr[-150:] if q.returncode else ''
with ThreadPoolExecutor(2) as e:
  for r in e.map(one,[(p,s,m) for p in P.items() for s in A for m in('ord','lad')]): print(*r,flush=True)
