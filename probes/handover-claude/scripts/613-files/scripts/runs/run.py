#!/usr/bin/env python3
"""run.py <label> <slip> <flags...> -- <prog...>: dep/dep.h is read-only, src/ is owned"""
STD=__import__('os').environ.get('STD','c++20')
import sys,os,subprocess,json,shutil
L,S=sys.argv[1:3]; i=sys.argv.index('--'); F=sys.argv[3:i]; N=sys.argv[i+1:]
H='#include "dep.h"\nnamespace llvm { inline int f() { return 7; } }\n'
M='int main() { return g(); }\n'
O='namespace llvm { int h() { return 3; } }\nint uh() { return llvm::h(); }\n'
O2='#include "dep.h"\n'+O
one='int g() { using namespace llvm; return f(); }\n'
P={
'one':{'m.cpp':H+one+M},
'both':{'m.cpp':H+'int g() { using namespace llvm; using namespace mason; return f() + d(); }\n'+M},
'twofn':{'m.cpp':H+one+'int k() { using namespace mason; return d(); }\nint main() { return g() + k(); }\n'},
'tmpl':{'m.cpp':H+'template<class T> int g(T) { using namespace llvm; return f(); }\nint main() { return g(1); }\n'},
'alias':{'m.cpp':H+'int g() { namespace A = llvm; return A::f(); }\n'+M},
'three':{'m.cpp':H+'int g() { using namespace llvm; using llvm::f; namespace A = llvm; return f() + A::f() - 7; }\n'+M},
'udecl':{'m.cpp':H+'int g() { using llvm::f; return f(); }\n'+M},
'none':{'m.cpp':H+'int g() { return llvm::f(); }\n'+M},
# a second, unrelated mover
'one_other':{'m.cpp':H+one+M,'o.cpp':O},
'one_other_dep':{'m.cpp':H+one+M,'o.cpp':O2},
'none_other':{'m.cpp':H+'int g() { return llvm::f(); }\n'+M,'o.cpp':O},
'other_only':{'m.cpp':'int main() { return 7; }\n','o.cpp':O},
'one_same':{'m.cpp':H+'namespace llvm { inline int h() { return 3; } }\n'+one+'int uh() { return llvm::h(); }\n'+M},
'hdr':{'c.h':'#pragma once\n'+H+one.replace('int g','inline int g'),'m.cpp':'#include "c.h"\nnamespace llvm { int h() { return 3; } }\nint uh() { return llvm::h(); }\n'+M,'n.cpp':'#include "c.h"\nnamespace llvm { int k() { return 3; } }\nint uk() { return llvm::k(); }\n','o.cpp':O.replace('h()','z()')},
'al_nodep':{'m.cpp':'namespace llvm { inline int f() { return 7; } }\nint g() { namespace A = llvm; return A::f(); }\n'+M,'o.cpp':O},
'al_file':{'m.cpp':'namespace llvm { inline int f() { return 7; } }\nnamespace A = llvm;\nint g() { return A::f(); }\n'+M,'o.cpp':O},
'al_inner':{'m.cpp':'namespace llvm { namespace x { inline int f() { return 7; } } }\nint g() { namespace A = llvm::x; return A::f(); }\n'+M,'o.cpp':O},
'al_unused':{'m.cpp':'namespace llvm { inline int f() { return 7; } }\nint g() { namespace A = llvm; return llvm::f(); }\n'+M,'o.cpp':O},
'inner_ok':{'m.cpp':H.replace('inline int f() { return 7; }','namespace x { inline int f() { return 7; } }')+'int g() { using namespace llvm::x; return f(); }\n'+M},
'inner_dep':{'m.cpp':'#include "dep.h"\nnamespace mason { namespace x { int e(); } }\nnamespace llvm { namespace x { inline int f() { return 7; } } }\nint g() { using namespace llvm::x; return f(); }\n'+M},
'mem':{'m.cpp':H+'struct S { int g() { using namespace llvm; return f(); } };\nint main() { return S().g(); }\n'},
'lam':{'m.cpp':H+'auto g = [] { using namespace llvm; return f(); };\nint main() { return g(); }\n'},
'unused':{'m.cpp':H+'int g() { using namespace llvm; return llvm::f(); }\n'+M},
'after':{'m.cpp':'namespace llvm { inline int f() { return 7; } }\nint g() { using namespace llvm; return f(); }\n#include "dep.h"\n'+M},
'one_nodep':{'m.cpp':H.replace('#include "dep.h"\n','')+one+M,'o.cpp':O},
'nested':{'m.cpp':H+'int g() { { if (true) { using namespace llvm; return f(); } } return 0; }\n'+M},
'lcls':{'m.cpp':H+'int g() { struct L { int m() { using namespace llvm; return f(); } }; return L().m(); }\n'+M},
'glam':{'m.cpp':H+'int g() { return [](auto) { using namespace llvm; return f(); }(1); }\n'+M},
'tmpl2':{'m.cpp':H+'template<class T> int g(T) { using namespace llvm; return f(); }\nint main() { return g(1) + g((char)1) - 7; }\n'},
'field':{'m.cpp':H+'struct S { int v = [] { using namespace llvm; return f(); }(); };\nint main() { return S().v; }\n'},
'fieldt':{'m.cpp':H+'template<class T> struct S { int v = [] { using namespace llvm; return f(); }(); };\nint main() { return S<int>().v; }\n'},
'darg':{'m.cpp':H+'template<class T> int g(T, int x = [] { using namespace llvm; return f(); }()) { return x; }\nint main() { return g(1); }\n'},
'wrongov':{'m.cpp':H.replace('int f()','int k(int)')+'int g() { using namespace llvm; return k(\'a\'); }\n'+M},
}
for n in N:
    W=f'$BUILD/613-scratch/runs/w/{L}-{n}'; shutil.rmtree(W,ignore_errors=True); os.makedirs(W+'/src'); os.makedirs(W+'/dep'); os.chdir(W)
    open('dep/dep.h','w').write('namespace mason { struct Dep { int v; }; inline int d() { return 0; } ' + ('inline int k(char) { return 50; }' if n!='wrongov2' else '') + ' }\n')
    for f,t in P[n].items(): open('src/'+f,'w').write(t)
    json.dump([{'directory':W+'/src','file':f'{W}/src/{f}','arguments':['clang++-19','-std='+STD+'',f'-I{W}/dep','-c',f'{W}/src/{f}']} for f in P[n] if f.endswith('.cpp')],open('cdb.json','w'))
    def value(o,*x):
        r=subprocess.run(['clang++-19','-w','-std='+STD+'','-Idep',*x,*['src/'+f for f in P[n] if f.endswith('.cpp')],'-o',o],capture_output=True,text=True)
        return subprocess.run(['./'+o]).returncode if r.returncode==0 else 'COMPILE '+r.stderr[:200]
    b=value('pre')
    r=subprocess.run(['timeout','300',S,'migrate','run','--from','llvm','--to','mason','-j','1',*F,'--db','cdb.json','--owned','src','--closed-world','--store','store','--summary','s.json','--relative-to','src','--patch','p','--vfs','v.json'],capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
    open('out.txt','w').write(r.stdout+r.stderr)
    pub=os.path.exists('p') and os.path.getsize('p')>0
    a=value('post','-ivfsoverlay','v.json') if pub else '-'
    try: s=json.load(open('s.json')); c=s.get('stayer_census') or {}; d=f"stop={s.get('stop_reason')} moved={c.get('movers')} stay={c.get('stayers')}"
    except Exception as e: d='no summary'; s={}
    fz=[(os.path.basename(u['main_path']),u.get('frozen'),u.get('refusal_reasons')) for u in s.get('units',[])]
    print(f'{n:14} {L} exit={r.returncode} before={b} after={a} {d} {fz}',flush=True)
    last=[l for l in (r.stdout+r.stderr).splitlines() if l.strip()]
    if r.returncode or not pub: print('      ',' | '.join(x[:260] for x in last[-3:]),flush=True)
