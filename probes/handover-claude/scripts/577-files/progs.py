"""The bug class: a mover declared outside every block of its namespace, and its neighbours."""
F='namespace legacy { template<class T> int k(T){ return 1; } }\n'
C='namespace legacy { template<class T> struct S { int v = 1; }; }\n'
V='namespace legacy { template <class T> struct V { static int k() { return 1; } static int s; }; template<class T> int V<T>::s = 1; }\n'
P={
'cls':C+'template<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v*10 + legacy::S<long>{}.v; }\n',
'fn':F+'template<> int legacy::k<int>(int){ return 5; }\nint main(){ return legacy::k(0)*10 + legacy::k(0L); }\n',
'fn_deduced':F+'template<> int legacy::k(int){ return 5; }\nint main(){ return legacy::k(0)*10 + legacy::k(0L); }\n',
'part':C+'template<class T> struct legacy::S<T*> { int v = 5; };\nint main(){ return legacy::S<int*>{}.v*10 + legacy::S<int>{}.v; }\n',
'mem':V+'template<> int legacy::V<int>::k(){ return 3; }\nint main(){ return legacy::V<int>::k()*10 + legacy::V<long>::k(); }\n',
'sdm':V+'template<> int legacy::V<int>::s = 3;\nint main(){ return legacy::V<int>::s*10 + legacy::V<long>::s; }\n',
'var':'namespace legacy { template<class T> constexpr int c = 1; }\ntemplate<> constexpr int legacy::c<int> = 5;\nint main(){ return legacy::c<int>*10 + legacy::c<long>; }\n',
'var_part':'namespace legacy { template<class T> constexpr int c = 1; }\ntemplate<class T> constexpr int legacy::c<T*> = 5;\nint main(){ return legacy::c<int*>*10 + legacy::c<long>; }\n',
'nested':'namespace legacy { template<class T> struct A { struct N { int v = 1; }; }; }\ntemplate<> struct legacy::A<int>::N { int v = 5; };\nint main(){ return legacy::A<int>::N{}.v*10 + legacy::A<long>::N{}.v; }\n',
'enum':'namespace legacy { template<class T> struct A { enum E : int; }; }\ntemplate<> enum legacy::A<int>::E : int { x = 5 };\nint main(){ return legacy::A<int>::x; }\n',
'nested_ns':'namespace legacy { namespace in { template<class T> struct S { int v = 1; }; } }\ntemplate<> struct legacy::in::S<int> { int v = 5; };\nint main(){ return legacy::in::S<int>{}.v; }\n',
'encl_ns':'namespace legacy { namespace in { template<class T> struct S { int v = 1; }; } template<> struct in::S<int> { int v = 5; }; }\nint main(){ return legacy::in::S<int>{}.v; }\n',
'outer_ns':'namespace out { namespace legacy2 { } }\n'+C+'template<> struct ::legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'other_ns':C+'namespace other { template<> struct legacy::S<int> { int v = 5; }; }\nint main(){ return legacy::S<int>{}.v; }\n',
'fwd_out':C+'template<> struct legacy::S<int>;\ntemplate<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'fwd_in_def_out':C+'namespace legacy { template<> struct S<int>; }\ntemplate<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'fwd_out_def_in':C+'template<> struct legacy::S<int>;\nnamespace legacy { template<> struct S<int> { int v = 5; }; }\nint main(){ return legacy::S<int>{}.v; }\n',
'use_in_body':'namespace legacy { struct X { int v = 4; }; inline int h(){ return 1; } template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<int> { X x; int v = 5; int g(){ return h() + legacy::h() + x.v; } };\nint main(){ return legacy::S<int>{}.g(); }\n',
'arg_moves':'namespace legacy { struct X { int v = 4; }; template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<legacy::X> { int v = 5; };\nint main(){ return legacy::S<legacy::X>{}.v; }\n',
'arg_stays':'struct Y {}; namespace legacy { template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<Y> { int v = 5; };\nint main(){ return legacy::S<Y>{}.v; }\n',
'fn_ret':'namespace legacy { struct X { int v = 4; }; template<class T> X k(T){ return {1}; } }\ntemplate<> legacy::X legacy::k<int>(int){ return X{5}; }\nint main(){ return legacy::k(0).v; }\n',
'two_files':{'h.h':'#pragma once\n'+C+'template<> struct legacy::S<int> { int v = 5; };\n','m.cpp':'#include "h.h"\nint main(){ return legacy::S<int>{}.v; }\n','o.cpp':'namespace legacy { int other(){ return 0; } }\n'},
'other_file':{'h.h':'#pragma once\n'+C,'sp.h':'#pragma once\n#include "h.h"\ntemplate<> struct legacy::S<int> { int v = 5; };\n','m.cpp':'#include "sp.h"\nint main(){ return legacy::S<int>{}.v; }\n'},
'cpp_only':{'h.h':'#pragma once\nnamespace legacy { template<class T> int k(T); }\n','k.cpp':'#include "h.h"\ntemplate<> int legacy::k<int>(int){ return 5; }\n','m.cpp':'#include "h.h"\nnamespace legacy { template<> int k<int>(int); }\nint main(){ return legacy::k(0); }\n'},
'ro_tmpl':{'dep/d.h':'#pragma once\n'+C,'m.cpp':'#include "d.h"\ntemplate<> struct legacy::S<int> { int v = 5; };\nnamespace legacy { int own(){ return 1; } }\nint main(){ return legacy::S<int>{}.v*10 + legacy::own(); }\n'},
'ro_spec':{'dep/d.h':'#pragma once\nnamespace legacy { template<class T> struct S; }\ntemplate<> struct legacy::S<int> { int v = 5; };\n','m.cpp':'namespace legacy { template<class T> struct S { int v = 1; }; int own(){ return 1; } }\n#include "d.h"\nint main(){ return legacy::S<int>{}.v*10 + legacy::own(); }\n'},
'ro_dest':{'dep/d.h':'#pragma once\nnamespace acme { struct D { int v = 2; }; }\n','m.cpp':'#include "d.h"\n'+C+'template<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v*10 + acme::D{}.v; }\n'},
'ro_both':{'dep/d.h':'#pragma once\nnamespace legacy { struct R { int v = 2; }; }\nnamespace acme { struct D { int v = 2; }; }\n','m.cpp':'#include "d.h"\n'+C+'template<> struct legacy::S<legacy::R> { R r; int v = 5; };\nint main(){ return legacy::S<legacy::R>{}.v*10 + legacy::R{}.v; }\n'},
'pinned':C.replace('}; }','}; int own(){ return 1; } }')+'template<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v*10 + legacy::own(); }\n',
'pin_spec':C.replace('}; }','}; int own(){ return 1; } }')+'template<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v*10 + legacy::own(); }\n',
'ei':C+'template struct legacy::S<char>;\nint main(){ return legacy::S<char>{}.v; }\n',
'ei_ext':C+'extern template struct legacy::S<char>;\ntemplate struct legacy::S<char>;\nint main(){ return legacy::S<char>{}.v; }\n',
'ei_fn':F+'extern template int legacy::k<char>(char);\ntemplate int legacy::k<char>(char);\nint main(){ return legacy::k(\'c\'); }\n',
'ei_var':'namespace legacy { template<class T> int c = 1; }\ntemplate int legacy::c<int>;\nint main(){ return legacy::c<int>; }\n',
'ei_spec':C+'template<> struct legacy::S<int> { int v = 5; };\ntemplate struct legacy::S<int>;\nint main(){ return legacy::S<int>{}.v; }\n',
'mem_ool':'namespace legacy { struct A { int f(); struct N; static int s; }; }\nint legacy::A::f(){ return 1; }\nstruct legacy::A::N { int v = 5; };\nint legacy::A::s = 3;\nint main(){ return legacy::A{}.f() + legacy::A::N{}.v + legacy::A::s; }\n',
'cls_ool':'namespace legacy { struct A; }\nstruct legacy::A { int v = 5; };\nint main(){ return legacy::A{}.v; }\n',
'enum_ool':'namespace legacy { enum class E : int; }\nenum class legacy::E : int { a = 5 };\nint main(){ return int(legacy::E::a); }\n',
'var_ool':'namespace legacy { extern int x; }\nint legacy::x = 5;\nint main(){ return legacy::x; }\n',
'tmpl_ool':'namespace legacy { template<class T> struct S; template<class T> int k(T); }\ntemplate<class T> struct legacy::S { int v = 5; };\ntemplate<class T> int legacy::k(T){ return 1; }\nint main(){ return legacy::S<int>{}.v + legacy::k(0); }\n',
'friend_q':'namespace legacy { template<class T> int k(T){ return 1; } struct A; int g(A&); }\nstruct legacy::A { friend int legacy::g(A&); friend int k<int>(int); private: int v = 5; };\nint legacy::g(A&a){ return a.v; }\nint main(){ legacy::A a; return legacy::g(a); }\n',
'friend_spec':'struct Z; namespace legacy { template<class T> int k(T&){ return 1; } }\nstruct Z { friend int legacy::k<Z>(Z&); private: int v = 5; };\ntemplate<> int legacy::k<Z>(Z& z){ return z.v; }\nint main(){ Z z; return legacy::k(z); }\n',
'friend_first':'namespace legacy { struct A { friend int h(A&){ return 5; } }; }\nint main(){ legacy::A a; return h(a); }\n',
'guide':'namespace legacy { template<class T> struct G { T t; G(T x):t(x){} G(T x,int):t(x){} }; G(const char*) -> G<int>; }\nint main(){ return legacy::G(5).t; }\n',
'using_spec':C+'using legacy::S;\ntemplate<> struct S<int> { int v = 5; };\nint main(){ return S<int>{}.v; }\n',
'udir_spec':C+'using namespace legacy;\ntemplate<> struct S<int> { int v = 5; };\nint main(){ return S<int>{}.v; }\n',
'alias_spec':C+'namespace L = legacy;\ntemplate<> struct L::S<int> { int v = 5; };\nint main(){ return L::S<int>{}.v; }\n',
'inline_ns':'namespace legacy { inline namespace v1 { template<class T> struct S { int v = 1; }; } }\ntemplate<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'block_fn':'namespace legacy { inline int f() { int g(int); return 1; } }\nint main(){ return legacy::f(); }\n',
'block_fn_def':'namespace legacy { inline int f() { int g(int); return g(4); } int g(int x){ return x; } }\nint main(){ return legacy::f(); }\n',
'block_var':'namespace legacy { inline int f() { extern int x; return x; } int x = 5; }\nint main(){ return legacy::f(); }\n',
'block_var_only':'namespace legacy { inline int f() { extern int x; return 1; } }\nint main(){ return legacy::f(); }\n',
'block_out':'namespace legacy { int f(); }\nint legacy::f() { int g(int); return 1; }\nint main(){ return legacy::f(); }\n',
'block_spec':F+'template<> int legacy::k<int>(int){ int g(int); return 5; }\nint main(){ return legacy::k(0); }\n',
'macro':C+'#define SPEC(T) template<> struct legacy::S<T> { int v = 5; };\nSPEC(int)\nint main(){ return legacy::S<int>{}.v; }\n',
'macro_arg':C+'#define ID(x) x\ntemplate<> struct ID(legacy::S<int>) { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'extern_c':C+'extern "C++" { template<> struct legacy::S<int> { int v = 5; }; }\nint main(){ return legacy::S<int>{}.v; }\n',
'concept':'namespace legacy { template<class T> concept I = sizeof(T)>1; template<class T> struct S { int v = 1; }; }\ntemplate<legacy::I T> struct legacy::S<T> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'member_tmpl':'namespace legacy { template<class T> struct A { template<class U> int m(U){ return 1; } }; struct B { template<class U> int m(U){ return 1; } template<class U> struct I { int v = 1; }; }; }\ntemplate<> template<> int legacy::A<int>::m<int>(int){ return 5; }\ntemplate<> int legacy::B::m<int>(int){ return 6; }\ntemplate<> struct legacy::B::I<int> { int v = 7; };\ntemplate<class U> struct legacy::B::I<U*> { int v = 8; };\nint main(){ return legacy::A<int>{}.m(0) + legacy::B{}.m(0) + legacy::B::I<int>{}.v + legacy::B::I<int*>{}.v; }\n',
'spec_mem_ool':C+'template<> struct legacy::S<int> { int f(); static int s; };\nint legacy::S<int>::f(){ return 5; }\nint legacy::S<int>::s = 3;\nint main(){ return legacy::S<int>{}.f() + legacy::S<int>::s; }\n',
'part_mem_ool':C+'template<class T> struct legacy::S<T*> { int f(); };\ntemplate<class T> int legacy::S<T*>::f(){ return 5; }\nint main(){ return legacy::S<int*>{}.f(); }\n',
}
P={k:(v if isinstance(v,dict) else {'m.cpp':v}) for k,v in P.items()}
P['concept']['min']=20
P['pinned']['policy']='stay legacy::S\n'
P['pin_spec']['policy']='stay legacy::own\n'
A={
'alias_hdr':C+'namespace L = legacy;\ntemplate<> struct L::S<int> { int v = 5; };\nint main(){ return L::S<int>{}.v; }\n',
'alias_in_ns':C+'namespace o { namespace L = ::legacy; }\ntemplate<> struct o::L::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'alias_fn':F+'namespace L = legacy;\ntemplate<> int L::k<int>(int){ return 5; }\nint main(){ return L::k(0); }\n',
'alias_plain':'namespace legacy { int f(); }\nnamespace L = legacy;\nint L::f(){ return 5; }\nint main(){ return L::f(); }\n',
'alias_mixed':'namespace legacy { template<class T> struct S { int v = 1; }; int own(){ return 1; } }\nnamespace L = legacy;\ntemplate<> struct L::S<int> { int v = 5; };\nint main(){ return L::S<int>{}.v*10+legacy::own(); }\n',
'alias_inner':'namespace legacy { namespace in { template<class T> struct S { int v = 1; }; } }\nnamespace L = legacy::in;\ntemplate<> struct L::S<int> { int v = 5; };\nint main(){ return L::S<int>{}.v; }\n',
'alias_two':{'h.h':'#pragma once\n'+C+'namespace L = legacy;\n','m.cpp':'#include "h.h"\ntemplate<> struct L::S<int> { int v = 5; };\nint main(){ return L::S<int>{}.v; }\n'},
'udir_outer':'namespace legacy { inline namespace v1 { template<class T> struct S { int v = 1; }; } template<> struct S<int> { int v = 5; }; }\nint main(){ return legacy::S<int>{}.v; }\n',
'udir_q':'namespace legacy { template<class T> struct S { int v = 1; }; }\nnamespace w { using namespace legacy; }\ntemplate<> struct w::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
'ud_q':'namespace legacy { template<class T> struct S { int v = 1; }; }\nnamespace w { using legacy::S; }\ntemplate<> struct w::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n',
}
P.update({k:(v if isinstance(v,dict) else {'m.cpp':v}) for k,v in A.items()})
P['alias_mixed']['policy']='stay legacy::own\n'
D={
'body_macro':'namespace legacy { inline int h(){ return 5; } template<class T> struct S { int v = 1; }; }\n#define H h()\ntemplate<> struct legacy::S<int> { int g(){ return H; } };\nint main(){ return legacy::S<int>{}.g(); }\n',
'body_macro_stay':'namespace legacy { inline int h(){ return 5; } int z(){ return 1; } template<class T> struct S { int v = 1; }; }\n#define H h()\ntemplate<> struct legacy::S<int> { int g(){ return H; } };\nint main(){ return legacy::S<int>{}.g() + legacy::z(); }\n',
'body_stay':'namespace legacy { inline int h(){ return 5; } template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<int> { int g(){ return h(); } };\nint main(){ return legacy::S<int>{}.g(); }\n',
'body_lambda':'namespace legacy { inline int h(){ return 5; } template<class T> int k(T){ return 1; } }\ntemplate<> int legacy::k<int>(int){ return []{ struct L { int f(){ return h(); } }; return L{}.f(); }(); }\nint main(){ return legacy::k(0); }\n',
'body_adl':'namespace legacy { struct X { int v = 4; }; inline int h(X){ return 5; } template<class T> int k(T){ return 1; } }\ntemplate<> int legacy::k<int>(int){ X x; return h(x); }\nint main(){ return legacy::k(0); }\n',
'body_op':'namespace legacy { struct X { int v = 4; }; inline int operator+(X a, X b){ return a.v+b.v; } template<class T> int k(T){ return 1; } }\ntemplate<> int legacy::k<int>(int){ X x; return x + x; }\nint main(){ return legacy::k(0); }\n',
'dest_clash':{'dep/d.h':'#pragma once\nnamespace acme { inline int h(){ return 7; } }\n','m.cpp':'#include "d.h"\nnamespace legacy { inline int hh(){ return 5; } template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<int> { int g(){ return hh(); } };\nint main(){ return legacy::S<int>{}.g() + acme::h(); }\n'},
'ret_type':'namespace legacy { struct X { int v = 4; }; template<class T> X k(T){ return {1}; } }\ntemplate<> auto legacy::k<int>(int) -> X { return X{5}; }\nint main(){ return legacy::k(0).v; }\n',
'inst_use':'namespace legacy { template<class T> struct S { int v = 1; }; template<class T> struct U { S<T> s; int g(){ return s.v; } }; }\ntemplate<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::U<int>{}.g()*10 + legacy::U<long>{}.g(); }\n',
'three_files':{'t.h':'#pragma once\n'+C,'a.h':'#pragma once\n#include "t.h"\ntemplate<> struct legacy::S<int> { int v = 5; };\n','b.h':'#pragma once\n#include "t.h"\ntemplate<class T> struct legacy::S<T*> { int v = 6; };\n','a.cpp':'#include "a.h"\nint fa(){ return legacy::S<int>{}.v; }\n','b.cpp':'#include "b.h"\nint fb(){ return legacy::S<int*>{}.v; }\n','c.cpp':'#include "t.h"\nint fa(); int fb();\nint main(){ return fa()*10+fb()+legacy::S<char>{}.v; }\n'},
'only_specs':{'dep/d.h':'#pragma once\nnamespace legacy { template<class T> struct S { int v = 1; }; }\n','m.cpp':'#include "d.h"\ntemplate<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n'},
'mixed_wrap':'namespace legacy { int own(); template<class T> struct S { int v = 1; }; struct K { int v = 2; }; }\ntemplate<> struct legacy::S<int> { K k; int v = 5; };\nint legacy::own(){ return legacy::S<int>{}.v + K{}.v; }\nint main(){ return legacy::own(); }\n',
}
P.update({k:(v if isinstance(v,dict) else {'m.cpp':v}) for k,v in D.items()})
P['body_macro_stay']['policy']='stay legacy::h\n'
P['body_stay']['policy']='stay legacy::h\n'
P['mixed_wrap']['policy']='stay legacy::own\n'
P['member_stay']={'m.cpp':P['member_tmpl']['m.cpp'].replace('struct B {','int own(){ return 0; } struct B {'),'policy':'stay legacy::own\n'}
G={
'spec_friend':'namespace legacy { template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<int> { int v = 5; friend int q(S s){ return s.v; } };\nint main(){ return q(legacy::S<int>{}); }\n',
'spec_friend_decl':'namespace legacy { template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<int> { int v = 5; friend int q(S s); };\nint main(){ return legacy::S<int>{}.v; }\n',
'spec_elab':'namespace legacy { template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<int> { int v = 5; struct Y* p = nullptr; };\nint main(){ return legacy::S<int>{}.v; }\n',
'elab':'namespace legacy { struct B { int v = 5; struct Y* p = nullptr; }; struct Z* g(struct W*); }\nint main(){ return legacy::B{}.v; }\n',
'elab_block':'namespace legacy { inline int f(){ struct Y* p = nullptr; return p ? 1 : 5; } }\nint main(){ return legacy::f(); }\n',
'spec_mem_friend':'namespace legacy { struct A { struct N; int v = 5; }; }\nstruct legacy::A::N { int v = 5; friend int q(N n){ return n.v; } };\nint main(){ return q(legacy::A::N{}); }\n',
'spec_block_friend':'namespace legacy { template<class T> struct S { int v = 1; }; }\ntemplate<> struct legacy::S<int> { int v = 5; friend int q(S s){ int zz(int); return s.v; } };\nint main(){ return q(legacy::S<int>{}); }\n',
'udir_q_mixed':{'m.cpp':P['udir_q']['m.cpp'].replace('int v = 1; };','int v = 1; }; int own(){ return 1; }'),'policy':'stay legacy::own\n'},
'udir_q_pinned':{'m.cpp':P['udir_q']['m.cpp'],'policy':'stay legacy::S\n'},
'block_mixed':{'m.cpp':'namespace legacy { inline int f() { int g(int); return 5; } int own(){ return 1; } }\nint main(){ return legacy::f(); }\n','policy':'stay legacy::own\n'},
'block_pinned':{'m.cpp':'namespace legacy { inline int f() { int g(int); return 5; } int own(){ return 1; } }\nint main(){ return legacy::f(); }\n','policy':'stay legacy::f\n'},
'block_tmpl':'namespace legacy { template<class T> int f(T) { int g(T); extern int y; return 5; } }\nint main(){ return legacy::f(0); }\n',
'block_member':'namespace legacy { struct B { int f() { int g(int); return 5; } }; }\nint main(){ return legacy::B{}.f(); }\n',
'block_lambda':'namespace legacy { inline auto l = []{ int g(int); return 5; }; }\nint main(){ return legacy::l(); }\n',
'block_hdr':{'h.h':'#pragma once\nnamespace legacy { inline int f() { int g(int); return 5; } }\n','m.cpp':'#include "h.h"\nint main(){ return legacy::f(); }\n','o.cpp':'namespace legacy { int g(int x){ return x; } }\n'},
'udir_two':{'h.h':'#pragma once\nnamespace legacy { template<class T> struct S { int v = 1; }; }\nnamespace w { using legacy::S; }\n','a.cpp':'#include "h.h"\nint fa(){ return legacy::S<long>{}.v; }\n','m.cpp':'#include "h.h"\ntemplate<> struct w::S<int> { int v = 5; };\nint fa();\nint main(){ return legacy::S<int>{}.v*10+fa(); }\n'},
}
P.update({k:(v if isinstance(v,dict) else {'m.cpp':v}) for k,v in G.items()})
P['nested_elab']={'m.cpp':'namespace legacy { struct A { struct N; int v = 5; }; }\nstruct legacy::A::N { struct W* p = nullptr; };\nint main(){ return legacy::A{}.v; }\n'}
S5='#define PAIR(A, B) struct A; struct B;\n'
P['stay_dest']={'m.cpp':'namespace acme { struct Q { int n = 0; }; }\nnamespace legacy { struct M; struct N; struct Q { int n = 5; }; }\nint main(){ return legacy::Q{}.n; }\n','policy':'stay legacy::M\n'}
P['stay_dest_nopol']={'m.cpp':P['stay_dest']['m.cpp']}
T0='namespace legacy { namespace sub { inline int h(){ return 5; } struct X { int v = 3; }; } inline int h2(){ return 2; } template<class T> struct S { int v = 1; }; struct U { int v = 4; }; }\n'
def two(n,pre,body,pol,post='',ret='legacy::S<int>{}.g()'):
    spec='struct %sS<int> { '+body+' };'
    P['pin_out_'+n]={'m.cpp':T0+pre+'template<> '+spec%'legacy::'+post+'\nint main(){ return '+ret+'; }\n','policy':pol}
    P['pin_in_'+n]={'m.cpp':T0+pre+'namespace legacy { template<> '+spec%''+' }'+post+'\nint main(){ return '+ret+'; }\n','policy':pol}
