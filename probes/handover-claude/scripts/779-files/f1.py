DEP='#pragma once\nnamespace legacy { int unrelated(); namespace tok { enum Kind : unsigned short; } }\n'
def df(names): return '#ifndef TOK\n#define TOK(X)\n#endif\n'+''.join(f'TOK({n})\n' for n in names)+'#undef TOK\n'
KINDS='#pragma once\n#include "../dep/dep.h"\nnamespace legacy { namespace tok {\nenum Kind : unsigned short {\n#define TOK(X) X,\n#include "kinds.def"\n  NUM\n};\n} }\n'
def look(name='look',ns='tok',use='if (k == kc) return 9; '): return 'namespace legacy { namespace '+ns+' { inline int '+name+'(Kind k) { '+use+'switch (k) {\n#define TOK(X) case X: return 1 + X;\n#include "kinds.def"\n default: return 0; } } } }\n'
def prog(names,body,main,**more): return {'dep/dep.h':DEP,'own/kinds.def':df(names),'own/kinds.h':KINDS,'own/all.h':'#pragma once\n#include "kinds.h"\n'+body,'own/m.cpp':'#include "all.h"\n'+main,**more}
T3=['ka','kb','kc']
def picks(n): return 'namespace legacy {\n'+''.join(f'inline int pick{i}() {{ return {i%8} + tok::kc; }}\n' for i in range(n))+'}\n'
def call(n,x=''): return 'int main() { return ('+' + '.join(f'legacy::pick{i}()' for i in range(n))+x+' + legacy::tok::look(legacy::tok::kb)) % 200; }\n'
for n in (1,2,8,45): K[f'f1-{n}']=prog(T3,look()+picks(n),call(n))
K['f1-class']=prog(T3,look()+'namespace legacy { struct P { int m() { return tok::kc; } int n = tok::kb; }; }\n','int main() { return legacy::P().m() + legacy::P().n + legacy::tok::look(legacy::tok::kb); }\n')
K['f1-two']=prog(T3,look()+look('look2')+picks(3),call(3,' + legacy::tok::look2(legacy::tok::ka)'))
K['f1-before']=prog(T3,look()+picks(3)+look('look2'),call(3,' + legacy::tok::look2(legacy::tok::ka)'))
L20=[f'k{i}' for i in range(40)]+['ka','kb','kc']
K['f1-many']=prog(L20,look()+picks(8),call(8))
K['f1-many-two']=prog(L20,look()+picks(3)+look('look2'),call(3,' + legacy::tok::look2(legacy::tok::ka)'))
# look2 in a source of its own, whose reader has no other error
K['f1-tu']=prog(T3,look()+picks(3),'int two();\n'+call(3,' + two()'),**{'own/b.cpp':'#include "all.h"\n'+look('look2').replace('inline ','')+'int two() { return legacy::tok::look2(legacy::tok::ka); }\n'})
K['f1-nolook']=prog(T3,look(use='')+picks(3),call(3))
# the same without another file: the list is a macro
ONE='#pragma once\n#include "../dep/dep.h"\n#define LIST(TOK) TOK(ka) TOK(kb) TOK(kc)\nnamespace legacy { namespace tok {\n#define E(X) X,\nenum Kind : unsigned short { LIST(E) NUM };\n#define C(X) case X: return 1 + X;\ninline int look(Kind k) { if (k == kc) return 9; switch (k) { LIST(C) default: return 0; } }\n} }\n'
K['f1-list']={'dep/dep.h':DEP,'own/all.h':ONE+picks(3),'own/m.cpp':'#include "all.h"\n'+call(3)}
# F2
K['f2']=prog(T3,look()+'namespace legacy { struct Base { static int type() { return 7; } }; }\nnamespace app { namespace acme { struct tag; } using legacy::Base; }\n','int main() { return app::Base::type() + legacy::tok::look(legacy::tok::kb); }\n')
# long lists: the author's `two` with N tokens in the .def file
def long(k,n):
    d=dict(K[k]); d['own/kinds.def']=d['own/kinds.def'].replace('PUNCTUATOR(l_square',''.join(f'PUNCTUATOR(p{i}, "p")\n' for i in range(n))+'PUNCTUATOR(l_square'); return d
