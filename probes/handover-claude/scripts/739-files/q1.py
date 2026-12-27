import os,json,subprocess,sys,shutil,re
sys.path.insert(0,'$BUILD/739-scratch'); import g3; os.environ['SLIP_HARNESS']='1'
O='$BUILD/739-scratch/q1/'; CC=['clang++-19','g++-13']
BIN={'main':'$BUILD/772/slip-main-7da4ef7ff6','477':'$BUILD/724-scratch/bin/slip-726-774a9ed8b8','739x477':'$BUILD/739-scratch/slip-739x477'}
MODE={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}
T='''#ifndef HANDLE_GLOBAL
#define HANDLE_GLOBAL(N) HANDLE_VALUE(N)
#endif
#ifndef HANDLE_VALUE
#define HANDLE_VALUE(N)
#endif
HANDLE_GLOBAL(Function)
#undef HANDLE_GLOBAL
#undef HANDLE_VALUE
'''
KIND='#pragma once\nnamespace legacy {\nenum class Kind {\n#define HANDLE_VALUE(Name) Name##Val,\n#include "table.def"\n};\n}\n'
DEP='#pragma once\nnamespace legacy { class Keep; }\n'
FRAG='#pragma once\nnamespace legacy {\nstruct Frag {\n  int a = 1;\n};\n}\n'
def info(op,extra=''): return '#pragma once\n#include <optional>\n#include <tuple>\n#include "dep/d.h"\n#include "kind.h"\n#include "frag.h"\nnamespace legacy {\nclass Keep {\npublic:\n  int k = 2;\n};\n'+op+extra+'}\n'
EQ='inline bool operator==(const Frag &a, const Frag &b) { return a.a == b.a; }\n'
VAR='struct Var {\n  std::optional<Frag> f;\n  bool same(const Var &o) const { return std::tie(f) == std::tie(o.f); }\n};\n'
USE='#include "info.h"\nint main() { std::optional<legacy::Frag> a(legacy::Frag{}), b(a); return std::tie(a) == std::tie(b) ? 7 : 1; }\n'
VKEEP='class Keep {\npublic:\n  int k = 2;\n  std::optional<Frag> f;\n  bool same(const Keep &o) const { return std::tie(f) == std::tie(o.f); }\n};\n'
B={'dep/d.h':DEP,'table.def':T,'kind.h':KIND,'frag.h':FRAG}
SP='#include "info.h"\n#include "dep/v.h"\nusing namespace legacy;\ntemplate <> int V<int>::f(const Frag &x) {\n  const Frag *p = &x;\n  return p->a + 6;\n}\ntemplate int V<long>::g(const Frag &) const;\nint main() { return V<int>::f(Frag{}); }\n'
V='#pragma once\nnamespace legacy { struct Frag; template <class T> struct V { static int f(const Frag &); int g(const Frag &) const { return 1; } }; }\n'
VO=V.replace('struct Frag; ','')
P={
 'b-main':{**B,'info.h':info(EQ),'m.cpp':USE},
 'b-keep':{**B,'info.h':'#pragma once\n#include <optional>\n#include <tuple>\n#include "dep/d.h"\n#include "kind.h"\n#include "frag.h"\nnamespace legacy {\n'+EQ+VKEEP+'}\n','m.cpp':'#include "info.h"\nint main() { legacy::Keep a, b; a.f = b.f = legacy::Frag{}; return a.same(b) ? 7 : 1; }\n'},
 # nothing can move from the start: Frag is declared by the dependency
 'a-start':{'dep/v.h':V,'info.h':FRAG,'m.cpp':SP},
 'a-owned-v':{'v.h':'#pragma once\n#include "info.h"\n'+VO.split('\n',1)[1],'dep/v.h':'#pragma once\nnamespace legacy { struct Frag; template <class T> struct V; }\n','info.h':FRAG,'m.cpp':SP.replace('#include "dep/v.h"','#include "dep/v.h"\n#include "v.h"')},
 # only the judge finds that Frag stays
 'a-judge':{**B,'info.h':info(EQ),'v.h':'#pragma once\n#include "frag.h"\n'+VO.split('\n',1)[1],'m.cpp':SP.replace('dep/v.h','v.h').replace('return V<int>','std::optional<Frag> a(Frag{}), b(a); if (!(std::tie(a) == std::tie(b))) return 1; return V<int>')},
}
CALL='#pragma once\n#include "frag.h"\nnamespace legacy {\nstruct Attr { enum Kind { A }; int v = 6; };\nclass Call {\npublic:\n  template <class K> Attr get(K) const;\n};\n}\n'
CC1='#include "info.h"\n#include "call.h"\nusing namespace legacy;\ntemplate <class K> Attr Call::get(K) const { return Attr(); }\ntemplate Attr\nCall::get(Attr::Kind Kind) const;\ntemplate Attr Call::get(Frag Kind) const;\n'
MAIN='int main() { std::optional<Frag> a(Frag{}), b(a); if (!(std::tie(a) == std::tie(b))) return 1; return %s; }\n'
GV='#pragma once\nnamespace legacy { template <class C> struct GV { typedef typename C::I I; static const I *find(const I &); static int get(const I &); }; }\n'
SSA='#pragma once\n#include "frag.h"\n#include "dep/gv.h"\nnamespace legacy {\nstruct Ctx { typedef Frag I; };\ntypedef GV<Ctx> G;\ntemplate <class T> const T *cast(const Frag *f) { return f; }\n}\n'
CV='#include "info.h"\n#include "ssa.h"\nusing namespace legacy;\ntemplate <>\nint GV<Ctx>::get(const Frag &x) {\n  const auto *p = cast<Frag>(&x);\n  return p->a + 6;\n}\ntemplate <>\nconst Frag *\nGV<Ctx>::find(const Frag &x) {\n  return cast<Frag>(&x);\n}\n'
P['a-inst']={**B,'info.h':info(EQ),'call.h':CALL,'m.cpp':CC1+MAIN%'Call().get(Frag{}).v + 1'}
P['a-spec']={**B,'info.h':info(EQ),'dep/gv.h':GV,'ssa.h':SSA,'m.cpp':CV+MAIN%'G::get(*G::find(Frag{}))'}
P['a-both']={**P['a-spec'],'call.h':CALL,'c.cpp':CC1}
P['a-inst-start']={'dep/v.h':'#pragma once\nnamespace legacy { struct Frag; struct Attr; class Call; }\n','frag.h':FRAG,'info.h':'#pragma once\n#include "dep/v.h"\n#include "frag.h"\n','call.h':CALL,'m.cpp':CC1+'int main() { return Call().get(Frag{}).v + 1; }\n'}
P['a-inst-pin']={'frag.h':FRAG,'info.h':'#pragma once\n#include "frag.h"\n','call.h':CALL,'m.cpp':CC1+'int main() { return Call().get(Frag{}).v + 1; }\n','stay':'x'}
def mk(n,std):
    s=O+n+'/src'; shutil.rmtree(O+n,ignore_errors=True)
    for f,x in P[n].items(): os.makedirs(os.path.dirname(f'{s}/{f}'),exist_ok=True); open(f'{s}/{f}','w').write(x)
    json.dump([{'directory':s,'file':f'{s}/{p}','arguments':['clang++-19','-I'+s,'-std='+std,'-c',f'{s}/{p}']} for p in P[n] if p.endswith('.cpp')],open(O+n+'/cdb.json','w')); return s
