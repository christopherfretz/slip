# Generates the Q2 (N3) probes: site-9 lookups written qualified.
import os, sys
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
PRE = """namespace lib { struct X {}; }
namespace NA { namespace NB {
template <class T> char make(T);
#ifndef B
int make(lib::X);
#endif
} }
template <class T> char make(T);
#ifndef B
int make(lib::X);
#endif
lib::X x;
"""
PROOF = """#ifdef PROOF
#ifdef B
static_assert(sizeof(Q make(x)) == 1);
#else
static_assert(sizeof(Q make(x)) == 4);
#endif
#endif
"""
cases = {
 "ei_noexcept": "template <class T> void g1(T) noexcept(true) {}\ntemplate void g1<int>(int) noexcept(sizeof(Q make(x)) >= 1);\ntemplate <class T> struct G6 { void f() noexcept(true) {} };\ntemplate void G6<int>::f() noexcept(sizeof(Q make(x)) >= 1);\n",
 "friend_noexcept": "template <class T> void ftn(T) noexcept(true) {}\nstruct FN { friend void ftn<int>(int) noexcept(sizeof(Q make(x)) >= 1); };\n",
 "qual_friend_noexcept": "namespace F2 { template <class T> void ftn(T) noexcept(true) {} }\nstruct FN { friend void F2::ftn<int>(int) noexcept(sizeof(Q make(x)) >= 1); };\n",
 "qual_friend_targ": "namespace F2 { template <int N> int ftn() { return N; } }\nstruct FN { friend int F2::ftn<sizeof(Q make(x))>(); };\n",
 "declqual": "template <int N> struct QS { static const int s; };\ntemplate <int N> const int QS<N>::s = 1;\ntemplate <> const int QS<sizeof(Q make(x))>::s = 5;\n",
 "bitint": "_BitInt(sizeof(Q make(x)) * 8) bi = 0;\ntemplate <class T> _BitInt(sizeof(Q make(x)) * 8) bt(T) { return 0; }\n",
 "placeholder": "template <class T, class U> concept C = sizeof(U) >= 1;\nC<decltype(Q make(x))> auto v = 1;\nC<decltype(Q make(x))> auto g() { return 1; }\n",
 "ei_templateid": "template <int N> int ft() { return N; }\ntemplate int ft<sizeof(Q make(x))>();\ntemplate <int N> struct R { int f() { return N; } };\ntemplate struct R<sizeof(Q make(x))>;\n",
 "dtor": "template <class T> struct Wr { T m; };\nWr<int> wv;\nvoid dtor() { wv.~Wr<decltype(Q make(x))>(); }\n",
 "qual_dtor": "namespace W { template <class T> struct Wr { T m; }; }\nW::Wr<int> wv;\nvoid dtor() { wv.W::Wr<int>::~Wr<decltype(Q make(x))>(); }\n",
 "qual_dtor2": "namespace W { template <int N> struct Wr { int m; }; }\nW::Wr<4> wv;\nvoid dtor() { wv.W::Wr<sizeof(Q make(x))>::~Wr(); }\n",
 "vector": "typedef int v4 __attribute__((vector_size(sizeof(Q make(x)) * 4)));\nv4 gv;\n",
 "conv_op": "template <int N> struct A1 { int v = N; };\nstruct S { template <int N> operator A1<N>() const { return {}; } };\nint cv() { S s; return s.operator A1<sizeof(Q make(x))>().v; }\n",
 "qual_conv_op": "template <int N> struct A1 { int v = N; };\nstruct S { template <int N> operator A1<N>() const { return {}; } };\nint cv() { S s; return s.S::operator A1<sizeof(Q make(x))>().v; }\n",
 "using_decl": "template <int N> struct Bs { int m(int) { return N; } };\nstruct D : Bs<1>, Bs<4> { using Bs<sizeof(Q make(x))>::m; };\nint ud() { return D().m(0); }\n",
 "dep_template": "template <int N> struct Y { int v = N; };\nstruct T1 { template <int N> using X = Y<N>; };\ntemplate <class T> int dt() { return typename T::template X<sizeof(Q make(x))>().v; }\nint udt = dt<T1>();\n",
 "dep_template_decl": "template <int N> struct Y { int v = N; };\nstruct T1 { template <int N> using X = Y<N>; };\ntemplate <class T> struct DT { typename T::template X<sizeof(Q make(x))> m; };\nDT<T1> dtv;\n",
}
for q, qn in (("NA::NB::", "nested"), ("::", "global")):
    for name, body in cases.items():
        src = PRE + body.replace("Q ", q) + PROOF.replace("Q ", q)
        open(os.path.join(out, f"{name}_{qn}.cpp"), "w").write(src)
