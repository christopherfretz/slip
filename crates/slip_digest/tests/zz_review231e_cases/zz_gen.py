# Review 231e: new alias-CTAD (G1 class) probes. Writes <out>/<name>.raw.cpp (void_t) and
# <name>.cpp (VT spelling for -DPROOF). Bodies follow `#include "head.h"`.
import re, sys
out = sys.argv[1]
G3 = "template <class T> struct G3 { G3(T) {} };\n"
G3C = "template <class T> struct G3 { constexpr G3(T) {} T t; };\n"
GA3 = "template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n"
base = G3 + GA3
P = "#ifdef PROOF\n"
E = "#endif\n"
C = {}
def c(name, body, std="c++20"):
    assert name not in C, name
    C[name] = (std, body)

c("e01_rhs_default_typename", "template <class T, class D> struct G2 { G2(T) {} };\ntemplate <class T, class D = typename T::X> using GD = G2<T, D>;\nGD g{n::S{}};\n" + P + "static_assert(!__is_same(decltype(g), G2<n::S, Base::X>), \"binds Base::X\");\n" + E)
c("e02_rhs_default_void_t", "template <class T, class D> struct G2 { G2(T) {} };\ntemplate <class T, class D = void_t<typename T::X>> using GD = G2<T, D>;\nGD g{n::S{}};\n")
c("e03_var_template", base + "template <class U> inline auto vt = GA3{U{}};\nauto &r = vt<n::S>;\n")
c("e04_var_template_sizeof", base + "template <class U> constexpr int vs = sizeof(GA3{U{}});\nint u = vs<n::S>;\n")
c("e05_noexcept_tmpl", base + "template <class U> void f(U u) noexcept(noexcept(GA3{u})) {}\nvoid k() { f(n::S{}); }\n")
c("e06_noexcept_plain", base + "void f() noexcept(noexcept(GA3{n::S{}})) {}\n")
c("e07_noexcept_operator", base + "bool b = noexcept(GA3{n::S{}});\n")
c("e08_nttp_type_dependent", base + "template <class U> struct O { template <decltype(GA3{U{}}) *P> struct I {}; };\nO<n::S>::I<nullptr> i;\n")
c("e09_nttp_placeholder_var", G3C + GA3 + "template <GA3 V> constexpr int nv = 1;\nint u = nv<G3<n::S>{n::S{}}>;\n")
c("e10_lambda_param", base + "auto l = [](decltype(GA3{n::S{}}) *p) { return 0; };\nint u = l(nullptr);\n")
c("e11_lambda_param_tmpl", base + "template <class U> int f() { auto l = [](decltype(GA3{U{}}) *p = nullptr) { return 0; }; return l(); }\nint u = f<n::S>();\n")
c("e12_lambda_default_arg", base + "auto l = [](int k = sizeof(GA3{n::S{}})) { return k; };\nint u = l();\n")
c("e13_generic_lambda_param", base + "auto l = [](auto u, decltype(GA3{u}) *p = nullptr) { return 0; };\nint u = l(n::S{});\n")
c("e14_partial_through_alias", "template <class T, class = void> struct PS { static constexpr int v = 1; };\ntemplate <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 2; };\ntemplate <class T> using PA = PS<T>;\nint u = PA<n::S>::v;\n")
c("e15_partial_ctad", "template <class T, class = void> struct PG { PG(T) {} };\ntemplate <class T> struct PG<T, void_t<typename T::X>> { PG(T) {} int m; };\ntemplate <class T> using PGA = PG<T>;\nPGA g{n::S{}};\n")
c("e16_partial_by_alias_default", "template <class T, class D> struct PG { PG(T) {} };\ntemplate <class T> struct PG<T, void> { PG(T) {} int m; };\ntemplate <class T, class D = void_t<typename T::X>> using PGA = PG<T, D>;\nPGA g{n::S{}};\n")
c("e17_guide_explicit_added_b", base + "#ifdef B\ntemplate <class T> explicit(sizeof(void_t<typename T::X> *) > 0) G3(T) -> G3<T>;\n#endif\nGA3 g{n::S{}};\n")
c("e18_guide_requires_both", base + "template <class T> requires (sizeof(void_t<typename T::X> *) > 0) G3(T) -> G3<T>;\nGA3 g{n::S{}};\n")
c("e19_alias_requires_and_default", G3 + "template <class T, class = void_t<typename T::X>> requires (sizeof(void_t<typename T::X> *) > 0) using GA3 = G3<T>;\nGA3 g{n::S{}};\n")
c("e20_alias_of_member_alias", G3 + "struct H { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; };\ntemplate <class T> using GA4 = H::GA3<T>;\nGA4 g{n::S{}};\n")
c("e21_member_alias_outer_default", G3 + "template <class Q> struct H { template <class T, class = void_t<typename Q::X>> using GA3 = G3<T>; };\nH<n::S>::GA3 g{1};\n")
c("e22_member_alias_outer_requires", G3 + "template <class Q> struct H { template <class T> requires (sizeof(void_t<typename Q::X> *) > 0) using GA3 = G3<T>; };\nH<n::S>::GA3 g{1};\n")
c("e24_ctad_in_default_targ_dep", base + "template <class U, class V = decltype(GA3{U{}})> struct WD {};\nWD<n::S> wd;\n")
c("e25_ctad_in_requires", base + "template <class U> requires requires { GA3{U{}}; } void f(U) {}\nvoid k() { f(n::S{}); }\n")
c("e26_ctad_in_explicit", base + "struct W { template <class U> explicit(sizeof(GA3{U{}}) > 0) W(U) {} };\nW w{n::S{}};\n")
c("e27_ctad_in_return_type", base + "template <class U> auto f(U u) -> decltype(GA3{u}) { return GA3{u}; }\nauto r = f(n::S{});\n")
c("e28_ctad_member_type", base + "template <class U> struct M { decltype(GA3{U{}}) m{U{}}; };\nM<n::S> mm;\n")
c("e29_ctad_copy_init", base + "GA3 g = n::S{};\n")
c("e30_ctad_pack_requires", "template <class... T> struct GP { GP(T...) {} };\ntemplate <class... T> requires ((sizeof(void_t<typename T::X> *) > 0) && ...) using GPA = GP<T...>;\nGPA g{n::S{}, n::S{}};\n")
c("e31_if_constexpr", base + "template <class U> int f(U u) { if constexpr (sizeof(GA3{u}) > 0) return 1; return 0; }\nint u = f(n::S{});\n")
c("e32_friend", base + "template <class U> struct F { friend auto mk(F) { return GA3{U{}}; } };\nauto z = mk(F<n::S>{});\n")
c("e33_default_fn_arg", base + "template <class U> int f(U u, int k = sizeof(GA3{U{}})) { return k; }\nint u = f(n::S{});\n")
c("e34_nttp_type_class_default", base + "template <class U, decltype(GA3{U{}}) *P = nullptr> struct DN {};\nDN<n::S> x;\n")
c("e35_noexcept_member", base + "template <class U> struct W { int m() noexcept(sizeof(GA3{U{}}) > 0) { return 0; } };\nint u = W<n::S>{}.m();\n")
c("e36_noexcept_member_operator", base + "template <class U> struct O { void f() noexcept(sizeof(GA3{U{}}) > 0) {} };\nbool b = noexcept(O<n::S>{}.f());\n")
c("e37_ctad_alias_default_in_alias", G3 + "template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class U> using R = decltype(GA3{U{}});\nR<n::S> *rp = nullptr;\n")
c("e38_alias_rhs_dependent_template", "template <class T> struct Q { template <class V> struct G { G(V) {} }; };\ntemplate <class T, class = void_t<typename T::X>> using GQ = typename Q<T>::template G<T>;\nGQ g{n::S{}};\n")
c("e39_ctad_in_concept", base + "template <class U> concept CC = sizeof(GA3{U{}}) > 0;\nstatic_assert(CC<n::S>);\n")
c("e40_ctad_in_static_assert_tmpl", base + "template <class U> struct SA { static_assert(sizeof(GA3{U{}}) > 0); };\nSA<n::S> sa;\n")
c("e41_ctad_bitfield", base + "template <class U> struct BF { int b : sizeof(GA3{U{}}); };\nBF<n::S> bf;\n")
c("e42_ctad_enumerator", base + "template <class U> struct EN { enum E { e = sizeof(GA3{U{}}) }; };\nint u = EN<n::S>::e;\n")
c("e43_ctad_nsdmi", base + "template <class U> struct NI { int m = sizeof(GA3{U{}}); };\nNI<n::S> ni;\n")
c("e44_ctad_base_arg", base + "template <int> struct BB {};\ntemplate <class U> struct DB : BB<sizeof(GA3{U{}})> {};\nDB<n::S> db;\n")
c("e45_ctad_alignas", base + "template <class U> struct AL { alignas(sizeof(GA3{U{}})) char c; };\nAL<n::S> al;\n")
c("e46_ctad_class_requires", base + "template <class U> requires (sizeof(GA3{U{}}) > 0) struct RQ {};\nRQ<n::S> rq;\n")
c("e47_ctad_enum_underlying", base + "template <class U> struct EU { enum E : decltype(sizeof(GA3{U{}})) { e }; };\nint u = EU<n::S>::e;\n")
c("e48_ctad_conversion", base + "template <class U> struct CV { operator decltype(GA3{U{}}) *() { return nullptr; } };\nCV<n::S> cv;\n")
c("e49_ctad_var_tmpl_type", base + "template <class U> decltype(GA3{U{}}) *vp = nullptr;\nvoid *u = vp<n::S>;\n")
c("e50_ctad_ttp_head", base + "template <class U> struct Arg {};\ntemplate <class U, template <decltype(GA3{U{}}) *> class TT> struct TW {};\ntemplate <G3<n::S> *> struct Ar2 {};\nTW<n::S, Ar2> tw;\n")
c("e51_ctad_new_array", base + "template <class U> int *f(U) { return new int[sizeof(GA3{U{}})]; }\nint *u = f(n::S{});\n")
c("e52_ctad_case_label", base + "template <class U> int f(U, int x) { switch (x) { case sizeof(GA3{U{}}): return 1; } return 0; }\nint u = f(n::S{}, 1);\n")
c("e53_ctad_guide_param", base + "template <class T> struct W2 { W2(T, void *) {} };\ntemplate <class T> W2(T, decltype(GA3{T{}}) *) -> W2<T>;\nW2 w{n::S{}, nullptr};\n")
c("e54_ctad_member_tmpl_arg", base + "template <int> struct BB {};\ntemplate <class U> struct MT { BB<sizeof(GA3{U{}})> m; };\nMT<n::S> mt;\n")
c("e55_ctad_requires_trailing", base + "template <class U> struct RT { constexpr int m() requires (sizeof(GA3{U{}}) > 0) { return 1; } };\nint u = RT<n::S>{}.m();\n")
c("e56_ctad_fn_param_type", base + "template <class U> constexpr int f(U, decltype(GA3{U{}}) * = nullptr) { return 1; }\nint u = f(n::S{});\n")
c("e57_ctad_nttp_type_fn", base + "template <class U, decltype(GA3{U{}}) * = nullptr> constexpr int f(U) { return 1; }\nint u = f(n::S{});\n")
c("e58_ctad_partial_spec_arg", base + "template <class U, class = void> struct PW { static constexpr int v = 1; };\ntemplate <class U> struct PW<U, decltype((void)GA3{U{}})> { static constexpr int v = 2; };\nint u = PW<n::S>::v;\n")
c("e59_ctad_twice_one_side", base + "GA3 g1{n::S{}};\nGA3 g2{n::S{}};\n")
c("e60_ctad_macro_arg", base + "#define MKG(T, v) GA3 v{T{}};\nMKG(n::S, g)\n")
c("e61_ctad_in_macro_template", base + "#define MK2(v) template <class U> void v(U u) { GA3 g{u}; (void)g; }\nMK2(f)\ntemplate void f(n::S);\n")

def vt(s):
    return re.sub(r'void_t<(typename \w+::X)>', r'VT(\1)', s)
for name, (std, body) in C.items():
    open(f"{out}/{name}.raw.cpp", "w").write(f"// std: {std}\n#include \"head.h\"\n{body}")
    open(f"{out}/{name}.cpp", "w").write(f"// std: {std}\n#include \"head.h\"\n{vt(body)}")
print(len(C), "cases")
