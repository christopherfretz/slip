H="#pragma once\nnamespace llvm { namespace sys { int f(); } }\n"
D='#include "a.h"\nnamespace llvm { namespace sys { int f() { return 7; } } }\n'
B={'a.h':H,'d.cpp':D}
def m(t,**k): return dict(B,**{'m.cpp':'#include "a.h"\n'+t},**k)
R=('llvm::sys','llvm::msys')
P={}
def add(n,fs,rule=R): P[n]=(rule,fs)
add('global',m('using namespace llvm;\nusing namespace sys;\nint g() { return f(); }\nint main() { return g(); }\n'))
add('qualuse',m('using namespace llvm;\nusing namespace sys;\nint g() { return sys::f(); }\nint main() { return g(); }\n'))
add('withext',m('namespace llvm { int h() { return 0; } }\nusing namespace llvm;\nusing namespace sys;\nint g() { return f() + h(); }\nint main() { return g(); }\n'))
add('qualified',m('using namespace llvm::sys;\nint g() { return f(); }\nint main() { return g(); }\n'))
add('inside',m('namespace llvm { using namespace sys; int g() { return f(); } }\nint main() { return llvm::g(); }\n'))
# variants
H3="#pragma once\nnamespace a { namespace b { namespace sys { int f(); } } }\n"
D3='#include "a.h"\nnamespace a { namespace b { namespace sys { int f() { return 7; } } } }\n'
R3=('a::b::sys','a::b::msys')
add('three',{'a.h':H3,'d.cpp':D3,'m.cpp':'#include "a.h"\nusing namespace a;\nusing namespace b;\nusing namespace sys;\nint main() { return f(); }\n'},R3)
add('three_q',{'a.h':H3,'d.cpp':D3,'m.cpp':'#include "a.h"\nusing namespace a;\nusing namespace b::sys;\nint main() { return f(); }\n'},R3)
add('func',m('int main() { using namespace llvm; using namespace sys; return f(); }\n'))
add('func2',m('using namespace llvm;\nint main() { using namespace sys; return f(); }\n'))
add('alias',m('namespace L = llvm;\nusing namespace L;\nusing namespace sys;\nint main() { return f(); }\n'))
add('alias2',m('namespace S = llvm::sys;\nusing namespace llvm;\nusing namespace S;\nint main() { return f(); }\n'))
add('alias_q',m('namespace L = llvm;\nusing namespace L::sys;\nint main() { return f(); }\n'))
HI="#pragma once\nnamespace llvm { inline namespace v1 { namespace sys { int f(); } } }\n"
DI='#include "a.h"\nnamespace llvm { inline namespace v1 { namespace sys { int f() { return 7; } } } }\n'
for n,rl in [('inline',('llvm::v1::sys','llvm::v1::msys')),]:
  add(n,{'a.h':HI,'d.cpp':DI,'m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'},rl)
