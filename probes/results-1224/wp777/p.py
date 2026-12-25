# ps.py <out> <name=bin,..> <modes> <stds> [regex]: a class that stays (a dependency declares it) uses a class that moves, by a qualified name in a member's declarator
import sys,os,json,subprocess,shutil,re
from concurrent.futures import ThreadPoolExecutor
MODE={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}; CC=['clang++-19','g++-13','g++-14']
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','TM_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
P={}
D='#pragma once\nnamespace acme { inline int digit(char) { return 50; } }\n'
O='#pragma once\nnamespace legacy {\ninline int digit(unsigned char) { return 7; }\n}\n'
I='#include "own.h"\n#include "dep/d.h"\n'
def add(n,m,own=O,dep=D,**x): P[n]={'dep/d.h':dep,'own.h':own,'m.cpp':I+m,**x}
def build():
  add('file','using namespace legacy;\nstatic int scan(const char *I) { return digit(*I); }\nint main() { return scan("1"); }\n')
  M='class M { public: int run(const char *I); };\n'
  om=O.replace('}\n}\n','}\n'+M+'}\n')
  add('method','using namespace legacy;\nint M::run(const char *I) { return digit(*I); }\nint main() { return M().run("1"); }\n',own=om)
  add('methodin','int main() { return legacy::M().run("1"); }\n',own=O.replace('}\n}\n','}\nclass M { public: int run(const char *I) { return digit(*I); } };\n}\n'))
  add('tmpl','using namespace legacy;\ntemplate <class T> static int scan(const T *I) { return digit(*I); }\nint main() { return scan("1"); }\n')
  add('tmplin','int main() { return legacy::scan("1"); }\n',own=O.replace('}\n}\n','}\ntemplate <class T> int scan(const T *I) { return digit(*I); }\n}\n'))
  C='#pragma once\nnamespace legacy {\nstruct C { operator char() const { return \'x\'; } };\ninline int digit(const C &, long) { return 7; }\n}\n'
  DC='#pragma once\nnamespace acme { template <class T> int digit(const T &, int) { return 50; } }\n'
  add('adl','int main() { return digit(legacy::C(), 0); }\n',own=C,dep=DC)
  R='#include "dep/d.h"\n#include "own.h"\n'
  for k in('methodin','tmplin','file','method','tmpl'): P[k+'-rev']={**P[k],'m.cpp':P[k]['m.cpp'].replace(I,R)}
  # one more name that moves, found through the same directive (as in Diagnostic.cpp)
  O2=O.replace('}\n}\n','}\ninline int extra() { return 0; }\n}\n')
  add('file2','using namespace legacy;\nstatic int scan(const char *I) { return digit(*I) + extra(); }\nint main() { return scan("1"); }\n',own=O2)
  add('tmpl2','using namespace legacy;\ntemplate <class T> static int scan(const T *I) { return digit(*I) + extra(); }\nint main() { return scan("1"); }\n',own=O2)
  add('method2','using namespace legacy;\nint M::run(const char *I) { return digit(*I) + extra(); }\nint main() { return M().run("1") + extra(); }\n',own=om.replace('class M','inline int extra() { return 0; }\nclass M'))
  P['file2-rev']={**P['file2'],'m.cpp':P['file2']['m.cpp'].replace(I,R)}
  # the read-only header is included by the owned one, as CharInfo.h and StringExtras.h meet in a real reader
  add('qual','int main() { return legacy::digit(\'1\'); }\n')