if 'two' in K:
    for n in (2,40,200): K[f'two-{n}']=long('two',n)
    for n in (40,): K[f'llvm-{n}']=long('llvm',n); K[f'wrong-two-global-{n}']=long('wrong-two-global',n)
# `two` and a pick: in a header of its own, and in the file of the list
def twopick(samefile):
    dep='#pragma once\nnamespace legacy { int unrelated(); namespace tok { enum Kind : unsigned short; } }\n'
    pick='namespace legacy { inline int pick() { return tok::kc; } }\n'
    kinds='#pragma once\n#include "../dep/dep.h"\n#define LIST(TOK) TOK(ka) TOK(kb) TOK(kc)\nnamespace legacy { namespace tok {\n#define E(X) X,\nenum Kind : unsigned short { LIST(E) NUM };\n} }\n'
    C='#define C(X) case X: return 1 + X;\n'
    d={'dep/dep.h':dep,'own/kinds.h':kinds+(pick if samefile else ''),'own/pick.h':'#pragma once\n#include "kinds.h"\n'+('' if samefile else pick),
    'own/spell.h':'#pragma once\n#include "kinds.h"\nnamespace legacy { int spell(tok::Kind k); }\n','own/look.h':'#pragma once\n#include "kinds.h"\nnamespace legacy { namespace tok { int look(Kind k); } }\n',
    'own/a.cpp':'#include "spell.h"\n'+C+'namespace legacy {\nusing namespace tok;\nint spell(tok::Kind k) { switch (k) { LIST(C) default: return 0; } }\n}\n',
    'own/b.cpp':'#include "look.h"\n'+C+'namespace legacy { namespace tok {\nint look(Kind k) { switch (k) { LIST(C) default: return 0; } }\n} }\n',
    'own/m.cpp':'#include "pick.h"\n#include "spell.h"\n#include "look.h"\nint main() { return legacy::pick() * 9 + legacy::spell(legacy::tok::ka) + legacy::tok::look(legacy::tok::kb) * 3; }\n'}
    return d
K['tp-same']=twopick(True); K['tp-other']=twopick(False)
if 'two' in K:
    PK='#pragma once\n#include "kinds.h"\nnamespace legacy { namespace tok { inline int pick() { return 0\n#define USE(X) + X\n#include "%s"\n; } } }\n'
    U='#ifdef USE\nUSE(r_square)\n#undef USE\n#endif\n'
    for n,f in (('same','kinds.def'),('other','uses.def')):
        d=dict(K['two']); d['own/'+f]=d.get('own/'+f,'')+U; d['own/pick.h']=PK%f
        d['own/m.cpp']='#include "pick.h"\n'+d['own/m.cpp'].replace('return ','return legacy::tok::pick() + '); K['mix-'+n]=d
if 'two' in K:
    for n in (2,40):
        d=long('two',n); names=['unknown','eof','l_square','r_square']+[f'p{i}' for i in range(n)]
        if 'TOK(eof)' not in d['own/kinds.def']: names.remove('eof')
        d['dep/dep.h']+='constexpr int '+', '.join(f'{t} = {100+i}' for i,t in enumerate(names))+';\n'
        d['own/other.h']=OTHER='#pragma once\nnamespace legacy { inline int other(int x) { return x; } }\n'
        d['own/m.cpp']='#include "other.h"\n'+d['own/m.cpp'].replace('return ','return legacy::other(3) + '); K[f'wl-{n}']=d
def lim(h,main,u=''):
    return {'dep/dep.h':DEP,'own/kinds.def':df(T3)+u,'own/kinds.h':KINDS,'own/h0.h':'#pragma once\n#include "kinds.h"\n'+h+'namespace legacy { namespace tok { int look(Kind k); } }\n',
    'own/a.cpp':'#include "h0.h"\nnamespace legacy { namespace tok { int look(Kind k) { switch (k) {\n#define TOK(X) case X: return 1 + X;\n#include "kinds.def"\n default: return 0; } } } }\n',
    'own/m.cpp':'#include "h0.h"\nint main() { return '+main+' + legacy::tok::look(legacy::tok::kc); }\n'}