two('mac_sub','#define H sub::h()\n','int g(){ return H; }','stay legacy::sub::h\n')
two('mac_type','#define TX sub::X\n','TX x; int g(){ return x.v; }','stay legacy::sub::X\n')
two('mac_base','#define TX U\n','TX x; int g(){ return x.v; }','stay legacy::U\n')
two('mac_mover','#define TX U\n','TX x; int g(){ return x.v + h2(); }','stay legacy::h2\n')
two('mac_shared','#define TX U\n','TX x; int g(){ return x.v + h2(); }','stay legacy::h2\n','\nnamespace legacy { TX uu; }')
two('mac_two','#define TX U\nnamespace legacy { TX uu; }\n','TX x; int g(){ return x.v; }','stay legacy::U\n')
two('udl','','int g(){ using namespace sub; return h(); }','stay legacy::sub::h\n')
two('ali','','int g(){ namespace q = sub; return q::h(); }','stay legacy::sub::h\n')
two('usd','','int g(){ using sub::h; return h(); }','stay legacy::sub::h\n')
two('base','','int g(){ return sub::X{}.v; }','stay legacy::sub::X\n')
P['ool_ali']={'m.cpp':T0+'namespace legacy { int f(); }\nint legacy::f(){ namespace q = sub; return q::h(); }\nint main(){ return legacy::f(); }\n','policy':'stay legacy::sub::h\n'}
P['ool_cls_ali']={'m.cpp':T0+'namespace legacy { struct C { int f(); }; }\nint legacy::C::f(){ namespace q = sub; return q::h(); }\nint main(){ return legacy::C{}.f(); }\n','policy':'stay legacy::sub::h\n'}
P['tu_local']={'m.cpp':C+'namespace { struct X { int v = 5; }; }\ntemplate<> struct legacy::S<X> { X x; int v = 5; };\nint main(){ return legacy::S<X>{}.v; }\n'}
P['keyless']={'m.cpp':C+'typedef struct { int v; } X;\nnamespace { auto l = []{ return 1; }; }\ntemplate<> struct legacy::S<decltype(l)> { int v = 5; };\nint main(){ return legacy::S<decltype(l)>{}.v; }\n'}
P['anon_ns']={'m.cpp':'namespace legacy { namespace { template<class T> struct S { int v = 1; }; } }\ntemplate<> struct legacy::S<int> { int v = 5; };\nint main(){ return legacy::S<int>{}.v; }\n'}
P['elabmin']={'m.cpp':open('$BUILD/577-scratch/probe/m.cpp').read()}

