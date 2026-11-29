#!/usr/bin/env python3
"""mk3.py: attributes that fold a constant, and Q3's declaration-order pair."""
import os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "probes3")
UQ = "__typeof_unqual__(_Atomic int)"
ISQ = f"__is_same({UQ}, int)"
P = {}
def probe(name, body, expect, pa="", pb="", head=""):
    P[name] = (body, expect, pa, pb, head)
probe("zz_e09_enable_if_attr",
      f"int f(long) {{ return 0; }}\n#ifdef B\nint f(int) __attribute__((enable_if({ISQ}, \"\"))) {{ return 1; }}\n#else\nint f(int) __attribute__((enable_if(false, \"\"))) {{ return 1; }}\n#endif\nint use() {{ return f(0); }}\n",
      "changed use", "constexpr int g(long) { return 0; } constexpr int g(int) __attribute__((enable_if(false, \"\"))) { return 1; } static_assert(g(0) == 0);",
      f"constexpr int g(long) {{ return 0; }} constexpr int g(int) __attribute__((enable_if({ISQ}, \"\"))) {{ return 1; }} static_assert(g(0) == 1);")
probe("zz_e10_matrix_type",
      f"#ifdef B\ntypedef int M __attribute__((matrix_type(1 + {ISQ}, 2)));\n#else\ntypedef int M __attribute__((matrix_type(1, 2)));\n#endif\n",
      "changed M", "static_assert(sizeof(M) == 8);", "static_assert(sizeof(M) == 16);", head="// args: -fenable-matrix\n")
probe("zz_e11_decltype_of_bitint_cast",
      f"#ifdef B\ndecltype((_BitInt(8 + {ISQ}))0) x;\n#else\ndecltype((_BitInt(8))0) x;\n#endif\n",
      "changed x", "static_assert(__is_same(decltype(x), _BitInt(8)));", "static_assert(__is_same(decltype(x), _BitInt(9)));")
# Q3: two TUs that differ only in declaration order (every unit should be equal; the indeterminate sets the same)
DECLS = [
 "using AI = _Atomic int;",
 "template <class T> struct X { int m; };",
 "template <> struct X<int> { int n; }; template <bool> struct XB { int m; };",
 "using T1 = X<int>;",
 "constexpr bool k1 = __is_same(__typeof_unqual__(AI), int);",
 "int f1(T1, int (&)[1 + __is_same(__typeof_unqual__(AI), int)]);",
 "int g1(XB<__is_same(__typeof_unqual__(AI), int)>);",
 "template <class T> using UQT = __typeof_unqual__(T);",
 "typedef UQT<const int> CI; typedef CI CI2; typedef CI2 CI3;",
 "int h1(CI3, CI2, CI);",
 "auto d1() -> decltype(XB<__is_same(CI3, int)>{});",
 "template <class T> struct Y { UQT<T> a; CI3 b; };",
 "Y<const int> y1;",
 "Y<AI> y2;",
]
ORDER_B = [0, 1, 2, 3, 7, 8, 11, 13, 12, 10, 9, 6, 5, 4]
body = "#ifdef B\n" + "\n".join(DECLS[i] for i in ORDER_B) + "\n#else\n" + "\n".join(DECLS) + "\n#endif\nint marker =\n#ifdef B\n 1;\n#else\n 0;\n#endif\n"
probe("zz_o9_decl_order_memo", body, "changed marker")
for n, (body, expect, pa, pb, head) in P.items():
    d = os.path.join(OUT, n); os.makedirs(d, exist_ok=True)
    proof = f"#ifdef PROOF\n#ifdef B\n{pb}\n#else\n{pa}\n#endif\n#endif\n" if (pa or pb) else ""
    open(os.path.join(d, "t.cpp"), "w").write('#include "side.h"\n' + head + body + proof)
    open(os.path.join(d, "expect.txt"), "w").write(expect + "\n")
print(len(P))