F0='namespace legacy { using tok::kb; inline int first() { return kb; } }\n'
UU='#ifdef USE\nUSE(kc)\n#undef USE\n#endif\n'
PU='namespace legacy { namespace tok { inline int pick() { return 0\n#define USE(X) + X\n#include "kinds.def"\n; } } }\n'
PP='namespace legacy { inline int pick() { return tok::kc; } }\n'
PQ='namespace legacy { namespace tok { inline int pick() { return kc; } } }\n'
K['lim-a']=lim(F0,'legacy::first()')
K['lim-b']=lim(F0+PP,'legacy::first() + legacy::pick()')
K['lim-c']=lim(F0+PQ,'legacy::first() + legacy::tok::pick()')
K['lim-d']=lim(F0+PU,'legacy::first() + legacy::tok::pick()',UU)
K['lim-e']=lim(PU,'legacy::tok::pick()',UU)
K['lim-f']=lim(PQ,'legacy::tok::pick()')
def lg(h,main,src):
    d=lim(h,main,UU); d['own/a.cpp']=d['own/a.cpp']; d['own/u.cpp']=src; d['own/h0.h']+='int used();\n'; return d
US='#include "h0.h"\nnamespace legacy { namespace tok { int pick() { return 0\n#define USE(X) + X\n#include "kinds.def"\n; } } }\nint used() { return legacy::tok::pick(); }\n'
PD='namespace legacy { namespace tok { int pick(); } }\n'
K['lim-g']=lg(F0+PD,'legacy::first() + used()',US)
K['lim-h']=lg(PD,'used()',US)
K['lim-i']=lg(PP.replace('pick','mid')+PD,'legacy::mid() + used()',US)
K['lim-j']=lg('namespace legacy { int mid(); }\n'+PD,'legacy::mid() + used()',US); K['lim-j']['own/v.cpp']='#include "h0.h"\nnamespace legacy { int mid() { return tok::kc; } }\n'
if 'wl-40' in K:
    for n in (2,40):
        d=dict(K[f'wl-{n}']); d['own/base.h']='#pragma once\nnamespace legacy { struct Base { static int type() { return 7; } }; }\nnamespace app { namespace acme { struct tag; } using legacy::Base; }\n'
        d['own/m.cpp']='#include "base.h"\n'+d['own/m.cpp'].replace('return ','return app::Base::type() + '); K[f'wb-{n}']=d
# all readers rejected when the wrong remembered edits are tried: r221/r329 reduced
F5='namespace legacy { inline int mid() { return tok::kc; } }\n'
F0T='namespace legacy { namespace tok { inline int near() { return ka; } } }\n'
SW='namespace legacy { inline int far(tok::Kind k) { using namespace tok; switch (k) {\n#define TOK(X) case X: return 1 + X;\n#include "kinds.def"\n default: return 0; } } }\n'
SP='namespace legacy { inline int spare(int x) { return x; } }\n'
def pr(b,m): return prog(T3,b,'int main() { return '+m+'; }\n')
K['all-a']=pr(SW+F5+F0T+SP,'legacy::far(legacy::tok::kb) + legacy::mid() + legacy::tok::near() + legacy::spare(1)')
K['all-b']=pr(SW+F0T+SP,'legacy::far(legacy::tok::kb) + legacy::tok::near() + legacy::spare(1)')
K['all-c']=pr(SW+F5+F0T.replace('return ka','return 0 + ka')+SP,'legacy::far(legacy::tok::kb) + legacy::mid() + legacy::tok::near() + legacy::spare(1)')
K['all-d']=pr(SW+F5.replace('tok::kc','ID(tok::kc)').replace('namespace legacy','#define ID(X) X\nnamespace legacy')+F0T+SP,'legacy::far(legacy::tok::kb) + legacy::mid() + legacy::tok::near() + legacy::spare(1)')
d=dict(K['all-a']); d['own/h1.h']='#pragma once\n#include "kinds.h"\n'+F0T+SP; d['own/all.h']='#pragma once\n#include "kinds.h"\n'+SW+F5; d['own/m.cpp']='#include "all.h"\n#include "h1.h"\n'+d['own/m.cpp'].split('\n',1)[1]; K['all-e']=d
A1='#define ID(X) X\nnamespace legacy { inline int first() { return ID(tok::ka); } }\nnamespace legacy { namespace tok { inline int near() { return ka; } } }\nnamespace legacy { inline int far() { using namespace tok; int s = 0;\n#define TOK(X) s += X + 1;\n#include "kinds.def"\n return s; } }\n'
K['re-a']=pr(A1,'legacy::first() + legacy::tok::near() + legacy::far()')
SRC='#include "all.h"\nnamespace legacy { int far(tok::Kind k) { using namespace tok; switch (k) {\n#define TOK(X) case X: return 2 + X;\n#include "kinds.def"\n default: return 0; } } }\nnamespace legacy { namespace tok { int near() { return kb; } } }\n'
for n,first in (('b','namespace legacy { struct First { int m() { return tok::kb; } int v = tok::ka; }; }\n'),('c','namespace legacy { inline int first() { return tok::kb; } }\n')):
  for m,app in (('1','namespace app { using legacy::tok::ka; inline int used() { return ka; } }\n'),('2','')):
    d=prog(T3,app+'namespace legacy { int far(tok::Kind k); namespace tok { int near(); } }\n'+first,'int main() { return '+('app::used() + ' if app else '')+'legacy::far(legacy::tok::kb) + legacy::tok::near() + '+('legacy::First().m()' if n=='b' else 'legacy::first()')+'; }\n'); d['own/a.cpp']=SRC; K['re-'+n+m]=d