# block-scope declarations in a function template
P['btm_int']={'m.cpp':'namespace legacy { template <class T> int p(T) { int i(int); return 1; } }\nint main(){ return legacy::p(0); }\n'}
P['btm_dep']={'m.cpp':'namespace legacy { template <class T> int p(T) { int i(T); return 1; } }\nint main(){ return legacy::p(0); }\n'}
P['btm_noinst']={'m.cpp':'namespace legacy { template <class T> int p(T) { int i(int); return 1; } }\nint main(){ return 1; }\n'}
P['btm_var']={'m.cpp':'namespace legacy { template <class T> int p(T) { extern int i; return 1; } }\nint main(){ return legacy::p(0); }\n'}
P['fn_int']={'m.cpp':'namespace legacy { inline int p() { int i(int); return 1; } }\nint main(){ return legacy::p(); }\n'}
P['btm_lib']={'m.cpp':'namespace legacy { template <class T> int p(T) { int i(int); return 1; } }\nint t(){ return legacy::p(0); }\nint main(){ return t(); }\n'}
P['btm_25']={'m.cpp':"namespace legacy { inline int f25() { int g25(int); extern int x25; return 1; }\nstruct B25 { int m() { int h25(int); return 1; } };\ntemplate <class T> int p25(T) { int i25(int); return 1; }\ninline auto l25 = [] { int j25(int); return 1; }; int o25(); }\nint legacy::o25() { int n25(int); return 1; }\nint main() { return legacy::f25() + legacy::B25{}.m() + legacy::p25(0) + legacy::l25() + legacy::o25(); }\n"}
# every one of the 6 declarations is seen in the result: h, S, S<int> (stay); h2, X, U (move); names of both sides looked up in the half that stays
P['ali_values']={'m.cpp':'namespace acme { inline int trap(){ return 100; } }\nnamespace legacy { namespace sub { inline int h(){ return 5; } struct X { int v = 3; }; } inline int h2(){ return 2; } inline int trap(){ return 1; } template<class T> struct S { int v = 7; }; struct U { int v = 4; }; }\ntemplate<> struct legacy::S<int> { int g(){ namespace q = sub; return q::h() * 10; } int k(){ return U{}.v + h2(); } sub::X x; };\nint main(){ return legacy::S<int>{}.g() + legacy::S<int>{}.k() + legacy::S<int>{}.x.v + legacy::S<long>{}.v + legacy::sub::h() + legacy::h2() + legacy::U{}.v + legacy::sub::X{}.v; }\n','policy':'stay legacy::sub::h\n'}
P['ali_values2']={'m.cpp':P['ali_values']['m.cpp'].replace('namespace acme { inline int trap(){ return 100; } }\n','').replace(' inline int trap(){ return 1; }',''),'policy':'stay legacy::sub::h\n'}
# M9: an explicit instantiation written outside, then names of it in a unit that stays, one that moves, and at file scope
for _n,_d,_u in (('cls','template<class T> struct S { int v = 5; };','S<char>{}.v'),('fn','template<class T> int k(T){ return 5; }','k(char(0))'),('var','template<class T> int c = 5;','c<char>'),('fnx','template<class T> int k(T){ return 5; }','k<char>(0)')):
    _i={'cls':'struct legacy::S<char>;','fn':'int legacy::k<char>(char);','fnx':'int legacy::k<char>(char);','var':'int legacy::c<char>;'}[_n]
    for _x in ('','extern '):
        P['m9_'+_n+('_ext' if _x else '')]={'m.cpp':f'namespace legacy {{ {_d} }}\n{_x}template {_i}\nnamespace legacy {{ inline int stays(){{ return {_u}; }} inline int moves(){{ return {_u}; }} }}\nint main(){{ using namespace legacy; return stays() * 10 + moves() + {_u}; }}\n'+(f'template {_i}\n' if _x else ''),'policy':'stay legacy::stays\n'}
