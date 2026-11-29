#!/usr/bin/env python3
"""mk.py: writes the d-series probes into ../probes/<name>/{t.cpp,expect.txt}.
Each t.cpp holds a `#ifdef PROOF` block of static_asserts giving clang's meaning on each side."""
import os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "probes")
UQ = "__typeof_unqual__(_Atomic int)"
ISQ = f"__is_same({UQ}, int)"
P = {}
def probe(name, body, expect, proof_a, proof_b):
    P[name] = (body, expect, proof_a, proof_b)

# --- value-hidden K1 at positions with no specialisation in the TU ---
probe("zz_d01_bitint_width_nondep",
      f"#ifdef B\n_BitInt(8 + {ISQ}) v;\n#else\n_BitInt(8) v;\n#endif\n",
      "changed v", "static_assert(__is_same(decltype(v), _BitInt(8)));", "static_assert(__is_same(decltype(v), _BitInt(9)));")
probe("zz_d01b_bitint_width_param",
      f"#ifdef B\nint f(_BitInt(8 + {ISQ}) x);\n#else\nint f(_BitInt(8) x);\n#endif\n",
      "changed f", "static_assert(__is_same(decltype(f), int(_BitInt(8))));", "static_assert(__is_same(decltype(f), int(_BitInt(9))));")
probe("zz_d01c_bitint_width_body",
      f"int f() {{\n#ifdef B\n  _BitInt(8 + {ISQ}) x = 0;\n#else\n  _BitInt(8) x = 0;\n#endif\n  return sizeof(x);\n}}\n",
      "changed f", "constexpr int g() { _BitInt(8) x = 0; return sizeof(x); } static_assert(g() == 1);", "constexpr int g() { _BitInt(9) x = 0; return sizeof(x); } static_assert(g() == 2);")
probe("zz_d02_vector_size",
      f"#ifdef B\ntypedef int V __attribute__((vector_size({ISQ} ? 16 : 8)));\n#else\ntypedef int V __attribute__((vector_size(8)));\n#endif\n",
      "changed V", "static_assert(sizeof(V) == 8);", "static_assert(sizeof(V) == 16);")
probe("zz_d02b_ext_vector",
      f"#ifdef B\ntypedef int V __attribute__((ext_vector_type({ISQ} ? 4 : 2)));\n#else\ntypedef int V __attribute__((ext_vector_type(2)));\n#endif\n",
      "changed V", "static_assert(sizeof(V) == 8);", "static_assert(sizeof(V) == 16);")
probe("zz_d03_alignas_expr_struct",
      f"#ifdef B\nstruct alignas({ISQ} ? 16 : 4) SA {{ int a; }};\n#else\nstruct alignas(4) SA {{ int a; }};\n#endif\n",
      "changed SA", "static_assert(alignof(SA) == 4);", "static_assert(alignof(SA) == 16);")
probe("zz_d03b_alignas_expr_var",
      f"#ifdef B\nalignas({ISQ} ? 16 : 4) int x;\n#else\nalignas(4) int x;\n#endif\n",
      "changed x", "", "")
probe("zz_d03c_aligned_attr_typedef",
      f"#ifdef B\ntypedef int AI __attribute__((aligned({ISQ} ? 16 : 4)));\n#else\ntypedef int AI __attribute__((aligned(4)));\n#endif\n",
      "changed AI", "static_assert(alignof(AI) == 4);", "static_assert(alignof(AI) == 16);")
probe("zz_d03d_alignas_member",
      f"struct S {{\n#ifdef B\n  alignas({ISQ} ? 16 : 4) int m;\n#else\n  alignas(4) int m;\n#endif\n}};\n",
      "changed S", "static_assert(alignof(S) == 4);", "static_assert(alignof(S) == 16);")
probe("zz_d04_array_bound_nondep",
      f"#ifdef B\nint a[1 + {ISQ}];\n#else\nint a[1];\n#endif\n",
      "changed a", "static_assert(sizeof(a) == 4);", "static_assert(sizeof(a) == 8);")
probe("zz_d05_enumerator",
      f"#ifdef B\nenum E {{ e = {ISQ} }};\n#else\nenum E {{ e = 0 }};\n#endif\n",
      "changed E", "static_assert(e == 0);", "static_assert(e == 1);")
probe("zz_d06_if_constexpr",
      f"int f() {{\n#ifdef B\n  if constexpr ({ISQ}) return 1; else return 0;\n#else\n  if constexpr (false) return 1; else return 0;\n#endif\n}}\n",
      "changed f", "", "")
probe("zz_d07_default_fn_arg",
      f"#ifdef B\nint f(int x = {ISQ});\n#else\nint f(int x = false);\n#endif\n",
      "changed f", "", "")