DK='#pragma once\nnamespace legacy { int unrelated(); namespace tok { enum Kind : unsigned short; } }\n'
KH='#pragma once\n#include "../dep/dep.h"\n#define ID(X) X\nnamespace legacy { namespace tok {\nenum Kind : unsigned short {\n#define TOK(X) X,\n#include "kinds.def"\n  NUM\n};\n} }\n'
def KD(*n,extra=''): return '#ifndef TOK\n#define TOK(X)\n#endif\n'+''.join(f'TOK({x})\n' for x in n)+'#undef TOK\n'+extra
FAR='namespace legacy { inline int far() { using namespace tok; int s = 0;\n#define TOK(X) s += X + sizeof(#X);\n#include "kinds.def"\n return s; } }\n'
NEAR='namespace legacy { namespace tok { inline int near() { return ka; } } }\n'
FST='namespace legacy { inline int first() { return ID(tok::ka); } }\n'
MM='#include "all.h"\nint main() { return legacy::tok::near() + legacy::far() + legacy::first(); }\n'
X='#ifdef USE\nUSE(kb)\n#undef USE\n#endif\n'
for n,(hdr,e,b) in {'1':(FST+NEAR+FAR,X,1),'2':(FST+NEAR+FAR,'',1),'3':(FST+NEAR+FAR,X,0),'4':(NEAR+FAR+FST,X,1)}.items():
    K['li-'+n]={'dep/dep.h':DK,'own/kinds.h':KH,'own/kinds.def':KD('ka','kb',extra=e),'own/all.h':'#pragma once\n#include "kinds.h"\n'+hdr,'own/m.cpp':MM,**({'own/b.cpp':'#include "kinds.h"\n'} if b else {})}
SRC2='#include "all.h"\nnamespace legacy { int far(tok::Kind k) { using namespace tok; switch (k) {\n#define TOK(X) case X: return 2 + X;\n#include "kinds.def"\n  default: return 0; } } }\nnamespace legacy { namespace tok { int near() { return kb; } } }\n'
H2='namespace app { using legacy::tok::ka; inline int used() { return ka; } }\nnamespace legacy { int far(tok::Kind k); }\nnamespace legacy { namespace tok { int near(); } }\nnamespace legacy { struct First { int m() { return tok::kb; } }; }\n'
M2='#include "all.h"\nint main() { return app::used() + legacy::far(legacy::tok::kb) + legacy::tok::near() + legacy::First().m()%s; }\n'
for n,(h,m,s) in {'1':(H2+'namespace legacy { inline int spare(int x) { return x; } }\n',' + legacy::spare(1)',SRC2),'2':(H2,'',SRC2),
  '3':(H2+'namespace app { int kind(legacy::tok::Kind k); }\nnamespace legacy { inline int spare(int x) { return x; } }\n',' + app::kind(legacy::tok::ka) + legacy::spare(1)',SRC2+'namespace app { int kind(legacy::tok::Kind k) { using namespace legacy::tok; return k == ka; } }\n')}.items():
    K['lj-'+n]={'dep/dep.h':DK,'own/kinds.h':KH.replace('#define ID(X) X\n',''),'own/kinds.def':KD('ka','kb','kc'),'own/all.h':'#pragma once\n#include "kinds.h"\n'+h,'own/m.cpp':M2%m,'own/a.cpp':s}