P['m9_member']={'m.cpp':'namespace legacy { template<class T> struct S { int f(){ return 5; } struct N { int v = 3; }; }; }\ntemplate int legacy::S<char>::f();\ntemplate struct legacy::S<int>::N;\nnamespace legacy { inline int stays(){ return S<char>{}.f() + S<int>::N{}.v; } inline int moves(){ return S<char>{}.f() + S<int>::N{}.v; } }\nint main(){ return legacy::stays() * 10 + legacy::moves(); }\n','policy':'stay legacy::stays\n'}
# M9: names held by an explicit instantiation written outside (parameter, return type, template arguments), the named class moving or staying
_K='namespace legacy { struct X { int v = 5; }; template<class T> int k(T t){ return t.v; } template<class T> struct R { int v = 5; }; template<class T> R<T> r(T){ return {}; } template<class T, class U = X> struct S { int v = 5; }; }\n'
for _n,_i in (('param','template int legacy::k(X);'),('param_q','template int legacy::k(legacy::X);'),('param_targ','template int legacy::k<legacy::X>(X);'),('ret','template legacy::R<legacy::X> legacy::r(X);'),('arg','template struct legacy::S<legacy::X>;'),('arg_using','using legacy::X;\ntemplate struct legacy::S<X>;')):
    for _s in ('','legacy::X','legacy::k','legacy::R'):
        P[f'm9h_{_n}_{_s[8:] or "none"}']={'m.cpp':_K+_i+'\nint main(){ return legacy::k(legacy::X{}) + legacy::r(legacy::X{}).v + legacy::S<legacy::X>{}.v; }\n'}|({'policy':f'stay {_s}\n'} if _s else {})