def more():
  X='inline int extra() { return 0; }\n'
  o2=O.replace('}\n}\n','}\n'+X+'}\n')
  # a nearer namespace of the old name hides it
  add('near','namespace app { namespace legacy { inline int digit(int) { return 90; } }\nusing namespace ::legacy;\nstatic int scan(const char *I) { return digit(*I); } }\nint main() { return app::scan("1"); }\n')
  # directive at block scope
  add('block','static int scan(const char *I) { using namespace legacy; return digit(*I); }\nint main() { return scan("1"); }\n')
  # the staying function is a template
  add('stmpl','using namespace legacy;\nstatic int scan(const char *I) { return digit(*I, 0); }\nint main() { return scan("1"); }\n',own='#pragma once\nnamespace legacy {\ntemplate <class T> int digit(T, long) { return 7; }\n}\n',dep='#pragma once\nnamespace acme { inline int digit(char, int) { return 50; } }\n')
  # a third namespace has the name too
  add('third','namespace other { inline int digit(char) { return 60; } }\nusing namespace legacy;\nstatic int scan(const char *I) { return digit(*I); }\nint main() { return scan("1"); }\n')
  # the chosen function is not the staying one: a global one with a better conversion
  add('glob','inline int digit(char16_t) { return 60; }\nstatic int digit(int) { return 7; }\nusing namespace legacy;\nstatic int scan(const char *I) { return digit(*I); }\nint main() { return scan("1"); }\n',own=O.replace('return 7','return 61'))
  # argument lookup finds a better function than the staying one
  add('adlw','struct A { operator char() const { return 1; } };\nnamespace lib { struct B : A { }; inline int digit(const B &) { return 7; } }\nusing namespace legacy;\nstatic int scan() { return digit(lib::B()) ; }\nint main() { return scan(); }\n',own=O.replace('return 7','return 61'),dep=D+'namespace lib { struct B; }\nnamespace acme { int digit(const lib::B &, ...) ; }\n')
  # two instantiations: argument lookup for one, the staying function for the other
  add('adlt','namespace lib { struct B { }; inline int digit(const B &) { return 3; } }\nusing namespace legacy;\ntemplate <class T> static int scan(const T &t) { return digit(t); }\nint main() { return scan(lib::B()) + scan(\'x\') - 3; }\n')
  # a macro body, a macro argument, a default argument, an inline namespace
  add('mbody','using namespace legacy;\n#define DIGIT(X) digit(X)\nstatic int scan(const char *I) { return DIGIT(*I); }\nint main() { return scan("1"); }\n')
  add('marg','using namespace legacy;\n#define ID(X) (X)\nstatic int scan(const char *I) { return ID(digit(*I)); }\nint main() { return scan("1"); }\n')
  add('dflt','using namespace legacy;\nstatic int scan(const char *I, int v = digit(\'1\')) { return *I ? v : 0; }\nint main() { return scan("1"); }\n')
  add('inl','using namespace legacy;\nstatic int scan(const char *I) { return digit(*I); }\nint main() { return scan("1"); }\n',own=O.replace('inline int digit(unsigned char) { return 7; }','inline namespace v1 { inline int digit(unsigned char) { return 7; } }'))
  # only one of two readers of the header has the destination's function
  H='#pragma once\n#include "own.h"\nusing namespace legacy;\nstatic int scan(const char *I) { return digit(*I); }\n'
  P['hdr']={'dep/d.h':D,'own.h':O,'scan.h':H,'m.cpp':'#include "dep/d.h"\n#include "scan.h"\nint two();\nint main() { return scan("1") + two() - 7; }\n','n.cpp':'#include "scan.h"\nint two() { return scan("1"); }\n'}
  # two readers that disagree on what the name in the header is
  P['hdr2']={'dep/d.h':D,'own.h':O,'scan.h':H.replace('#include "own.h"\nusing namespace legacy;\n',''),'m.cpp':'#include "dep/d.h"\n#include "own.h"\nusing namespace legacy;\n#include "scan.h"\nint two();\nint main() { return scan("1") + two() - 3; }\n','n.cpp':'namespace third { inline int digit(char) { return 3; } }\nusing namespace third;\n#include "scan.h"\nint two() { return scan("1"); }\n'}
  # a class that stays (a dependency declares it) calls a function that moves
  add('near2','namespace app { namespace legacy { inline int digit(int) { return 90; } }\nusing namespace ::legacy;\nstatic int scan(const char *I) { return digit(*I) + extra(); } }\nint main() { return app::scan("1"); }\n',own=o2)
  # the callee stays and that does not help: no text names it, so the caller has to stay too
  CI='#pragma once\n#include "dep/d.h"\nnamespace legacy {\ninline namespace v1 { inline int digit(unsigned char) { return 7; } }\nclass M { public: int run(const char *I) { return digit(*I); } };\n}\n'
  add('caller','int main() { return legacy::M().run("1"); }\n',own=CI)
  add('callerm','int main() { return legacy::M().run("1"); }\n',own=CI.replace('inline namespace v1 { ','').replace('return 7; } }','return 7; }').replace('class M','#define DIGIT(X) digit(X)\nclass M').replace('return digit(*I)','return DIGIT(*I)'))
  add('friend','int main() { return legacy::M().run("1"); }\n',own='#pragma once\n#include "dep/d.h"\nnamespace legacy {\nint digit(unsigned char);\nclass M {\nstatic int v() { return 7; }\nfriend int digit(unsigned char);\npublic: int run(const char *I) { return digit(*I); }\n};\ninline int digit(unsigned char) { return M::v(); }\n}\n')
  add('arg','int main() { return legacy::M().run(); }\n',own='#pragma once\n#include "dep/d.h"\nnamespace legacy {\nclass M { public: int run() { return digit(*this); } int v = 7; };\ntemplate <class T> int digit(const T &t) { return t.v; }\n}\n',dep='#pragma once\nnamespace acme { template <class T> int digit(const T &) { return 50; } }\n')
  # names that are not of the moving namespace, hidden by a read-only one after the move
  T='#pragma once\nnamespace acme { template <class T> int g(T &&) { return 50; } inline int g(char) { return 50; } }\n'
  E='#pragma once\n'
  AB='struct A { operator char() const { return 1; } };\n'
  END='int main() { return legacy::u(); }\n'
  add('g_plain','inline int g(int) { return 7; }\nnamespace legacy { int u() { return g(\'1\'); } }\n'+END,own=E,dep=T)
  add('g_adl',AB+'namespace lib { struct B : A { }; inline int g(const B &) { return 7; } }\ninline int g(int) { return 61; }\nnamespace legacy { int u() { return g(lib::B()); } }\n'+END,own=E,dep=T)
  add('g_adlg',AB+'struct B : A { };\ninline int g(const B &) { return 7; }\ninline int g(int) { return 61; }\nnamespace legacy { int u() { return g(B()); } }\n'+END,own=E,dep=T)
  add('g_friend',AB+'struct B : A { friend int g(const B &) { return 7; } };\ninline int g(int) { return 61; }\nnamespace legacy { int u() { return g(B()); } }\n'+END,own=E,dep=T)
  add('g_friendlib',AB+'namespace lib { struct B : A { friend int g(const B &) { return 7; } }; inline int g(int) { return 61; } }\ninline int g(int) { return 62; }\nnamespace legacy { int u() { return g(lib::B()); } }\n'+END,own=E,dep=T)
  add('g_tmpl',AB+'namespace lib { struct B : A { }; inline int g(const B &) { return 3; } }\ninline int g(int) { return 4; }\nnamespace legacy { template <class T> int t(const T &v) { return g(v); }\nint u() { return t(lib::B()) + t(1); } }\n'+END,own=E,dep=T)
  add('g_late',AB+'namespace lib { struct B : A { }; }\ninline int g(int) { return 7; }\nnamespace legacy { int u() { return g(lib::B()); } }\nnamespace lib { inline int g(const B &) { return 61; } }\n'+END,own=E,dep=T)
  V='#pragma once\nstruct A { operator char() const { return 1; } };\nnamespace vendor { inline int g(int) { return %s; } }\nnamespace lib { struct B : A { }; inline int g(const B &) { return %s; } }\n'
  UV='using namespace vendor;\n'
  add('v_plain',UV+'namespace legacy { int u() { return g(\'1\'); } }\n'+END,own=E,dep=T+V%(7,61))
  add('v_adl',UV+'namespace legacy { int u() { return g(lib::B()); } }\n'+END,own=E,dep=T+V%(61,7))
  add('v_adlonly','namespace legacy { int u() { return g(lib::B()); } }\n'+END,own=E,dep=T+V%(61,7))
  add('v_tmpl',UV+'namespace legacy { template <class T> int t(const T &v) { return g(v); }\nint u() { return t(lib::B()) + t(1); } }\n'+END,own=E,dep=T+V%(4,3))
  add('v_friend',UV+'namespace legacy { int u() { return g(lib::B()); } }\n'+END,own=E,dep=T+(V%(61,7)).replace('{ }; inline int g(const B &) { return 7; }','{ friend int g(const B &) { return 7; } };'))
  # many hidden names: in one body, in bodies of one file, each in its own file
  for N in (1,5,20,45):
    dep='#pragma once\nnamespace acme {\n'+''.join('inline int g%d(char) { return 50; }\n'%k for k in range(N))+'}\n'
    lib='#pragma once\n'+''.join('inline int g%d(int) { return %d; }\n'%(k,7 if k==0 else 0) for k in range(N))
    add('many_body_%d'%N,'namespace legacy { int u() { return '+' + '.join('g%d(\'1\')'%k for k in range(N))+'; } }\nint main() { return legacy::u(); }\n',own=lib,dep=dep)
    add('many_same_%d'%N,'namespace legacy { int u() { return '+' + '.join('g0(\'1\')' for k in range(N))+' - %d; } }\nint main() { return legacy::u(); }\n'%(7*N-7),own=lib,dep=dep)
    add('many_bodies_%d'%N,'namespace legacy {\n'+''.join('int u%d() { return g%d(\'1\'); }\n'%(k,k) for k in range(N))+'}\nint main() { return legacy::u0(); }\n',own=lib,dep=dep)
    if N<45: add('many_files_%d'%N,'int main() { return 7; }\n',own=lib,dep=dep,**{'f%d.cpp'%k: I+'namespace legacy { int u%d() { return g%d(\'1\'); } }\n'%(k,k) for k in range(N)})
    add('many_macro_%d'%N,'#define X(F) F(\'1\')\nnamespace legacy {\n'+''.join('int u%d() { return X(g%d); }\n'%(k,k) for k in range(N))+'}\nint main() { return legacy::u0(); }\n',own=lib,dep=dep)
  # one reader keeps the name of the header, the other one has to write it
  P['rw']={'dep/d.h':D,'own.h':O,'scan.h':'inline int scan(const char *I) { return digit(*I); }\n','m.cpp':'#include "dep/d.h"\n#include "own.h"\nusing namespace legacy;\n#include "scan.h"\nint two();\nint main() { return scan("1") + two() - 7; }\n','n.cpp':'#include "dep/d.h"\n#include "own.h"\nnamespace legacy {\n#include "scan.h"\n}\nint two() { return legacy::scan("1"); }\n'}
  P['rw2']={**P['rw'],'n.cpp':'#include "dep/d.h"\n#include "own.h"\nnamespace app { namespace legacy { inline int digit(unsigned char) { return 3; } }\nusing namespace legacy;\n#include "scan.h"\n}\nint two() { return app::scan("1") + 4; }\n'}
  P['ocl']={'dep/d.h':'#pragma once\nnamespace legacy { class K; }\nnamespace acme { inline int digit(char) { return 50; } }\n','own.h':'#pragma once\nnamespace legacy {\ninline int help(int) { return 7; }\nclass K { public: int run() { return help(1); } };\n}\n','m.cpp':I+'int main() { return legacy::K().run(); }\n'}
  P['ocl2']={**P['ocl'],'dep/d.h':'#pragma once\nnamespace legacy { class K; }\nnamespace acme { inline int help(char) { return 50; } }\n','own.h':P['ocl']['own.h'].replace('help(int)','help(unsigned char)').replace('help(1)','help(\'1\')')}
  # one reader, member functions: one call that the plan writes, one that it leaves
  M2='class M { public: int a(const char *I); int b(const char *I); };\n'
  om2=O.replace('}\n}\n','}\n'+X+M2+'}\n')
  add('mix','int legacy::M::a(const char *I) { return legacy::digit(*I) + legacy::extra(); }\nusing namespace legacy;\nint M::b(const char *I) { return digit(*I) + extra(); }\nint main() { return M().a("1") + M().b("1") - 7; }\n',own=om2)
  # the calls stand in functions of no namespace, in a class of no namespace, and beside a name that must move
  add('mixf','static int a(const char *I) { return legacy::digit(*I) + legacy::extra(); }\nusing namespace legacy;\nstatic int b(const char *I) { return digit(*I) + extra(); }\nint main() { return a("1") + b("1") - 7; }\n',own=o2)
  # the caller moves: a dependency has a class of the same name in the way of nothing
  add('mixg','static int a(const char *I) { return ::legacy::digit(*I); }\nint main() { return a("1") + legacy::extra(); }\n',own=o2)
  # the method in the class body, with the destination's header seen first
  add('minl','int main() { return legacy::M().run("1") + legacy::extra(); }\n',own='#pragma once\n#include "dep/d.h"\nnamespace legacy {\ninline int digit(unsigned char) { return 7; }\n'+X+'class M { public: int run(const char *I) { return digit(*I) + extra(); } };\n}\n')