def big(NN,NS,NF):
    names=[f't{i}' for i in range(NN)]
    d='#ifndef TOK\n#define TOK(X)\n#endif\n#ifndef PUNCTUATOR\n#define PUNCTUATOR(X, Y) TOK(X)\n#endif\n'+''.join((f'PUNCTUATOR({x}, "{i%10}")\n' if i%2 else f'TOK({x})\n') for i,x in enumerate(names))+'#undef PUNCTUATOR\n#undef TOK\n'
    files={'dep/dep.h':DK,'own/kinds.h':KH.replace('#define ID(X) X\n',''),'own/kinds.def':d,
      'own/names.h':'#pragma once\n#include "kinds.h"\nnamespace legacy { namespace tok { const char *name(Kind k); int spell(Kind k); } }\n',
      'own/names.cpp':'#include "names.h"\nnamespace legacy { namespace tok {\nstatic const char *const names[] = {\n#define TOK(X) #X,\n#include "kinds.def"\n nullptr };\nconst char *name(Kind k) { return names[k]; }\nint spell(Kind k) { switch (k) {\n#define PUNCTUATOR(X, Y) case X: return Y[0];\n#include "kinds.def"\n default: return 0; } }\n} }\n'}
    calls=[]
    for s in range(NS):
        h=f'#pragma once\n#include "names.h"\nnamespace legacy {{\nstruct S{s} {{ int v = {s}; int get(tok::Kind k) const; }};\n'+''.join(f'int f{s}_{j}(int x);\n' for j in range(NF))+'}\n'
        c=f'#include "s{s}.h"\nnamespace legacy {{\nint S{s}::get(tok::Kind k) const {{ return k == tok::{names[(s*7)%NN]} ? v : 1; }}\n'+''.join(f'int f{s}_{j}(int x) {{ S{s} s; tok::Kind k = tok::{names[(s*3+j)%NN]}; return x + s.get(k) + int(k) % 3; }}\n' for j in range(NF))+'}\n'
        files[f'own/s{s}.h']=h; files[f'own/s{s}.cpp']=c; calls+=[f'legacy::f{s}_{j}({j})' for j in range(NF)]
    files['own/m.cpp']=''.join(f'#include "s{s}.h"\n' for s in range(NS))+'int main() { return ('+' + '.join(calls)+' + legacy::tok::spell(legacy::tok::t1)) % 200; }\n'
    return files