# what a template's body declares at block scope (the count fix)
_b='namespace legacy { %s }\nint main() { return %s; }\n'
_T='template <class T> int p(T t) { int i(int); return %s; }'
P['pb_fn']={'m.cpp':_b%(_T%'5','legacy::p(0)')}
P['pb_var']={'m.cpp':_b%('template <class T> int p(T) { extern int v; return 5; }','legacy::p(0)')}
P['pb_defined']={'m.cpp':_b%(_T%'i(t)'+' inline int i(int x) { return x + 5; }','legacy::p(0)')}
P['pb_member']={'m.cpp':_b%('template <class T> struct S { int p() { int i(int); return 5; } };','legacy::S<int>().p()')}
P['pb_uninst']={'m.cpp':_b%(_T%'5'+' inline int r() { return 5; }','legacy::r()')}
P['pb_plain_too']={'m.cpp':_b%(_T%'5'+' inline int q() { int i(int); return 6; }','legacy::p(0) + legacy::q()')}
P['pb_two']={'m.cpp':_b%(_T%'5'+' template <class T> int q(T) { int i(int); return 6; }','legacy::p(0) + legacy::q(0)')}
P['pb_split']={'m.cpp':_b%(_T%'i(t)'+' } namespace legacy { inline int i(int x) { return x + 5; }','legacy::p(0)'),'policy':'stay legacy::p\n'}
P['pb_split_plain']={'m.cpp':_b%(_T%'5'+' } namespace legacy { inline int q() { int i(int); return 6; }','legacy::p(0) + legacy::q()'),'policy':'stay legacy::p\n'}
P['pb_split_two']={'m.cpp':_b%(_T%'5'+' } namespace legacy { template <class T> int q(T) { int i(int); return 6; }','legacy::p(0) + legacy::q(0)'),'policy':'stay legacy::q\n'}
P['pb_ro']={'dep/d.h':'#pragma once\nnamespace legacy { template <class T> int p(T t) { int i(int); return i(t); } }\nnamespace acme { struct D {}; }\n','m.cpp':'#include "d.h"\nnamespace legacy { int i(int x) { return x + 5; } struct Z { int v = 1; }; }\nint main() { return legacy::p(0) + legacy::Z{}.v; }\n'}
P['pb_hdr']={'h.h':'#pragma once\nnamespace legacy { template <class T> int p(T) { int i(int); return 5; } }\n','a.cpp':'#include "h.h"\nint fa() { return legacy::p(0); }\n','m.cpp':'#include "h.h"\nint fa();\nint main() { return fa() * 10 + legacy::p(1L); }\n'}
P['pb_spec']={'m.cpp':'namespace legacy { template <class T> int k(T) { int i(int); return 1; } }\ntemplate <> int legacy::k<int>(int) { int i(int); return 5; }\nint main() { return legacy::k(0) * 10 + legacy::k(0L); }\n'}
P['pb_std']={'m.cpp':'#include <vector>\n#include <algorithm>\n'+_b%(_T%'5','legacy::p(0)')}
_q='namespace legacy { template <class T> int q(T) { int i(int); return 6; } }\nint main() { return 0; }\n'; _o='namespace legacy { int other() { return 3; } }\n'
P['ps_stay']={'m.cpp':_q,'b.cpp':_o,'policy':'stay legacy::q\n'}
P['ps_defined']={'m.cpp':_q,'b.cpp':_o,'i.cpp':'namespace legacy { int i(int x) { return x; } }\n','policy':'stay legacy::q\n'}
P['ps_plain']={'m.cpp':_q.replace('template <class T> int q(T)','int q(int)'),'b.cpp':_o,'policy':'stay legacy::q\n'}
P['ps_none']={'m.cpp':_q.replace('int i(int); ',''),'b.cpp':_o,'policy':'stay legacy::q\n'}
P['tu_two']={'h.h':'namespace legacy { template<class T> struct H{ static int v(){return 1;} }; }\n','m.cpp':'#include "h.h"\nnamespace legacy { template<> struct H<int>{ static int v(){return 2;} }; }\nint g(); int main(){return legacy::H<int>::v()*10+g();}\n','b.cpp':'#include "h.h"\nstruct Z{}; template<> struct legacy::H<Z>{ static int v(){return 3;} };\nint g(){return legacy::H<Z>::v();}\n'}
