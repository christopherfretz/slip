"""per cause: the wrong program (the marked function's meaning changes, 7 -> 50) and <name>.r, its right twin (the same marker, `7`, beside the same movers)"""
import o620
from o611 import R,M
from o614 import H as H0
H=o620.H; S=o620.S; D=o620.D; U=dict(o620.U); ID=o620.ID; P={}
U.update({
'deferred_copy':'struct M7 { M7() { } M7(const M7&) { } ~M7() { } };\nint g() { struct L { M7 m; ~L() = default; L() = default; }; return __is_nothrow_destructible(L) ? @ : 0; }\n',
'elaborated_enum':'int g() { enum Q : int; Q* p = nullptr; return p ? 1 : @; }\n',
'elaborated_param':'int g() { auto f = [](struct Q*) { return @; }; return f(nullptr); }\n',
'elaborated_ret':'struct Q* mk();\nint g() { return sizeof(mk()) == 8 ? @ : 1; }\n',
'elaborated_sig':'int g(struct Q* p = nullptr) { return p ? 1 : @; }\n',
'vla_sizeof':'int h(int n) { int a[n]; return sizeof(a) == 12 ? @ : 0; }\nint g() { return h(3); }\n',
'vla_bound':'int g() { int n = @; char a[n]; return sizeof(a); }\n',
'vla_bound_only':'int one() { return 1; }\nint g() { char a[one() * @]; return sizeof(a); }\n',
'vla_elem_only':'template<int N> struct EE { char c[N]; };\nint g() { int n = 1; EE<@> a[n]; return sizeof(a); }\n',
'vla_param':'int h(int n, int (*p)[n]) { return sizeof(*p) == 12 ? @ : 0; }\nint g() { int a[3]; return h(3, (int(*)[3])a); }\n',
'closure_nsdmi':'struct K { int x = [] { return @; }(); };\nint g() { return K{}.x; }\n',
'closure_bitwidth':'struct K { int a : [] { return @; }(); };\nint g() { K k{}; k.a = 5; return k.a == 5 ? 7 : 50; }\n',
'dtor_name':'struct X { int a; };\ntemplate<class T> int h(T* p) { p->~T(); return @; }\nint g() { static X x; return h(&x); }\n',
'friend_name':'template<class T> struct K { template<class U> friend int fr(U); friend int fr<>(T); static int go() { return @; } };\nint g() { return K<int>::go(); }\n',
'float_round':'#pragma STDC FENV_ROUND FE_UPWARD\nint g() { return @; }\n',
'new_ctad':'template<class T> struct V { T t; V(T x) : t(x) { } };\ntemplate<class T> int h(T x) { auto* p = new V(x); return p->t * @; }\nint g() { return h(1); }\n',
'visibility':'namespace w __attribute__((visibility("hidden"))) { int z(); }\nnamespace w { int z() { return @; } }\nint g() { return w::z(); }\n',
'two_static':'static int z() { return @; }\nint g() { return z(); }\n',
'typedef_bound':'typedef int A8 __attribute__((aligned(8)));\nstruct Q { char c; A8 a; };\nint g() { return sizeof(Q) == 16 ? @ : 0; }\n',
'vector_size':'typedef int V4 __attribute__((vector_size(16)));\nint g() { V4 v = {1, 1, 1, 1}; return v[0] * @; }\n',
'stmt_expr':'int g() { int k = ({ struct L { static int m() { return 1; } }; L::m(); }); return k * @; }\n',
'local_in_decltype_t':'template<class T> int h(T) { struct L { T t; }; decltype(L{}) x{1}; return x.t * %; }\nint g() { return h(1); }\n',
'lambda_default_targ':'template<class T, class F = decltype([](T) { return 1; })> int h(T t) { return F{}(t) * @; }\nint g() { return h(1); }\n',
'lambda_requires':'template<class T> requires ([](T) { return true; }(T())) int h(T) { return @; }\nint g() { return h(1); }\n',
})
for n,u in U.items():
    P[n]=(R,{'a.cpp':H+u.replace('@',S).replace('%',D)+M}); P[n+'.r']=(R,{'a.cpp':H+u.replace('@','7').replace('%','7')+M})
V={
'spec_attr':'template<class T> [[nodiscard]] int h(T) { return 0; }\ntemplate<> int h<int>(int) { return @; }\nint g() { return h(1); }\n',
'spec_attr_inline':'template<class T> __attribute__((always_inline)) inline int h(T) { return 0; }\ntemplate<> inline int h<int>(int) { return @; }\nint g() { return h(1); }\n',
'spec_attr_member':'struct K { template<class T> [[nodiscard]] static int h(T) { return 0; } };\ntemplate<> int K::h<int>(int) { return @; }\nint g() { return K::h(1); }\n',
'spec_attr_none':'template<class T> int h(T) { return 0; }\ntemplate<> int h<int>(int) { return @; }\nint g() { return h(1); }\n',
'using_enum_simple':'enum class K { a = 1 };\ntemplate<class T> int h(T) { using enum K; return int(a) * %; }\nint g() { return h(1); }\n',
'using_enum_pattern':'enum class K { a = 1 };\ntemplate<class T> int h(T) { using enum K; return int(a) * @; }\nint g() { return h(1); }\n',
'using_enum_class':'enum class K { a = 1 };\ntemplate<class T> struct C { using enum K; static int go() { return int(a) * @; } };\nint g() { return C<int>::go(); }\n',
'using_enum_lambda':'enum class K { a = 1 };\nint g() { return [](auto) { using enum K; return int(a) * @; }(1); }\n',
'control_pattern':'template<class T> int h(T) { return @; }\nint g() { return h(1); }\n',
'pseudo_dtor_lambda':'int g() { int x = 0; return [](auto* p) { using I = int; p->I::~I(); return @; }(&x); }\n',
'spec_args_class':'template<class T> struct K { template<int> struct In { static int go() { return 0; } }; template<> struct In<int(sizeof(T))> { static int go() { return @; } }; };\nint g() { return K<int>::template In<4>::go(); }\n',
'elaborated_var':'int g() { struct Q* p = nullptr; int r = @; return p ? 1 : r; }\n',
'elaborated_enum_class':'int g() { extern struct Q x; return @; }\n',
'cl_static':'const int* v = (const int[]){ @ };\nint g() { static const int* w = (const int[]){ 1 }; return v[0] * w[0]; }\n',
'cl_local':'int g() { int* w = (int[]){ @, 1 }; return w[0]; }\n',
'local_dtor_used_t':'struct M7 { ~M7() { } };\ntemplate<class T> int h(T) { struct L { M7 m; ~L() = default; }; L l; return %; }\nint g() { return h(1); }\n',
}
for n,u in V.items():
    P[n]=(R,{'a.cpp':H+u.replace('@',S).replace('%',D)+M}); P[n+'.r']=(R,{'a.cpp':H+u.replace('@','7').replace('%','7')+M})