def val(cc,std,s,o):
  os.makedirs(o,exist_ok=True); x=f'{o}/{cc}'
  r=subprocess.run([cc,'-w','-std='+std,'-I'+s,*[f'{s}/{f}' for f in os.listdir(s) if f.endswith('.cpp')],'-o',x],capture_output=True,text=True)
  return 'CE' if r.returncode else str(subprocess.run([x]).returncode)
def one(t):
  n,std,mode,(w,exe)=t; d=f'{OUT}/{n}-{std}-{mode}-{w}'; shutil.rmtree(d,ignore_errors=True); s=d+'/src'
  F=dict(P[n]); F['z.cpp']='namespace legacy { inline int o() { return 3; } }\nint z() { return legacy::o(); }\n'
  for p,x in F.items(): os.makedirs(os.path.dirname(f'{s}/{p}'),exist_ok=True); open(f'{s}/{p}','w').write(x)
  json.dump([{'directory':s,'file':f'{s}/{p}','arguments':['clang++-19','-I'+s,'-std='+std,'-c',f'{s}/{p}']} for p in F if p.endswith('.cpp')],open(d+'/cdb.json','w'))
  x=subprocess.run(['nice',exe,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','1','--db',d+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p']+MODE[mode],capture_output=True,text=True,env=env)
  open(d+'/err','w').write(x.stderr); p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
  a=[val(c,std,s,'work/x/a-'+os.path.basename(d)) for c in CC]; post=['-']*3; mv='-'
  if p:
    shutil.copytree(s,d+'/g'); q=subprocess.run(['patch','-p0','-s'],cwd=d+'/g',input=p,text=True,capture_output=True); post=['PATCH']*3 if q.returncode else [val(c,std,d+'/g','work/x/b-'+os.path.basename(d)) for c in CC]
  try:
    q=json.load(open(d+'/q')); st=q['stop_reason']; mv=q['stayer_census']['movers']; L=q['rounds'][0].get('site_ladders') or {}
    stay=[f"{u['name']}:{u['reason']}" for y in (L.get('judged_control') or {}).get('stays',[]) for u in y['units']]
    un=(L.get('judged_control') or {}).get('judgments'); d0=[f"{y['path'].split('/')[-1]}@{y['lo']}:{'/'.join(y['classes'])}" for y in L.get('sites',[]) if y['candidates']==0]
  except Exception as e: st='EXIT '+x.stderr.strip()[-200:].replace('\n',' '); stay=un=[]
  return f"{n} {std} {mode} {w} {'/'.join(a)} -> {'/'.join(post)} | {','.join(sorted(set(re.findall(r'^[+][+][+] (\S+)',p,re.M)))) or '-'} | {st} movers {mv} | stays {stay} | judgments {un} | {x.returncode}"
if __name__=='__main__':
  build(); more(); OUT='work/w/'+sys.argv[1]; bins=[b.split('=') for b in sys.argv[2].split(',')]; rx=sys.argv[5] if len(sys.argv)>5 else ''
  T=[(n,s,m,b) for n in P if re.search(rx,n) for s in sys.argv[4].split(',') for m in sys.argv[3].split(',') for b in bins]
  with ThreadPoolExecutor(4) as ex:
    for l in ex.map(one,T): print(l,flush=True)