probe("zz_d08_noexcept_of_expr",
      f"int h(int) noexcept;\ntemplate <class T> int h(T);\n#ifdef B\nvoid f() noexcept(noexcept(h(static_cast<{UQ}>(0))));\n#else\nvoid f() noexcept(noexcept(h(static_cast<_Atomic int>(0))));\n#endif\n",
      "changed f", "static_assert(!noexcept(f()));", "static_assert(noexcept(f()));")
probe("zz_d08b_noexcept_value_bitint",
      f"int h(int) noexcept;\ntemplate <class T> int h(T);\n#ifdef B\n_BitInt(8 + noexcept(h(static_cast<{UQ}>(0)))) v;\n#else\n_BitInt(8 + noexcept(h(static_cast<_Atomic int>(0)))) v;\n#endif\n",
      "changed v", "static_assert(__is_same(decltype(v), _BitInt(8)));", "static_assert(__is_same(decltype(v), _BitInt(9)));")
probe("zz_d09_lambda_param",
      f"#ifdef B\nauto l = []({UQ} x) {{}};\n#else\nauto l = [](_Atomic int x) {{}};\n#endif\n",
      "changed l", "static_assert(__is_same(decltype(&decltype(l)::operator()), void (decltype(l)::*)(_Atomic int) const));",
      "static_assert(__is_same(decltype(&decltype(l)::operator()), void (decltype(l)::*)(int) const));")
probe("zz_d09b_lambda_param_in_fn",
      f"int f() {{\n#ifdef B\n  auto l = []({UQ} x) {{ return sizeof(x); }};\n#else\n  auto l = [](_Atomic int x) {{ return sizeof(x); }};\n#endif\n  return l(0);\n}}\n",
      "changed f", "", "")
probe("zz_d09c_lambda_param_bitint",
      f"#ifdef B\nauto l = [](_BitInt(8 + {ISQ}) x) {{}};\n#else\nauto l = [](_BitInt(8) x) {{}};\n#endif\n",
      "changed l", "", "")
probe("zz_d10_fn_type_param",
      f"#ifdef B\nvoid (*fp)(const {UQ});\n#else\nvoid (*fp)(_Atomic int);\n#endif\n",
      "changed fp", "static_assert(__is_same(decltype(fp), void (*)(_Atomic int)));", "static_assert(__is_same(decltype(fp), void (*)(int)));")
probe("zz_d10b_fn_type_param_value",
      f"#ifdef B\nvoid (*fp)(_BitInt(8 + {ISQ}));\n#else\nvoid (*fp)(_BitInt(8));\n#endif\n",
      "changed fp", "", "")
probe("zz_d11_concept_value_var",
      f"template <class T> concept C = __is_same(T, const int);\n#ifdef B\nconstexpr bool cb = C<const {UQ}>;\n#else\nconstexpr bool cb = C<const _Atomic int>;\n#endif\n",
      "changed cb", "static_assert(!cb);", "static_assert(cb);")
probe("zz_d11b_concept_requires_fn",
      f"template <class T> concept C = __is_same(T, const int);\n#ifdef B\ntemplate <class T> requires C<const {UQ}> int f(T) {{ return 1; }}\n#else\ntemplate <class T> requires C<const _Atomic int> int f(T) {{ return 1; }}\n#endif\n",
      "changed f", "", "")
probe("zz_d12_alias_template_drops",
      f"template <class T> using Drop = int;\n#ifdef B\nconstexpr bool k = __is_same(Drop<const {UQ}>, int);\n#else\nconstexpr bool k = __is_same(Drop<const _Atomic int>, int);\n#endif\nint marker =\n#ifdef B\n 1;\n#else\n 0;\n#endif\n",
      "changed marker", "", "")
probe("zz_d12b_alias_template_drops_value",
      f"template <class T, int N> using DropT = _BitInt(N);\n#ifdef B\nDropT<const {UQ}, 8 + {ISQ}> v;\n#else\nDropT<const _Atomic int, 8> v;\n#endif\n",
      "changed v", "static_assert(__is_same(decltype(v), _BitInt(8)));", "static_assert(__is_same(decltype(v), _BitInt(9)));")
probe("zz_d13_deduction_guide_value",
      f"template <class T> struct G {{ G(int); }};\n#ifdef B\nG(int) -> G<_BitInt(8 + {ISQ})>;\n#else\nG(int) -> G<_BitInt(8)>;\n#endif\n",
      "changed G", "", "")
