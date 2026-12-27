"""a defaulted body of a local class that exists on one side only, reached through ... Both directions: pre_ (before the edit only), post_ (after it only)."""
R=('llvm::sys','llvm::msys'); P={}
H='''namespace llvm::msys { struct E { }; struct B { }; template<class T> char f(const T&, ...); }
namespace llvm::sys { int f(const msys::E&, int); inline int other() { return 1; } }
struct M { int v; constexpr M() : v(7) { } constexpr M(int x) : v(x) { } constexpr M(const M& o) : v(o.v) { } constexpr M(M&& o) : v(o.v) { o.v = 50; } constexpr M& operator=(const M& o) { v = o.v; return *this; } constexpr M& operator=(M&& o) { v = o.v; o.v = 50; return *this; } };
using E = llvm::msys::E;
template<class T, bool Y = (COND)> struct S { static constexpr bool ok = false; static constexpr int go() { return 50; } };
template<class T> struct S<T, true> { static constexpr bool ok = true; static constexpr int go() { struct L { M m; constexpr L() = default; }; L l; return l.m.v; } };
'''
MV='struct C { int v; C(int x) : v(x) { } C(const C& o) : v(50) { } C(C&& o) noexcept : v(o.v) { } C& operator=(const C&) { v = 50; return *this; } C& operator=(C&& o) noexcept { v = o.v; return *this; } };\n'
M='int main() { return g(); }\n'
C='sizeof(f(T{}, 0)) %s 1'
U={
# (a) std templates
'std_vector':'#include <vector>\n'+MV+'template<class T> int h() { struct L { C m; L(int x) : m(x) { } L(L&& o) noexcept(S<T>::ok) : m(static_cast<C&&>(o.m)) { } L(const L&) = default; }; std::vector<L> v; v.reserve(1); v.emplace_back(7); v.emplace_back(7); return v[0].m.v; }\nint g() { return h<E>(); }\n',
'std_vector_plain':'#include <vector>\n'+MV+'int g() { struct L { C m; L(int x) : m(x) { } L(L&& o) noexcept(S<E>::ok) : m(static_cast<C&&>(o.m)) { } L(const L&) = default; }; std::vector<L> v; v.reserve(1); v.emplace_back(7); v.emplace_back(7); return v[0].m.v; }\n',
'std_unique':'#include <memory>\ntemplate<bool> struct en { }; template<> struct en<true> { using t = int; };\ntemplate<class T, class X> struct Box { int v; template<class Q = T, typename en<S<Q>::ok>::t = 0> Box(const X& x) : v(0) { X c(x); v = c.m.v; } template<class Q = T, typename en<!S<Q>::ok>::t = 0> Box(const X&) : v(50) { } };\nint g() { struct L { M m; L() { } L(const L&) = default; }; L l; return std::make_unique<Box<E, L>>(l)->v; }\n',
'std_optional':'#include <optional>\ntemplate<bool> struct en { }; template<> struct en<true> { using t = int; };\ntemplate<class T, class X> struct Box { int v; template<class Q = T, typename en<S<Q>::ok>::t = 0> Box(const X& x) : v(0) { X c(x); v = c.m.v; } template<class Q = T, typename en<!S<Q>::ok>::t = 0> Box(const X&) : v(50) { } };\nint g() { struct L { M m; L() { } L(const L&) = default; }; L l; std::optional<Box<E, L>> o; o.emplace(l); return o->v; }\n',
# (b) a virtual call
'virtual':'struct Base { virtual int go() { return 1; } virtual ~Base() { } };\ntemplate<class T, bool Y = S<T>::ok> struct V : Base { int go() override { return 50; } };\ntemplate<class T> struct V<T, true> : Base { int go() override { struct L { M m; L() = default; }; L l; return l.m.v; } };\ntemplate<class T> Base& mk() { static V<T> v; return v; }\nint g() { return mk<E>().go(); }\n',
'virtual_global':'struct Base { virtual int go() { return 1; } virtual ~Base() { } };\ntemplate<class T, bool Y = S<T>::ok> struct V : Base { int go() override { return 50; } };\ntemplate<class T> struct V<T, true> : Base { int go() override { struct L { M m; L() = default; }; L l; return l.m.v; } };\ntemplate<class T> struct Hold { static V<T> v; }; template<class T> V<T> Hold<T>::v;\nBase* p = &Hold<E>::v;\nint g() { return p->go(); }\n',
'virtual_member':'struct Base { virtual int go() { return 1; } virtual ~Base() { } };\ntemplate<class T> struct V : Base { int go() override { return S<T>::go(); } };\ntemplate<class T> Base& mk() { static V<T> v; return v; }\nint g() { return mk<E>().go(); }\n',
# (c) an implicit conversion in a caller whose text does not change
'convert':'template<bool> struct en { }; template<> struct en<true> { using t = int; };\nstruct Box { int v; template<class X, class Q = typename X::Q, typename en<S<Q>::ok>::t = 0> Box(const X& x) : v(0) { X c(x); v = c.m.v; } template<class X, class Q = typename X::Q, typename en<!S<Q>::ok>::t = 0> Box(const X&) : v(50) { } };\nint take(Box b) { return b.v; }\nint g() { struct L { using Q = E; M m; L() { } L(const L&) = default; }; L l; return take(l); }\n',
'convert_op':'template<class T, class X, bool Y = S<T>::ok> struct Src { X x; operator int() const { return 50; } };\ntemplate<class T, class X> struct Src<T, X, true> { X x; operator int() const { X c(x); return c.m.v; } };\nint take(int v) { return v; }\nint g() { struct L { M m; L() { } L(const L&) = default; }; Src<E, L> s; return take(s); }\n',
# (d) a constant expression
'bound':'int g() { int a[S<E>::go()] = { }; return sizeof(a) / sizeof(int); }\n',
'bound_tmpl':'template<class T> int h() { int a[S<T>::go()] = { }; return sizeof(a) / sizeof(int); }\nint g() { return h<E>(); }\n',
'if_constexpr':'int g() { if constexpr (S<E>::go() == 7) return 7; else return 50; }\n',
'if_constexpr_tmpl':'template<class T> int h() { if constexpr (S<T>::go() == 7) return 7; else return 50; }\nint g() { return h<E>(); }\n',
'case':'int g() { switch (7) { case S<E>::go(): return 7; default: return 50; } }\n',
'case_tmpl':'template<class T> int h() { switch (7) { case S<T>::go(): return 7; default: return 50; } }\nint g() { return h<E>(); }\n',
'assert':'template<class T, int N = S<T>::go()> struct K { static_assert(N == 7 || N == 50); static constexpr int n = N; };\nint g() { return K<E>::n; }\n',
'variable':'template<class T> constexpr int n = S<T>::go();\nint g() { return n<E>; }\n',
'enum':'template<class T> struct K { enum { N = S<T>::go() }; };\nint g() { return K<E>::N; }\n',
'bitfield':'template<class T> struct K { int a : S<T>::ok ? 7 : 3; };\nint g() { K<E> k{}; k.a = 5; return S<E>::go() + 0 * k.a; }\n',
}
SW='''#include <optional>
#include <utility>
#include <algorithm>
#include <vector>
#include <type_traits>
namespace llvm::msys { struct B { }; }
%s
namespace llvm::sys { template<class T> requires std::is_base_of_v<msys::B, T> void swap(T& a, T& b) { } inline int other() { return 1; } }
struct M { int v; M(int x) : v(x) { } M(const M&) = default; M(M&& o) : v(o.v) { } M& operator=(M&& o) { v = o.v; return *this; } };
'''
L='struct L : llvm::msys::B { M m; L(int x) : m(x) { } L(L&&) = default; L& operator=(L&&) = default; };'
for n,b in (('optional','std::optional<L> a(L(50)), b(L(7)); a.swap(b); return a->m.v;'),('pair','std::pair<L, int> a(L(50), 1), b(L(7), 2); a.swap(b); return a.first.m.v;'),('reverse','L a[2] = { L(50), L(7) }; std::reverse(a, a + 2); return a[0].m.v;'),('iter','L a(50), b(7); std::iter_swap(&a, &b); return a.m.v;'),('tuple','L a[1] = { L(50) }, b[1] = { L(7) }; std::swap(a, b); return a[0].m.v;')):
    P['swap_'+n]=(R,{'m.cpp':SW%''+'int g() { %s %s }\n'%(L,b)+M,'STD':'c++20'})
for n,t in U.items():
    inc=''.join(l+'\n' for l in t.splitlines() if l.startswith('#')); t=''.join(l+'\n' for l in t.splitlines() if not l.startswith('#'))
    for side,c in (('pre',C%'=='),('post',C%'!=')): P[f'{side}_{n}']=(R,{'m.cpp':inc+H.replace('COND',c)+t+M,'STD':'c++17'})