K['big-1']=big(300,40,8)
import re as _re
b2={p:(_re.sub(r'k == tok::t\d+ \? v : 1','int(k) % 2 ? v : 1',t) if p.startswith('own/s') else t) for p,t in K['big-1'].items()}
b2={p:(_re.sub(r'tok::Kind k = tok::t(\d+);',r'tok::Kind k = tok::Kind(\1);',t) if p.startswith('own/s') else t) for p,t in b2.items()}
b2['own/m.cpp']=b2['own/m.cpp'].replace('spell(legacy::tok::t1)','spell(legacy::tok::Kind(1))'); K['big-2']=b2
b3=dict(b2); b3['own/s7.cpp']=K['big-1']['own/s7.cpp']; K['big-3']=b3
K['big-s']=big(6,3,1)
KU='#pragma once\n#include "kinds.h"\nnamespace legacy { namespace tok { int spell(Kind k); } }\n'
SPL='#include "all.h"\nnamespace legacy { namespace tok { int spell(Kind k) { switch (k) {\n#define TOK(X) case X: return 3 + X;\n#include "kinds.def"\n  default: return 0; } } } }\n'
U='#include "all.h"\nnamespace legacy { int use(tok::Kind k) { return k == tok::kb ? 5 : 1; } }\n'
KHN=KH.replace('#define ID(X) X\n','')
def sm(names,users=1,kh=KHN,u=None,spl=SPL,ku=KU,dk=DK):
    d={'dep/dep.h':dk,'own/kinds.h':kh,'own/kinds.def':KD(*names),'own/all.h':ku,'own/spell.cpp':spl}
    calls=[]; decl=''
    for i in range(users):
        d[f'own/u{i}.cpp']=(u or U).replace('use(',f'use{i}('); decl+=f'namespace legacy {{ int use{i}(tok::Kind k); }}\n'; calls.append(f'legacy::use{i}(legacy::tok::Kind(1))')
    d['own/m.cpp']='#include "all.h"\n'+decl+'int main() { return legacy::tok::spell(legacy::tok::Kind(1)) + '+' + '.join(calls)+'; }\n'
    return d
N3=('ka','kb','kc')
K['sm-1']=sm(N3)                                   # list function in tok
K['sm-2']=sm(N3,2)
K['sm-3']=sm(N3,1,spl=SPL.replace('namespace legacy { namespace tok { int spell(Kind k) {','namespace legacy { int spell(tok::Kind k) { using namespace tok;').replace('} } } }','} } }'),ku=KU.replace('namespace legacy { namespace tok { int spell(Kind k); } }','namespace legacy { int spell(tok::Kind k); }')); K['sm-3']['own/m.cpp']=K['sm-3']['own/m.cpp'].replace('legacy::tok::spell','legacy::spell')
K['sm-moves']=sm(N3,dk='#pragma once\nnamespace legacy { int unrelated(); }\n')  # nobody holds the enumeration
SC=lambda s:s.replace('enum Kind','enum class Kind')
K['sm-scoped']={p:(t.replace('enum Kind','enum class Kind').replace('case X: return 3 + X','case Kind::X: return 3 + int(Kind::X)').replace('tok::kb','tok::Kind::kb')) for p,t in sm(N3).items()}
K['sm-nolist']=sm(N3,spl='#include "all.h"\nnamespace legacy { namespace tok { int spell(Kind k) { return k == kb ? 4 : 0; } } }\n')
# the same with more ordinary bodies
K['sm-tu']=sm(N3); del K['sm-tu']['own/u0.cpp']; K['sm-tu']['own/m.cpp']='#include "all.h"\nnamespace legacy { int use0(tok::Kind k) { return k == tok::kb ? 5 : 1; } }\nint main() { return legacy::tok::spell(legacy::tok::Kind(1)) + legacy::use0(legacy::tok::Kind(1)); }\n'
K['sm-q']=sm(N3,u=U.replace('k == tok::kb','k == legacy::tok::kb'))
K['sm-dir']=sm(N3,u=U.replace('return k == tok::kb','using namespace tok; return k == kb'))
K['sm-case']=sm(N3,u=U.replace('return k == tok::kb ? 5 : 1;','switch (k) { case tok::kb: return 5; default: return 1; }'))
K['sm-nospell']=sm(N3,spl='#include "all.h"\nnamespace legacy { namespace tok { int spell(Kind k) { return k ? 4 : 0; } } }\n')
NM='#include "all.h"\nnamespace legacy { namespace tok { static const char *const names[] = {\n#define TOK(X) #X,\n#include "kinds.def"\n nullptr };\nint spell(Kind k) { return names[k][1] - 90; } } }\n'
K['sm-names']=sm(N3,spl=NM)
K['big-t']=big(12,4,3)
d=sm(N3); d['own/m.cpp']=d['own/m.cpp'].replace('int main() { return ','int plain(int x);\nint main() { return plain(0) + ').replace('int plain','namespace legacy { int plain(int x); }\nint plainx',1).replace('plain(0)','legacy::plain(0)'); d['own/p.cpp']='namespace legacy { int plain(int x) { return x; } }\n'; K['sm-plain']=d
