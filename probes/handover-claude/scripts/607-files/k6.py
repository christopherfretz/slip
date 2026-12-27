"""kind 6, C++17: the constructor (assignment) of a member or base that a defaulted or implicit special member selects. The class M offers two constructor
templates whose conditions read `f(E)`, found by argument-dependent lookup: a::f (char) or b::f (int) decides."""
P={}
H='''namespace a { struct T { }; } namespace b { struct T { }; } namespace e { struct E : a::T, b::T { }; }
template<bool C> struct en { }; template<> struct en<true> { using t = int; };
struct M { int v; template<class U = e::E, typename en<sizeof(f(U{})) == 1>::t = 0> M() : v(7) { } template<class U = e::E, typename en<sizeof(f(U{})) != 1>::t = 0> M() : v(50) { } M(int x) : v(x) { }
 M(const M& o) = default; M& operator=(const M&) = default;
 template<class U, typename en<sizeof(f(e::E{}, (U*)0)) == 1>::t = 0> M(U& o) : v(7) { } template<class U, typename en<sizeof(f(e::E{}, (U*)0)) != 1>::t = 0> M(U& o) : v(50) { }
 template<class U, typename en<sizeof(f(e::E{}, (U*)0)) == 1>::t = 0> M& operator=(U& o) { v = 7; return *this; } template<class U, typename en<sizeof(f(e::E{}, (U*)0)) != 1>::t = 0> M& operator=(U& o) { v = 50; return *this; } };
'''
A='namespace a { char f(const e::E&); char f(const e::E&, void*); }\n'; B='namespace b { int f(const e::E&); int f(const e::E&, void*); }\n'
def k(n,u,std='c++17'): P[n]=(H,A,B,u+'\n',std)
def both(n,cls,use):
    k(n+'_ns','struct L { %s };\nint g() { %s }'%(cls,use)); k(n+'_local','int g() { struct L { %s }; %s }'%(cls,use))
    k(n+'_lambda','int g() { return [] { struct L { %s }; %s }(); }'%(cls,use))
    k(n+'_local_in_tmpl','template<class T> auto h() { struct L { %s T t; }; %s }\nint g() { return h<e::E>(); }'%(cls,use))
k('control_written','int g() { M m; return m.v; }')
k('control_written_ctor_local','int g() { struct L { M m; L() : m() { } }; return L{}.m.v; }')
k('control_empty_ctor_local','int g() { struct L { M m; L() { } }; return L{}.m.v; }')
k('control_empty_ctor_ns','struct L { M m; L() { } };\nint g() { return L{}.m.v; }')
both('ctor_expl','M m; L() = default;','L l; return l.m.v;')
both('ctor_expl_dead_base','M m; int z; L() = default; L(int) : m(9) { }','L l; return l.m.v;')
both('ctor_impl','M m;','L l; return l.m.v;')
both('agg_init','M m;','L l{}; return l.m.v;')
both('copy_expl','M m; L() : m(1) { } L(L&) = default;','L l; L c(l); return c.m.v;')
both('assign_expl','M m; L() : m(1) { } L& operator=(L&) = default;','L l, c; c = l; return c.m.v;')
k('ctor_outside_ns','struct L { M m; L(); };\ninline L::L() = default;\nint g() { L l; return l.m.v; }')
k('ctor_base_ns','struct L : M { L() = default; };\nint g() { L l; return l.v; }')
k('ctor_base_local','int g() { struct L : M { L() = default; }; L l; return l.v; }')
k('ctor_array_local','int g() { struct L { M m[2]; L() = default; }; L l; return l.m[1].v; }')
k('ctor_nested_local','int g() { struct L { M m; L() = default; }; struct K { L l; K() = default; }; K l; return l.l.m.v; }')
k('class_tmpl','template<class T> struct L { M m; T t; L() = default; };\nint g() { L<int> l; return l.m.v; }')
k('class_tmpl_impl','template<class T> struct L { M m; T t; };\nint g() { L<int> l; return l.m.v; }')
