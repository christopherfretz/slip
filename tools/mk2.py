#!/usr/bin/env python3
"""mk2.py: second batch: the constant-folded-width class (BitInt, vector, address space) and Q2's TU-wide gate."""
import os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "probes2")
UQ = "__typeof_unqual__(_Atomic int)"
ISQ = f"__is_same({UQ}, int)"
P = {}
def probe(name, body, expect, pa="", pb=""):
    P[name] = (body, expect, pa, pb)
probe("zz_e01_addrspace_number",
      f"#ifdef B\n__attribute__((address_space(1 + {ISQ}))) int *p;\n#else\n__attribute__((address_space(1))) int *p;\n#endif\n",
      "changed p", "static_assert(!__is_same(decltype(p), __attribute__((address_space(2))) int *));", "static_assert(__is_same(decltype(p), __attribute__((address_space(2))) int *));")
probe("zz_e02_bitint_return",
      f"#ifdef B\n_BitInt(8 + {ISQ}) f();\n#else\n_BitInt(8) f();\n#endif\n",
      "changed f", "static_assert(__is_same(decltype(f()), _BitInt(8)));", "static_assert(__is_same(decltype(f()), _BitInt(9)));")
probe("zz_e03_bitint_member",
      f"struct S {{\n#ifdef B\n  _BitInt(8 + {ISQ}) m;\n#else\n  _BitInt(8) m;\n#endif\n}};\n",
      "changed S", "static_assert(sizeof(S) == 1);", "static_assert(sizeof(S) == 2);")
probe("zz_e04_bitint_in_template_pattern",
      f"template <class T> struct P {{\n#ifdef B\n  _BitInt(8 + {ISQ}) m;\n#else\n  _BitInt(8) m;\n#endif\n}};\n",
      "changed P")
probe("zz_e05_bitint_cast_in_body",
      f"int f() {{\n#ifdef B\n  return sizeof((_BitInt(8 + {ISQ}))0);\n#else\n  return sizeof((_BitInt(8))0);\n#endif\n}}\n",
      "changed f")
probe("zz_e06_vector_var_attr",
      f"#ifdef B\nint vv __attribute__((vector_size({ISQ} ? 16 : 8)));\n#else\nint vv __attribute__((vector_size(8)));\n#endif\n",
      "changed vv", "static_assert(sizeof(vv) == 8);", "static_assert(sizeof(vv) == 16);")
probe("zz_e07_bitint_via_macro_and_typedef_use",
      f"#define W (8 + {ISQ})\n#ifdef B\nint g(_BitInt(W));\n#else\nint g(_BitInt(8));\n#endif\n",
      "changed g", "static_assert(__is_same(decltype(g), int(_BitInt(8))));", "static_assert(__is_same(decltype(g), int(_BitInt(9))));")
probe("zz_e08_bitint_unsigned_static_assert_free",
      f"#ifdef B\nunsigned _BitInt(8 + {ISQ}) u = 0;\n#else\nunsigned _BitInt(8) u = 0;\n#endif\n",
      "changed u")
# Q2: is the refusal TU-wide only when both kinds are present?
SPEC = "template <class T> struct X { int m; };\ntemplate <> struct X<int> { int n; };\nint marker =\n#ifdef B\n 1;\n#else\n 0;\n#endif\n"
probe("zz_q2a_only_atomic", "_Atomic int g;\n" + SPEC, "changed marker")
probe("zz_q2b_only_dep_typeof_unqual", "template <class T> using UQT = __typeof_unqual__(T);\n" + SPEC, "changed marker")
probe("zz_q2c_both", "_Atomic int g;\ntemplate <class T> using UQT = __typeof_unqual__(T);\n" + SPEC, "changed marker")
probe("zz_q2d_cv_typeof_and_atomic", "_Atomic int g;\nusing CI = __typeof_unqual__(const int);\n" + SPEC, "changed marker")
probe("zz_q2e_libcxx_like_atomic_and_dep_typeof",
      "template <class T> struct AtomicBase { _Atomic(T) v; };\nAtomicBase<int> ab;\ntemplate <class T> using UQT = __typeof_unqual__(T);\n" + SPEC, "changed marker")
probe("zz_q2f_libcxx_like_atomic_only",
      "template <class T> struct AtomicBase { _Atomic(T) v; };\nAtomicBase<int> ab;\n" + SPEC, "changed marker")
probe("zz_q2g_real_atomic_header", "#include <atomic>\nstd::atomic<int> ai;\n" + SPEC, "changed marker")
probe("zz_q2h_real_atomic_header_and_dep_typeof", "#include <atomic>\nstd::atomic<int> ai;\ntemplate <class T> using UQT = __typeof_unqual__(T);\n" + SPEC, "changed marker")
for n, (body, expect, pa, pb) in P.items():
    d = os.path.join(OUT, n); os.makedirs(d, exist_ok=True)
    proof = f"#ifdef PROOF\n#ifdef B\n{pb}\n#else\n{pa}\n#endif\n#endif\n" if (pa or pb) else ""
    open(os.path.join(d, "t.cpp"), "w").write('#include "side.h"\n' + body + proof)
    open(os.path.join(d, "expect.txt"), "w").write(expect + "\n")
print(len(P))