probe("zz_d13b_deduction_guide_used",
      f"template <class T> struct G {{ G(int); }};\n#ifdef B\nG(int) -> G<_BitInt(8 + {ISQ})>;\n#else\nG(int) -> G<_BitInt(8)>;\n#endif\nG g(0);\n",
      "changed g", "static_assert(__is_same(decltype(g), G<_BitInt(8)>));", "static_assert(__is_same(decltype(g), G<_BitInt(9)>));")
# --- specialisations: through traits, typedef chains, decltype ---
probe("zz_d20_spec_is_same_value",
      f"template <bool> struct X {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct X<{ISQ}> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct X<false> {{ static constexpr int v = 1; }};\n#endif\nint use = X<true>::v;\n",
      "changed use", "static_assert(X<true>::v == 0);", "static_assert(X<true>::v == 1);")
probe("zz_d21_spec_typedef_chain",
      f"using AI = _Atomic int;\nusing AI2 = AI;\ntemplate <class T> struct X {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct X<const __typeof_unqual__(AI2)> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct X<const AI2> {{ static constexpr int v = 1; }};\n#endif\nint use = X<const int>::v;\n",
      "changed use", "static_assert(X<const int>::v == 0);", "static_assert(X<const int>::v == 1);")
probe("zz_d22_spec_decltype",
      f"_Atomic int ai;\ntemplate <class T> struct X {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct X<const __typeof_unqual__(decltype(ai))> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct X<const decltype(ai)> {{ static constexpr int v = 1; }};\n#endif\nint use = X<const int>::v;\n",
      "changed use", "static_assert(X<const int>::v == 0);", "static_assert(X<const int>::v == 1);")
probe("zz_d23_var_tmpl_spec_value",
      f"template <bool> constexpr int vt = 0;\n#ifdef B\ntemplate <> constexpr int vt<{ISQ}> = 1;\n#else\ntemplate <> constexpr int vt<false> = 1;\n#endif\nint use = vt<true>;\n",
      "changed use", "static_assert(vt<true> == 0);", "static_assert(vt<true> == 1);")
probe("zz_d24_spec_bitint_arg",
      f"template <class T> struct X {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct X<_BitInt(8 + {ISQ})> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct X<_BitInt(8)> {{ static constexpr int v = 1; }};\n#endif\nint use = X<_BitInt(9)>::v;\n",
      "changed use", "static_assert(X<_BitInt(9)>::v == 0);", "static_assert(X<_BitInt(9)>::v == 1);")
probe("zz_d25_spec_is_same_std_like",
      f"template <class A, class B2> constexpr bool is_same_v = false;\ntemplate <class A> constexpr bool is_same_v<A, A> = true;\ntemplate <bool> struct X {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct X<is_same_v<const {UQ}, const int>> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct X<false> {{ static constexpr int v = 1; }};\n#endif\nint use = X<true>::v;\n",
      "changed use", "static_assert(X<true>::v == 0);", "static_assert(X<true>::v == 1);")
probe("zz_d26_spec_noexcept_value",
      f"int h(int) noexcept;\ntemplate <class T> int h(T);\ntemplate <bool> struct X {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct X<noexcept(h(static_cast<{UQ}>(0)))> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct X<false> {{ static constexpr int v = 1; }};\n#endif\nint use = X<true>::v;\n",
      "changed use", "static_assert(X<true>::v == 0);", "static_assert(X<true>::v == 1);")
probe("zz_d27_concept_id_in_spec",
      f"template <class T> concept C = __is_same(T, const int);\ntemplate <bool> struct X {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct X<C<const {UQ}>> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct X<false> {{ static constexpr int v = 1; }};\n#endif\nint use = X<true>::v;\n",
      "changed use", "static_assert(X<true>::v == 0);", "static_assert(X<true>::v == 1);")
probe("zz_d28_fn_type_param_spec",
      f"template <class F> struct FT {{ static constexpr int v = 0; }};\n#ifdef B\ntemplate <> struct FT<void(const {UQ})> {{ static constexpr int v = 1; }};\n#else\ntemplate <> struct FT<void(const _Atomic int)> {{ static constexpr int v = 1; }};\n#endif\nint use = FT<void(int)>::v;\n",
      "changed use", "static_assert(FT<void(int)>::v == 0);", "static_assert(FT<void(int)>::v == 1);")

for n, (body, expect, pa, pb) in P.items():
    d = os.path.join(OUT, n); os.makedirs(d, exist_ok=True)
    proof = ""
    if pa or pb:
        proof = f"#ifdef PROOF\n#ifdef B\n{pb}\n#else\n{pa}\n#endif\n#endif\n"
    open(os.path.join(d, "t.cpp"), "w").write('#include "side.h"\n' + body + proof)
    open(os.path.join(d, "expect.txt"), "w").write(expect + "\n")
print(len(P))