if __name__=='__main__':
  rx=sys.argv[1]; bins=sys.argv[2].split(','); modes=sys.argv[3].split(','); std=sys.argv[4]
  for n in P:
    if not re.search(rx,n): continue
    s=mk(n,std); before=[g3.val(c,std,s,O+n+'/x') for c in CC]
    for b in bins:
      for m in modes:
        d=f'{O}{n}/{b}-{m}'; os.makedirs(d)
        x=subprocess.run([BIN[b],'migrate','run','--closed-world','--from','legacy','--to','acme','-j','1','--db',O+n+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p']+MODE[m],capture_output=True,text=True); open(d+'/out','w').write(x.stdout+x.stderr)
        p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; post='-'
        if p: shutil.copytree(s,d+'/g'); r=subprocess.run(['patch','-p0','-s'],cwd=d+'/g',input=p,text=True); post='/'.join(g3.val(c,std,d+'/g',O+n+'/x') for c in CC)
        try: q=json.load(open(d+'/q')); st=(q['stop_reason'],'movers',q['stayer_census']['movers'],'stayers',q['stayer_census']['stayers'],'passes',len(q.get('judge_passes',[])))
        except Exception as e: st=('EXIT',x.stderr[-300:])
        print(n,std,b,m,'/'.join(before),'->',post,*st,'patch',len(p),flush=True)
