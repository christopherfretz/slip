"""Programs of WP-594: name -> {file: text}; every *.cpp is a unit. Each links and returns 0. `rule` = (from, to)."""
O='#define OPEN namespace legacy\n'
P={}
def p(n,m,**x): P[n]={'m.cpp':m,**{k.replace("_","."):v for k,v in x.items()}}
E='int main() { return legacy::f()-legacy::A{3}.x; }\n'
# brief
p('brief',O+'#define BOTH(N) OPEN { struct A { int x; }; int f(); } namespace N { int f() { return 3; } }\nBOTH(legacy)\n'+E)
# both openings delivered by body tokens
p('body',O+'#define BOTH OPEN { struct A { int x; }; int f(); } OPEN { int f() { return 3; } }\nBOTH\n'+E)
p('body_direct','#define BOTH namespace legacy { struct A { int x; }; int f(); } namespace legacy { int f() { return 3; } }\nBOTH\n'+E)
p('disjoint','#define BOTH namespace legacy { struct A { int x; }; } namespace legacy { int f() { return 3; } }\nBOTH\n'+E)
p('disjoint_arg','#define BOTH(N) namespace legacy { struct A { int x; }; } namespace N { int f() { return 3; } }\nBOTH(legacy)\n'+E)
# three openings
p('three',O+'#define ALL(N) OPEN { struct A { int x; }; int f(); } namespace N { int f() { return 3; } } namespace N { int g() { return 1; } }\nALL(legacy)\nint main() { return legacy::f()-legacy::A{3}.x+legacy::g()-1; }\n')
p('three_body','#define ALL namespace legacy { struct A { int x; }; } namespace legacy { int f() { return 3; } } namespace legacy { int g() { return 1; } }\nALL\nint main() { return legacy::f()-legacy::A{3}.x+legacy::g()-1; }\n')
# the unit in the second opening only
p('second',O+'#define BOTH(N) OPEN { int f(); } namespace N { struct A { int x; }; int f() { return 3; } }\nBOTH(legacy)\n'+E)
p('second_body','#define BOTH namespace legacy { int f(); } namespace legacy { struct A { int x; }; int f() { return 3; } }\nBOTH\n'+E)
# two different roots at one invocation
p('roots_after','#define BOTH namespace legacy { struct A { int x; }; int f() { return 3; } } namespace other { int g() { return 1; } }\nBOTH\nint main() { return legacy::f()-legacy::A{3}.x+other::g()-1; }\n')
p('roots_before','#define BOTH namespace other { int g() { return 1; } } namespace legacy { struct A { int x; }; int f() { return 3; } }\nBOTH\nint main() { return legacy::f()-legacy::A{3}.x+other::g()-1; }\n')
p('roots_arg','#define BOTH(N) namespace legacy { struct A { int x; }; int f() { return 3; } } namespace N { int g() { return 1; } }\nBOTH(other)\nint main() { return legacy::f()-legacy::A{3}.x+other::g()-1; }\n')
p('roots_long','#define BOTH namespace other { namespace deep { } } namespace legacy { struct A { int x; }; int f() { return 3; } } namespace other::deep { int g() { return 1; } }\nBOTH\nint main() { return legacy::f()-legacy::A{3}.x+other::deep::g()-1; }\n')
p('twice','#define M namespace legacy { inline int g() { return 1; } }\n#define TWICE(x) x namespace other { x }\nTWICE(M)\nint main() { return legacy::g()-other::legacy::g(); }\n')
p('sub','#define BOTH namespace legacy { struct A { int x; }; } namespace legacy::sub { int f() { return 3; } }\nBOTH\nint main() { return legacy::sub::f()-legacy::A{3}.x; }\n')
p('sub_same','#define BOTH namespace legacy::sub { struct A { int x; }; } namespace legacy::sub { int f() { return 3; } }\nBOTH\nint main() { return legacy::sub::f()-legacy::sub::A{3}.x; }\n')
# shared header invoked twice with different arguments
H=O+'#define BOTH(N) OPEN { struct A { int x; }; int f(); } namespace N { int f() { return 3; } }\n'
P['hdr_two_units']={'both.h':'#pragma once\n'+H,'m.cpp':'#include "both.h"\nBOTH(legacy)\n'+E+'','b.cpp':'#include "both.h"\nBOTH(other)\nint h() { return other::f(); }\n'}
P['hdr_incl_twice']={'x.h':'OPEN2(NAME)\n','m.cpp':'#define OPEN2(N) namespace legacy { struct TAG { int x; }; int DECL(); } namespace N { int DECL() { return 3; } }\n#define NAME legacy\n#define TAG A\n#define DECL f\n#include "x.h"\n#undef NAME\n#undef TAG\n#undef DECL\n#define NAME other\n#define TAG B\n#define DECL g\n#include "x.h"\nint main() { return legacy::f()-legacy::A{3}.x+other::g()-legacy::B{3}.x; }\n'}
P['hdr_args']={'x.h':'#pragma once\n#define BOTH(N, T, F) namespace legacy { struct T { int x; }; int F(); } namespace N { int F() { return 3; } }\n','m.cpp':'#include "x.h"\nBOTH(legacy, A, f)\nBOTH(other, B, g)\nint main() { return legacy::f()-legacy::A{3}.x+other::g()-legacy::B{3}.x; }\n'}
# a class with out-of-line members across the two openings
p('cls','#define BOTH namespace legacy { struct C { int x; int m(); static int s; }; } namespace legacy { int C::m() { return x; } int C::s = 3; }\nBOTH\nint main() { return legacy::C{3}.m()-legacy::C::s; }\n')
p('cls_plus','#define BOTH namespace legacy { struct A { int x; }; struct C { int x; int m(); }; } namespace legacy { int C::m() { return x; } }\nBOTH\nint main() { return legacy::C{3}.m()-legacy::A{3}.x; }\n')
p('cls_arg','#define BOTH(N) namespace legacy { struct A { int x; }; struct C { int x; int m(); }; } namespace N { int C::m() { return x; } }\nBOTH(legacy)\nint main() { return legacy::C{3}.m()-legacy::A{3}.x; }\n')
# the second opening goes on after the invocation: same first byte, other bounds
p('tail','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy {\nHEAD\nint f() { return 3; }\n}\n'+E)
p('tail_brace','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy\nHEAD {\nint f() { return 3; }\n}\n'+E)
p('tail_stay','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy {\nHEAD\nint f() { return 3; }\nint g() { return 1; }\n}\nint main() { return legacy::f()-legacy::A{3}.x+legacy::g()-1; }\n')
P['tail_stay']['policy']='stay legacy::g\n'
# other content of a dropped opening
p('anon','#define BOTH namespace legacy { namespace { int k() { return 3; } } } namespace legacy { int f() { return k(); } }\nBOTH\nint main() { return legacy::f()-3; }\n')
p('stat','#define BOTH namespace legacy { static int k() { return 3; } } namespace legacy { int f() { return k(); } }\nBOTH\nint main() { return legacy::f()-3; }\n')
p('udir','namespace o { int k() { return 3; } }\n#define BOTH namespace legacy { using namespace o; } namespace legacy { int f() { return k(); } }\nBOTH\nint main() { return legacy::f()-3; }\n')
p('tmpl','#define BOTH namespace legacy { template <class T> struct S { int m(); }; template <class T> int S<T>::m() { return 3; } } namespace legacy { template struct S<int>; int f() { return S<int>().m(); } }\nBOTH\nint main() { return legacy::f()-3; }\n')
p('stay_one','#define BOTH namespace legacy { struct A { int x; }; } namespace legacy { int f() { return 3; } }\nBOTH\n'+E); P['stay_one']['policy']='stay legacy::f\n'
p('strz','#define STR(...) __VA_ARGS__ const char *s = #__VA_ARGS__;\n#define BOTH namespace legacy { struct A { int x; }; } STR(namespace legacy { int f() { return 3; } })\nBOTH\n'+E)
p('argtext','#define ID(...) __VA_ARGS__\nID(namespace legacy { struct A { int x; }; } namespace legacy { int f() { return 3; } })\n'+E)
p('nested','#define BOTH namespace a { struct A { int x; }; } namespace a { int f() { return 3; } }\nnamespace legacy { BOTH }\nint main() { return legacy::a::f()-legacy::a::A{3}.x; }\n')
P['usedby']={'m.cpp':'#define BOTH namespace legacy { struct A { int x; }; } namespace legacy { int f() { return 3; } }\nBOTH\nnamespace legacy { int h() { return f(); } }\nnamespace legacy { int use(A); }\nint main() { return legacy::h()-3+legacy::use({0}); }\n','b.cpp':'namespace legacy { struct A { int x; }; int use(A a) { return a.x; } }\n'}
# controls: no shared invocation / nested-name chain by macro
p('c_plain','namespace legacy { struct A { int x; }; int f(); } namespace legacy { int f() { return 3; } }\n'+E)
p('c_one','#define ONE namespace legacy { struct A { int x; }; int f() { return 3; } }\nONE\n'+E)
p('c_chain','#define ONE namespace legacy::sub { struct A { int x; }; int f() { return 3; } }\nONE\nint main() { return legacy::sub::f()-legacy::sub::A{3}.x; }\n')
p('c_two','#define ONE(T) namespace legacy { T }\nONE(struct A { int x; };) ONE(int f() { return 3; })\n'+E)
# what one body opening needs to move
p('m_plain','#define ONE namespace legacy { inline int f() { return 3; } }\nONE\nint main() { return legacy::f()-3; }\n')
p('m_ret','#define ONE namespace legacy { inline int f() { return 3; } }\nONE\nint main() { int r = legacy::f(); return r-3; }\n')
p('m_reopen','#define ONE namespace legacy { inline int f() { return 3; } }\nONE\nnamespace legacy { int g() { return f(); } }\nint main() { return legacy::g()+legacy::f()-6; }\n')
P['m_file']={'m.cpp':'#define ONE namespace legacy { int f() { return 3; } }\nONE\n','b.cpp':'namespace legacy { int f(); }\nint main() { return legacy::f()-3; }\n'}
p('m_reopen_only','#define ONE namespace legacy { inline int f() { return 3; } }\nONE\nnamespace legacy { int g() { return f(); } }\nint main() { return legacy::g()-3; }\n')
# users in another file, which writes its own opening: one body opening moves there on main (m_file)
U='namespace legacy { struct A { int x; }; int f(); }\nint main() { return legacy::f()-legacy::A{3}.x; }\n'
def x(n,m,u=U,**k): P[n]={'m.cpp':m,'b.cpp':u,**k}
x('x_brief',O+'#define BOTH(N) OPEN { struct A { int x; }; int f(); } namespace N { int f() { return 3; } }\nBOTH(legacy)\n')
x('x_disjoint_arg',O+'#define BOTH(N) OPEN { struct A { int x; }; } namespace N { int f() { return 3; } }\nBOTH(legacy)\n')
x('x_body',O+'#define BOTH OPEN { struct A { int x; }; int f(); } OPEN { int f() { return 3; } }\nBOTH\n')
x('x_body_direct','#define BOTH namespace legacy { struct A { int x; }; int f(); } namespace legacy { int f() { return 3; } }\nBOTH\n')
x('x_disjoint','#define BOTH namespace legacy { struct A { int x; }; } namespace legacy { int f() { return 3; } }\nBOTH\n')
x('x_second','#define BOTH namespace legacy { int f(); } namespace legacy { struct A { int x; }; int f() { return 3; } }\nBOTH\n')
x('x_three','#define ALL namespace legacy { struct A { int x; }; } namespace legacy { int f(); } namespace legacy { int f() { return 3; } }\nALL\n')
x('x_roots_after','#define BOTH namespace legacy { struct A { int x; }; int f() { return 3; } } namespace other { int g() { return 1; } }\nBOTH\n')
x('x_roots_before','#define BOTH namespace other { int g() { return 1; } } namespace legacy { struct A { int x; }; int f() { return 3; } }\nBOTH\n')
x('x_roots_long','#define BOTH namespace legacy { struct A { int x; }; int f() { return 3; } } namespace other::deep { int g() { return 1; } }\nBOTH\n')
x('x_sub','#define BOTH namespace legacy { struct A { int x; }; } namespace legacy::sub { int g() { return 1; } } namespace legacy { int f() { return 3; } }\nBOTH\n')
x('x_cls','#define BOTH namespace legacy { struct A { int x; }; struct C { int x; int m(); }; } namespace legacy { int C::m() { return x; } }\nBOTH\n','namespace legacy { struct A { int x; }; struct C { int x; int m(); }; }\nint main() { return legacy::C{3}.m()-legacy::A{3}.x; }\n')
x('x_cls_arg','#define BOTH(N) namespace legacy { struct A { int x; }; struct C { int x; int m(); }; } namespace N { int C::m() { return x; } }\nBOTH(legacy)\n','namespace legacy { struct A { int x; }; struct C { int x; int m(); }; }\nint main() { return legacy::C{3}.m()-legacy::A{3}.x; }\n')
x('x_stay','#define BOTH namespace legacy { struct A { int x; }; } namespace legacy { int f() { return 3; } }\nBOTH\n',policy='stay legacy::f\n')
x('x_strz','#define STR(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;\n#define BOTH namespace legacy { struct A { int x; }; int f(); } STR(namespace legacy { int f() { return 3; } })\nBOTH\n')
x('x_tail','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy {\nHEAD\nint f() { return 3; }\n}\n')
x('x_tail_brace','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy\nHEAD {\nint f() { return 3; }\n}\n')
x('x_twice','#define M namespace legacy { int f() { return 3; } struct A { int x; }; }\n#define TWICE(x) x namespace other { x }\nTWICE(M)\n')
P['x_hdr_units']={'both.h':'#pragma once\n'+H,'m.cpp':'#include "both.h"\nBOTH(legacy)\n','c.cpp':'#include "both.h"\nBOTH(other)\nint h() { return other::f(); }\n','b.cpp':U}
P['x_hdr_args']={'x.h':'#pragma once\n#define BOTH(T, F) namespace legacy { struct T { int x; }; int F(); } namespace legacy { int F() { return 3; } }\n','m.cpp':'#include "x.h"\nBOTH(A, f)\nBOTH(B, g)\n','b.cpp':'namespace legacy { struct A { int x; }; int f(); int g(); }\nint main() { return legacy::f()-legacy::A{3}.x+legacy::g()-3; }\n'}
x('x_anon','#define BOTH namespace legacy { struct A { int x; }; namespace { int k() { return 3; } } } namespace legacy { int f() { return k(); } }\nBOTH\n')
x('x_stat','#define BOTH namespace legacy { struct A { int x; }; static int k() { return 3; } } namespace legacy { int f() { return k(); } }\nBOTH\n')
# an opening that is a macro argument written by another macro: one opening, no second delivery
p('one_argm','#define M namespace legacy { inline int g() { return 1; } }\n#define ID(x) x\nID(M)\nint main() { return legacy::g()-1; }\n')
p('brace_out','#define HEAD namespace legacy\nHEAD {\nstruct A { int x; };\nint f() { return 3; }\n}\n'+E)
# stage 2: other places keyed by the start of an opening
p('empty_last','#define B namespace legacy { struct A { int x; }; int f() { return 3; } } namespace legacy { }\nB\n'+E)
p('empty_first','#define B namespace legacy { } namespace legacy { struct A { int x; }; int f() { return 3; } }\nB\n'+E)
x('x_empty_last','#define B namespace legacy { struct A { int x; }; int f() { return 3; } } namespace legacy { }\nB\n')
x('x_empty_first','#define B namespace legacy { } namespace legacy { struct A { int x; }; int f() { return 3; } }\nB\n')
p('expl','#define B namespace legacy { template <class T> struct S { T v; int m() { return 3; } }; } namespace legacy { template struct S<int>; } namespace legacy { }\nB\nint main() { return legacy::S<int>().m()-3; }\n')
p('arg_then','#define M namespace legacy { inline int g() { return 1; } }\n#define THEN(x) x int z = 1;\nTHEN(M)\nint main() { return legacy::g()-z; }\n')
x('x_arg_then','#define M namespace legacy { struct A { int x; }; int f() { return 3; } }\n#define THEN(x) x int z = 1;\nTHEN(M)\n')
x('x_twice_same','#define M namespace legacy { int f(); }\n#define TWICE(x) x x\nTWICE(M)\nnamespace legacy { int f() { return 3; } }\n')
x('x_twice_def','#define M(T) namespace legacy { T }\n#define TWICE(x) x x\nTWICE(M(int f();))\nM(int f() { return 3; })\n')
p('o_two','#define O namespace legacy { int g(); namespace a {\n#define C } }\nO int f() { return 3; } C\nnamespace legacy { int g() { return 3; } }\nint main() { return legacy::a::f()-legacy::g(); }\n')
p('o_apart','#define O namespace legacy { namespace a {\nO int f() { return 3; } } int g() { return 3; } }\nint main() { return legacy::a::f()-legacy::g(); }\n')
U2='namespace legacy { int g(); namespace a { int f(); } }\nint main() { return legacy::a::f()-legacy::g(); }\n'
x('x_o_two','#define O namespace legacy { int g(); namespace a {\n#define C } }\nO int f() { return 3; } C\nnamespace legacy { int g() { return 3; } }\n',U2)
x('x_o_apart','#define O namespace legacy { namespace a {\nO int f() { return 3; } } int g() { return 3; } }\n',U2)
x('x_o_stay','#define O namespace legacy { namespace a {\nO int f() { return 3; } int k() { return 1; } } int g() { return 3; } }\n',U2,policy='stay legacy::a::k\n')
x('x_o_stay2','#define O namespace legacy { namespace a {\nO int f() { return 3; } int k() { return 1; } } int h() { return 1; } int g() { return 3; } }\n',U2,policy='stay legacy::h\n')
T='#define TWO(A, B) namespace A { struct A1 { int x; }; } namespace B { int f() { return 3; } }\n'
UT='namespace legacy { struct A1 { int x; }; int f(); }\nint main() { return legacy::f()-legacy::A1{3}.x; }\n'
x('x_two_args',T+'TWO(legacy, legacy)\n',UT)
x('x_tri','#define TRI(A, B) namespace legacy { int h() { return 0; } } namespace A { struct A1 { int x; }; } namespace B { int f() { return 3; } }\nTRI(legacy, legacy)\n',UT)
x('x_tail_args','#define HEAD(A, B) namespace A { struct A1 { int x; }; } namespace B {\nHEAD(legacy, legacy)\nint f() { return 3; }\n}\n',UT)
x('x_tail_mix','#define HEAD(B) namespace legacy { struct A1 { int x; }; } namespace B {\nHEAD(legacy)\nint f() { return 3; }\n}\n',UT)
x('x_tail_mix2','#define HEAD(A) namespace A { struct A1 { int x; }; } namespace legacy {\nHEAD(legacy)\nint f() { return 3; }\n}\n',UT)
x('x_tail_other','#define HEAD namespace other { int o() { return 1; } } namespace legacy {\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_tail_other2','#define HEAD namespace legacy { struct A { int x; }; int f() { return 3; } } namespace other {\nHEAD\nint o() { return 1; }\n}\n')
x('x_tail_stay','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy {\nHEAD\nint f() { return 3; }\nint g() { return 1; }\n}\n',policy='stay legacy::g\n')
x('x_tail_stay_first','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy {\nHEAD\nint g() { return 1; }\nint f() { return 3; }\n}\n',policy='stay legacy::g\n')
x('x_tail_inc','#define HEAD namespace legacy { struct A { int x; }; } namespace legacy {\nHEAD\n#include "in.h"\n}\n',**{'in.h':'int f() { return 3; }\n'})
CC='namespace legacy { int f(); inline int k() { return 0; }\n#ifdef Q\n}\n#else\ninline int g() { return 1; } }\n#endif\n'
P['cond_q_first']={'x.h':CC.replace('inline int k() { return 0; }',''),'m.cpp':'#define Q\n#include "x.h"\n#undef Q\n#include "x.h"\nnamespace legacy { int f() { return 1; } }\nint main() { return legacy::f()-legacy::g(); }\n'}
P['cond_q_last']={'x.h':CC.replace('inline int k() { return 0; }',''),'m.cpp':'#include "x.h"\n#define Q\n#include "x.h"\nnamespace legacy { int f() { return 1; } }\nint main() { return legacy::f()-legacy::g(); }\n'}
P['cond_q_stay']={**P['cond_q_first'],'policy':'stay legacy::f\n'}
P['cond_q_stay_g']={**P['cond_q_first'],'policy':'stay legacy::g\n'}
P['ro']={}; del P['ro']
x('x_one_argm','#define M namespace legacy { struct A { int x; }; int f() { return 3; } }\n#define ID(x) x\nID(M)\n')
x('x_arg_text','#define OPEN namespace legacy\n#define ID(...) __VA_ARGS__\nID(int q; OPEN { struct A { int x; }; int f() { return 3; } })\n')
x('x_arg_text2','#define OPEN namespace legacy\n#define ID(...) __VA_ARGS__\nID(OPEN { struct A { int x; }; } OPEN { int f() { return 3; } })\n')
x('x_tri_apart','namespace legacy { int h() { return 0; } }\n#define ONE(A) namespace A { struct A1 { int x; }; int f() { return 3; } }\nONE(legacy)\n',UT)
FD='namespace legacy { int f() { return 3; } }\n'
x('x_plain_twice','#define M namespace legacy { int f(); }\nM\nM\n'+FD)
x('x_plain_line','#define M namespace legacy { int f(); }\nM M\n'+FD)
x('x_body_twice','#define M namespace legacy { int f(); }\n#define MM M M\nMM\n'+FD)
x('x_id_once','#define M namespace legacy { int f(); }\n#define ID(x) x\nID(M)\n'+FD)
x('x_plain_once','#define M namespace legacy { int f(); }\nM\n'+FD)
BO='#define BOTH(n) inline const char *s() { return #n; } namespace n {\n'
x('x_cut_plain','#define HEAD namespace legacy {\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_cut_two','#define HEAD namespace legacy { int k(); } namespace legacy {\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_cut_first',BO+'#define HEAD BOTH(legacy) int k(); } namespace legacy {\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_cut_last',BO+'#define HEAD namespace legacy { int k(); } BOTH(legacy)\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_cut_one',BO+'#define HEAD BOTH(legacy)\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_cut_empty','#define HEAD namespace legacy { } namespace legacy {\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_cut_wrap','#define HEAD namespace legacy { } namespace legacy {\nHEAD\nstruct A { int x; };\nint f() { return 3; }\nint g() { return 3; }\n}\n',policy='stay legacy::g\n')
x('x_cut_fempty',BO+'#define HEAD BOTH(legacy) } namespace legacy {\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
x('x_cut_lempty',BO+'#define HEAD namespace legacy { } BOTH(legacy)\nHEAD\nstruct A { int x; };\nint f() { return 3; }\n}\n')
CX='namespace legacy\n#ifdef Q\n{ int f(); }\n#else\n{ inline int g() { return 1; } }\n#endif\n'
P['cond_brace_last']={'x.h':CX,'m.cpp':'#include "x.h"\n#define Q\n#include "x.h"\nnamespace legacy { int f() { return 1; } }\nint main() { return legacy::f()-legacy::g(); }\n'}
P['cond_brace_first']={'x.h':CX,'m.cpp':'#define Q\n#include "x.h"\n#undef Q\n#include "x.h"\nnamespace legacy { int f() { return 1; } }\nint main() { return legacy::f()-legacy::g(); }\n'}
# The opening of m.cpp includes x.h; the macro-written unit's offset in x.h lies in the body range of m.cpp's opening.
for k,xh in {'own':'#define F int f() { return 3; }\nnamespace a { int k(); }\n//%s\nF\n','ownall':'#define F int f() { return 3; }\nnamespace a { F }\n//%s\nF\n','inst':'#define F template struct S<int>;\nnamespace a { int k(); }\n//%s\nF\n'}.items():
    P['incl_'+k]={'x.h':xh%('-'*40),'m.cpp':'namespace legacy {\ntemplate <class T> struct S { T v; };\n#include "x.h"\n//'+'-'*200+'\n}\nint main() { return 0; }\n'}
_m='namespace legacy {\ntemplate <class T> struct S { T v; };\n#include "x.h"\n//'+'-'*200+'\nint s();          \nint t();\n}\nint main() { return legacy::S<int>().v; }\n'
_h='#define INSTANTIATE_S template struct S<int>;\nnamespace a { int k(); }\n//'
_h+='-'*(_m.index('s();')-len(_h)-1)+'\nINSTANTIATE_S\n'
P['incl_stay']={'x.h':_h,'m.cpp':_m,'policy':'stay legacy::s\n'}