HN="#pragma once\nnamespace llvm { namespace sys { inline namespace v1 { int f(); } } }\n"
DN='#include "a.h"\nnamespace llvm { namespace sys { inline namespace v1 { int f() { return 7; } } } }\n'
add('inline_in',{'a.h':HN,'d.cpp':DN,'m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'})
add('hdr2',m('#include "u.h"\nint k();\nint main() { return f() + k() - 7; }\n',**{'u.h':'#pragma once\n#include "a.h"\nusing namespace llvm;\nusing namespace sys;\n','k.cpp':'#include "u.h"\nint k() { return f(); }\n'}))
add('hdr_split',m('using namespace llvm;\n#include "u.h"\nint main() { return f(); }\n',**{'u.h':'using namespace sys;\n'}))
add('hdr_split2',m('using namespace llvm;\n#include "u.h"\nint k();\nint main() { return f() + k() - 7; }\n',**{'u.h':'using namespace sys;\n','k.cpp':'#include "a.h"\nnamespace llvm { \n#include "u.h"\nint kk() { return f(); } }\nint k() { return llvm::kk(); }\n'}))
add('sub',{'a.h':"#pragma once\nnamespace llvm { namespace sys { namespace fs { int f(); } } }\n",'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }\n','m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys::fs;\nint main() { return f(); }\n'})
add('sub2',{'a.h':"#pragma once\nnamespace llvm { namespace sys { int f(); namespace fs { int e(); } } }\n",'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { int f() { return 3; } namespace fs { int e() { return 4; } } } }\n','m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys;\nusing namespace fs;\nint main() { return f() + e(); }\n'})
# wrong twins: another `sys` / `msys` is reachable
add('tw_msys_other',m('int f(int);\nnamespace o { namespace msys { inline int f(long) { return 1; } } }\nusing namespace llvm;\nusing namespace sys;\nusing namespace o;\nint main() { return f(); }\n'))
add('tw_msys_before',m('namespace o { namespace msys { inline int f() { return 1; } } }\nusing namespace o;\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'))
add('tw_global_msys',m('namespace msys { inline int f() { return 1; } }\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'))
add('tw_fallback',m('inline int f(...) { return 1; }\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'))
add('tw_fallback_ns',m('namespace o { template<class... T> int f(T...) { return 1; } }\nusing namespace o;\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'))
# exit-3 shapes: the closure
CH='#pragma once\nnamespace llvm { int h(); namespace sys { class P { public: static int a(); static int b(int); }; int f(); } }\n'
CI='using namespace llvm;\nusing namespace sys;\nint P::a() { return 3 + h(); }\nint P::b(int x) { return x; }\nint llvm::sys::f() { return P::a(); }\nint llvm::h() { return 0; }\n'
CC='#include "a.h"\nusing namespace llvm;\nusing namespace sys;\n#include "p.inc"\n'
CT='#include "a.h"\nnamespace {\nusing namespace llvm;\nusing namespace sys;\nint t() { return P::a() + sys::P::b(4) + f() - 3; }\n}\nint main() { return t(); }\n'
add('closure',{'a.h':CH,'p.inc':CI,'p.cpp':CC,'t.cpp':CT})
add('twice',{'a.h':CH,'p.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys;\nusing namespace llvm;\nusing namespace sys;\nint P::a() { return 7 + h(); }\nint P::b(int x) { return x; }\nint llvm::sys::f() { return P::a(); }\nint llvm::h() { return 0; }\nint main() { return f(); }\n'})
add('member',{'a.h':CH,'p.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys;\nint P::a() { return 7 + h(); }\nint P::b(int x) { return x; }\nint llvm::sys::f() { return P::a(); }\nint llvm::h() { return 0; }\nint main() { return f(); }\n'})
add('anon',{'a.h':H,'d.cpp':D,'m.cpp':'#include "a.h"\nnamespace {\nusing namespace llvm;\nusing namespace sys;\nint t() { return f(); }\n}\nint main() { return t(); }\n'})
FS={'a.h':"#pragma once\nnamespace llvm { namespace sys { namespace fs { int f(); } } }\n",'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }\n'}
add('sub_func',dict(FS,**{'m.cpp':'#include "a.h"\nusing namespace llvm;\nint main() { using namespace sys::fs; return f(); }\n'}))
add('sub_q',dict(FS,**{'m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace llvm::sys::fs;\nint main() { return f(); }\n'}))
add('sub_in',dict(FS,**{'m.cpp':'#include "a.h"\nnamespace llvm { using namespace sys::fs; int g() { return f(); } }\nint main() { return llvm::g(); }\n'}))
add('sub3',{'a.h':"#pragma once\nnamespace llvm { namespace sys { namespace fs { namespace d { int f(); } } } }\n",'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { namespace fs { namespace d { int f() { return 7; } } } } }\n','m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys::fs::d;\nint main() { return f(); }\n'})
HZ="#pragma once\nnamespace llvm { namespace sys { int f(); namespace z { using namespace llvm; } } }\n"
MZ='#include "a.h"\nusing namespace llvm::sys::z;\nusing namespace sys;\nint main() { return f(); }\n'
add('via_moved',{'a.h':HZ,'d.cpp':D,'m.cpp':MZ})
add('via_moved_out',{'a.h':HZ,'d.cpp':D,'m.cpp':MZ},('llvm::sys','mason::osys'))
add('via_moved_func',{'a.h':HZ,'d.cpp':D,'m.cpp':'#include "a.h"\nusing namespace llvm::sys::z;\nint main() { using namespace sys; return f(); }\n'})
HZ2="#pragma once\nnamespace llvm { namespace sys { namespace fs { int f(); } namespace z { using namespace llvm; } } }\n"
add('via_moved_sub',{'a.h':HZ2,'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }\n','m.cpp':'#include "a.h"\nusing namespace llvm::sys::z;\nusing namespace sys::fs;\nint main() { return f(); }\n'})
add('via_moved_sub_out',{'a.h':HZ2,'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }\n','m.cpp':'#include "a.h"\nusing namespace llvm::sys::z;\nusing namespace sys::fs;\nint main() { return f(); }\n'},('llvm::sys','mason::osys'))
add('via_o',m('namespace o { using namespace llvm; }\nusing namespace o;\nusing namespace sys;\nint main() { return f(); }\n'))
add('via_two',m('namespace o { using namespace llvm; }\nusing namespace o;\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'))
add('to_out',m('using namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'),('llvm::sys','mason::osys'))
add('to_out_same',m('using namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'),('llvm::sys','sys2'))
# one header, two nominees
FO={'a.h':"#pragma once\nnamespace llvm { namespace sys { namespace fs { int f(); } } }\nnamespace o { namespace sys { namespace fs { int e(); } } }\n",'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }\nnamespace o { namespace sys { namespace fs { int e() { return 0; } } } }\n','u.h':'using namespace sys::fs;\n','m.cpp':'#include "a.h"\nusing namespace llvm;\n#include "u.h"\nint k();\nint main() { return f() + k(); }\n','k.cpp':'#include "a.h"\nusing namespace o;\n#include "u.h"\nint k() { return e(); }\n'}
add('hdr_foreign_sub',FO)
FQ=dict(FO,**{'a.h':"#pragma once\nnamespace llvm { namespace sys { int f(); } }\nnamespace o { namespace sys { int e(); } }\n",'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { int f() { return 7; } } }\nnamespace o { namespace sys { int e() { return 0; } } }\n','u.h':'using namespace sys;\n'})
add('hdr_foreign',FQ)
FR=dict(FO,**{'u.h':'inline int uu() { return 0; }\nusing namespace sys::fs;\n'})
# FileOutputBuffer.cpp shape
add('fob',{'a.h':"#pragma once\nnamespace llvm { namespace sys { namespace fs { int f(); } struct M { int x; }; } }\n",'d.cpp':FS['d.cpp'],'m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace llvm::sys;\nnamespace { struct B { int c() { using namespace sys::fs; M m{0}; return f() + m.x; } }; }\nint main() { return B{}.c(); }\n'})
def z(t): return {'a.h':HZ,'d.cpp':D,'m.cpp':'#include "a.h"\n'+t}
add('via_macro',z('#define U using namespace llvm::sys::z;\nU\nusing namespace sys;\nint main() { return f(); }\n'))
add('via_macro_ns',z('#define NS llvm::sys::z\nusing namespace NS;\nusing namespace sys;\nint main() { return f(); }\n'))
add('macro_first',m('#define U using namespace llvm;\nU\nusing namespace sys;\nint main() { return f(); }\n'))
add('macro_second',m('#define U using namespace sys;\nusing namespace llvm;\nU\nint main() { return f(); }\n'))
add('macro_name',m('#define NS sys\nusing namespace llvm;\nusing namespace NS;\nint main() { return f(); }\n'))
add('in_moved',{'a.h':"#pragma once\nnamespace llvm { namespace sys { int f(); int e(); } }\n",'d.cpp':'#include "a.h"\nusing namespace llvm;\nnamespace llvm { namespace sys { namespace x { using namespace sys; int q() { return f(); } } int f() { return 7; } int e() { return x::q(); } } }\n','m.cpp':'#include "a.h"\nint main() { return llvm::sys::e(); }\n'})
add('in_moved_func',{'a.h':"#pragma once\nnamespace llvm { namespace sys { int f(); int e(); } }\n",'d.cpp':'#include "a.h"\nusing namespace llvm;\nint llvm::sys::f() { return 7; }\nint llvm::sys::e() { using namespace sys; return f(); }\n','m.cpp':'#include "a.h"\nint main() { return llvm::sys::e(); }\n'})
add('comment',m('using namespace llvm;\nusing namespace /*a*/ sys /*b*/ ;\nint main() { return f(); }\n'))
add('sub_comment',dict(FS,**{'m.cpp':'#include "a.h"\nusing namespace llvm;\nusing namespace sys :: /*x*/ fs;\nint main() { return f(); }\n'}))
add('three_q_comment',{'a.h':H3,'d.cpp':D3,'m.cpp':'#include "a.h"\nusing namespace a;\nusing namespace b /*x*/ :: sys;\nint main() { return f(); }\n'},R3)
add('shared_ord',m('#include "u.h"\nint k();\nint main() { return f() + k(); }\n',**{'u.h':'using namespace llvm;\nusing namespace sys;\n','k.cpp':'#include "a.h"\nnamespace w { namespace llvm { namespace sys { int e() { return 0; } } }\n#include "u.h"\nint k() { return e(); } }\nint k() { return w::k(); }\n'}))
# two readers, root rename: no directive on the retargeting reader's route
RR=('llvm','mason')
FA={'a.h':"#pragma once\nnamespace llvm { int f(); namespace fs { int f2(); } }\n",'b.h':"#pragma once\nnamespace w { namespace llvm { int e(); namespace fs { int e2(); } } }\n",'d.cpp':'#include "a.h"\n#include "b.h"\nnamespace llvm { int f() { return 3; } namespace fs { int f2() { return 4; } } }\nnamespace w { namespace llvm { int e() { return 0; } namespace fs { int e2() { return 0; } } } }\n'}
add('two_root',dict(FA,**{'u.h':'using namespace llvm;\n','m.cpp':'#include "a.h"\n#include "u.h"\nint k();\nint main() { return f() + k() + 4; }\n','k.cpp':'#include "b.h"\nusing namespace w;\n#include "u.h"\nint k() { return e(); }\n'}),RR)
add('two_root_sub',dict(FA,**{'u.h':'using namespace llvm::fs;\n','m.cpp':'#include "a.h"\n#include "u.h"\nint k();\nint main() { return f2() + k() + 3; }\n','k.cpp':'#include "b.h"\nusing namespace w;\n#include "u.h"\nint k() { return e2(); }\n'}),RR)
add('via_alias',z('namespace Z = llvm::sys::z;\nusing namespace Z;\nusing namespace sys;\nint main() { return f(); }\n'))
add('via_alias_macro',z('#define NA namespace Z = llvm::sys::z;\nNA\nusing namespace Z;\nusing namespace sys;\nint main() { return f(); }\n'))
add('via_block',z('int main() { using namespace llvm::sys::z; using namespace sys; return f(); }\n'))
add('via_o_moved',{'a.h':"#pragma once\nnamespace llvm { namespace sys { int f(); namespace z { } } }\nnamespace o { using namespace llvm; }\nnamespace llvm { namespace sys { namespace z { using namespace o; } } }\n",'d.cpp':D,'m.cpp':MZ})
add('via_struct',m('using namespace llvm;\nstruct Q { static int q() { using namespace sys; return f(); } };\nint main() { return Q::q(); }\n'))
add('via_tmpl',m('using namespace llvm;\ntemplate<class T> int q(T) { using namespace sys; return f(); }\nint main() { return q(1); }\n'))
add('two_same_step',m('namespace o { using namespace llvm; }\nnamespace p { using namespace llvm; }\nusing namespace o; using namespace p;\nusing namespace sys;\nint main() { return f(); }\n'))
AO=P['via_o_moved'][1]['a.h']
def vo(n,t): add(n,{'a.h':AO,'d.cpp':D,'m.cpp':'#include "a.h"\n'+t})
vo('vo_qual','using namespace llvm::sys::z;\nusing namespace llvm::sys;\nint main() { return f(); }\n')
vo('vo_qual_g','using namespace llvm::sys::z;\nusing namespace ::llvm::sys;\nint main() { return f(); }\n')
vo('vo_call','using namespace llvm::sys::z;\nint main() { return sys::f(); }\n')
vo('vo_call2','using namespace llvm::sys::z;\nusing namespace llvm::sys;\nint main() { return sys::f() + f() - 7; }\n')
vo('vo_alias','using namespace llvm::sys::z;\nnamespace S = sys;\nint main() { return S::f(); }\n')
vo('vo_decl','using namespace llvm::sys::z;\nusing sys::f;\nint main() { return f(); }\n')
vo('vo_only','using namespace llvm::sys::z;\nint main() { return llvm::sys::f(); }\n')
# wrong twins: old name still found after the move by another directive
add('tw_old_other',{'a.h':"#pragma once\nnamespace llvm { namespace sys { int f(); } }\nnamespace o { namespace sys { int f2(); } }\n",'d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { int f() { return 7; } } }\nnamespace o { namespace sys { int f2() { return 1; } } }\n','m.cpp':'#include "a.h"\nint f(long);\nint f(long) { return 1; }\nnamespace q { using namespace llvm; using namespace sys; int g() { return f(); } }\nnamespace r { using namespace o; using namespace sys; int g() { return f2(); } }\nint main() { return q::g() + r::g() - 1; }\n'})
# dropping the retarget rebinds: a fallback overload is visible
add('tw_rebind',m('int f(long = 0);\nint f(long) { return 1; }\nnamespace q { int f(int = 0) { return 2; } namespace i { using namespace llvm; int g() { using namespace sys; return ::q::f() * 0 + llvm::sys::f(); } } }\nint main() { return q::i::g(); }\n'))
add('tw_ovl',m('int f(...);\nint f(...) { return 1; }\nusing namespace llvm;\nusing namespace sys;\nint main() { return f(); }\n'))
# ---- stage 2: one text, two directives in one reader / wrong twins
A2="#pragma once\nnamespace llvm { namespace sys { int f(); } }\nnamespace o { namespace sys { int e(); } }\n"
D2='#include "a.h"\nnamespace llvm { namespace sys { int f() { return 7; } } }\nnamespace o { namespace sys { int e() { return 0; } } }\n'
A3=A2.replace("int e(); } }","int e(); } namespace msys { int e(); } }")
D3=D2.replace("int e() { return 0; } }","int e() { return 0; } } namespace msys { int e() { return 50; } }")
U={'u.h':'using namespace sys;\n'}
def tw(n,a,d,mm,**k): add(n,dict({'a.h':a,'d.cpp':d,'m.cpp':'#include "a.h"\n'+mm},**{x.replace('_','.'):y for x,y in k.items()}))
QM='namespace p { using namespace llvm;\n#include "u.h"\nint g() { return f(); } }\nnamespace q { %s\n#include "u.h"\nint g() { return e(); } }\nint main() { return p::g() + q::g(); }\n'
tw('one_text',A2,D2,QM%'using namespace o;',u_h=U['u.h'])
tw('one_text_msys',A3,D3,QM%'using namespace o;',u_h=U['u.h'])
# q's `sys` found lexically: no claim at all from that directive
tw('one_text_lex',A2,D2,QM%'namespace sys { inline int e() { return 0; } }',u_h=U['u.h'])
tw('one_text_lex_msys',A2,D2,QM%'namespace sys { inline int e() { return 0; } } namespace msys { inline int e() { return 50; } }',u_h=U['u.h'])
# second reader without `using namespace llvm;`
K='#include "a.h"\n%s\n#include "u.h"\nint k() { return e(); }\n'
MK='using namespace llvm;\n#include "u.h"\nint k();\nint main() { return f() + k(); }\n'
tw('rd2_lex',A2,D2,MK,u_h=U['u.h'],k_cpp=K%'namespace sys { inline int e() { return 0; } }')
tw('rd2_lex_msys',A2,D2,MK,u_h=U['u.h'],k_cpp=K%'namespace sys { inline int e() { return 0; } } namespace msys { inline int e() { return 50; } }')
tw('rd2_o_msys',A3,D3,MK,u_h=U['u.h'],k_cpp=K%'using namespace o;')
# local msys / sys that hides the new or old spelling
tw('hide_msys',A2,D2,'using namespace llvm;\nnamespace w { namespace msys { inline int f(int = 0) { return 50; } } using namespace sys; int g() { return f(); } }\nint main() { return w::g(); }\n')
tw('hide_msys_fn',A2,D2,'using namespace llvm;\nnamespace w { namespace msys { inline int f(int = 0) { return 50; } } int g() { using namespace sys; return f(); } }\nint main() { return w::g(); }\n')
tw('hide_msys_only',A2,D2,'using namespace llvm;\nnamespace w { namespace msys { } int f(int, int); int g() { using namespace sys; return llvm::sys::f(); } }\nint main() { return w::g(); }\n')
tw('hide_sys',A2,D2,'using namespace llvm;\nnamespace w { using namespace sys; namespace sys { inline int f(int) { return 50; } } int g() { return f(); } }\nint main() { return w::g(); }\n')
# another name in the reader is bound through msys / sys
tw('other_msys',A2.replace('int f(); }','int f(); struct msys { static int h(); }; }'),D2.replace('int f() { return 7; }','int f() { return 7; } int msys::h() { return 0; }'),'using namespace llvm;\nusing namespace sys;\nint main() { return f() + msys::h(); }\n')
tw('other_msys_g',A2,D2,'struct msys { static int h() { return 0; } };\nusing namespace llvm;\nusing namespace sys;\nint main() { return f() + msys::h(); }\n')
tw('other_msys_v',A2,D2,'int msys() { return 0; }\nusing namespace llvm;\nusing namespace sys;\nint main() { return f() + msys(); }\n')
# an overload found only through the old directive
tw('ovl_near',A2,D2,'using namespace llvm;\nnamespace w { inline int f(long, int = 0) { return 50; } namespace v { using namespace sys; } }\nnamespace x { using namespace sys; int g() { return f(); } }\nint main() { return x::g(); }\n')
tw('ovl_only',"#pragma once\nnamespace llvm { namespace sys { int f(int); } }\nint f(long);\n",'#include "a.h"\nnamespace llvm { namespace sys { int f(int) { return 7; } } }\nint f(long) { return 50; }\n','using namespace llvm;\nusing namespace sys;\nint main() { return f(1); }\n')
tw('ovl_only_fn',"#pragma once\nnamespace llvm { namespace sys { int f(int); } }\nint f(long);\n",'#include "a.h"\nnamespace llvm { namespace sys { int f(int) { return 7; } } }\nint f(long) { return 50; }\n','using namespace llvm;\nint main() { using namespace sys; return f(1); }\n')
tw('ovl_only_t',"#pragma once\nnamespace llvm { namespace sys { int f(int); } }\nint f(long);\n",'#include "a.h"\nnamespace llvm { namespace sys { int f(int) { return 7; } } }\nint f(long) { return 50; }\n','using namespace llvm;\nusing namespace sys;\ntemplate<class T> int g(T t) { return f(t); }\nint main() { return g(1); }\n')
# the old namespace partly stays: read-only extension of llvm::sys
# ---- question 3
# (a) one place, two keys
add('q3_keys',{'a.h':'#pragma once\nnamespace llvm { namespace sys { int f(); } }\nnamespace o { int f(); }\n','d.cpp':'#include "a.h"\nnamespace llvm { namespace sys { int f() { return 7; } } }\nnamespace o { int f() { return 0; } }\n','u.h':'static int z() { return f(); }\n','m.cpp':'#include "a.h"\nusing namespace llvm::sys;\n#include "u.h"\nint k();\nint main() { return z() + k(); }\n','k.cpp':'#include "a.h"\nusing namespace o;\n#include "u.h"\nint k() { return z(); }\n'})
add('q3_keys_root',{'a.h':'#pragma once\nnamespace legacy { int f(); }\nnamespace o { int f(); }\n','d.cpp':'#include "a.h"\nnamespace legacy { int f() { return 7; } }\nnamespace o { int f() { return 0; } }\n','u.h':'static int z() { return f(); }\n','m.cpp':'#include "a.h"\nusing namespace legacy;\n#include "u.h"\nint k();\nint main() { return z() + k(); }\n','k.cpp':'#include "a.h"\nusing namespace o;\n#include "u.h"\nint k() { return z(); }\n'},('legacy','acme'))
# (b) base image, directive inside the root
add('q3_stale',{'m.cpp':'namespace o { }\nnamespace legacy { int f() { return 7; } using namespace o; }\nint main() { return legacy::f(); }\n','POLICY':'stay legacy::f\n'},('legacy','acme'))
add('q3_stale_ctl',{'m.cpp':'namespace o { }\nnamespace legacy { int f() { return 7; } }\nint main() { return legacy::f(); }\n','POLICY':'stay legacy::f\n'},('legacy','acme'))
LR=('legacy','acme'); SP='stay legacy::f\n'
def qs(n,t,p=SP): add(n,{'m.cpp':t,'POLICY':p},LR)
qs('q3_s1','namespace o { }\nnamespace legacy { int f() { return 7; } namespace z { using namespace o; } }\nint main() { return legacy::f(); }\n')
qs('q3_s2','namespace o { }\nnamespace legacy { int f() { return 7; } namespace z { } }\nnamespace legacy { namespace z { using namespace o; } }\nint main() { return legacy::f(); }\n')
qs('q3_s3','namespace o { }\nnamespace legacy { int f() { return 7; } namespace z { using namespace o; } }\nusing namespace legacy::z;\nint main() { return legacy::f(); }\n')
qs('q3_s4','namespace legacy { int f() { return 7; } namespace z { using namespace legacy; } }\nusing namespace legacy::z;\nint main() { return f(); }\n')
qs('q3_s5','namespace legacy { int f(); namespace z { } }\nnamespace o { using namespace legacy; }\nnamespace legacy { namespace z { using namespace o; } }\nnamespace legacy { int f() { return 7; } }\nusing namespace legacy::z;\nint main() { return f(); }\n')
add('q3_nof',{'m.cpp':'namespace o { }\nnamespace legacy { namespace z { using namespace o; } }\nint main() { return 7; }\n'},LR)
def qq(n,t): add(n,{'m.cpp':t})
O1='namespace llvm { namespace sys { int f() { return 7; } namespace z { } } }\nnamespace o { using namespace llvm; }\nnamespace llvm { namespace sys { namespace z { using namespace o; } } }\n'
O2='namespace llvm { namespace sys { int f() { return 7; } namespace z { using namespace llvm; } } }\n'
qq('q3_t1',O1+'using namespace llvm::sys::z;\nnamespace S = sys;\nint main() { return S::f(); }\n')
qq('q3_t2',O2+'using namespace llvm::sys::z;\nnamespace S = sys;\nint main() { return S::f(); }\n')
qq('q3_t3',O2+'using namespace llvm::sys::z;\nusing sys::f;\nint main() { return f(); }\n')
qq('q3_t4',O1+'using namespace llvm::sys::z;\nnamespace S = sys;\nint main() { return 7; }\n')
qq('q3_t5',O2+'using namespace llvm::sys::z;\nnamespace S = sys;\nint main() { return 7; }\n')
qq('q3_t6','namespace llvm { namespace sys { int f() { return 7; } using namespace llvm; } }\nusing namespace llvm::sys;\nnamespace S = sys;\nint main() { return 7; }\n')
# nominee of the directive itself changes; *_L = same shape with `sys` found lexically (main writes it)
def nom(n,pre_w,body,mainx='w::g()'):
    tw(n,A2,D2,'using namespace llvm;\nnamespace w { '+pre_w+' '+body+' }\nint main() { return '+mainx+'; }\n')
    tw(n+'_L',A2,D2,'namespace llvm { namespace w { '+pre_w+' '+body+' } }\nint main() { return llvm::'+mainx+'; }\n')
nom('nom_empty','namespace msys { }','int g() { using namespace sys; return llvm::sys::f(); }')
nom('nom_ns','namespace msys { }','using namespace sys; int g() { return llvm::sys::f(); }')
nom('nom_other','namespace msys { inline int h() { return 50; } }','int g() { using namespace sys; return llvm::sys::f(); }')
nom('nom_tmpl','namespace msys { inline int f(int) { return 50; } }','template<class T> int t(T x) { using namespace sys; return f(x); } int g() { return llvm::sys::f(); }')
nom('nom_tmpl_i','namespace msys { inline int f(int = 0) { return 50; } }','template<class T> int t(T x) { using namespace sys; return sizeof(x) ? f() : 0; } int g() { return t(1); }')
nom('nom_tmpl_d','namespace msys { inline int f(int) { return 50; } }','struct V {}; inline int f(V) { return 7; } template<class T> int t(T x) { using namespace sys; return f(x); } int g() { return t(V{}) + llvm::sys::f() - 7; }')
