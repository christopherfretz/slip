#!/usr/bin/env python3
"""mk4.py: K3 (dependent cv-only typeof_unqual) at positions Kiln does not keep (K4/K5): no _Atomic, so MF2's gate is off."""
import os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "probes4")
P = {}
def probe(name, body, expect, pa="", pb=""):
    P[name] = (body, expect, pa, pb)
probe("zz_k01_partial_declared_plain_defined_dep_typeof",
      "template <class T, class U> struct Pa { static constexpr int v = 0; };\ntemplate <class T> struct Pa<T, const T>;\n#ifdef B\ntemplate <class T> struct Pa<T, const __typeof_unqual__(T)> { static constexpr int v = 1; };\n#else\ntemplate <class T> struct Pa<T, const T> { static constexpr int v = 1; };\n#endif\nint use = Pa<volatile int, const int>::v;\n",
      "changed use", "static_assert(Pa<volatile int, const int>::v == 0);", "static_assert(Pa<volatile int, const int>::v == 1);")
probe("zz_k02_partial_dep_typeof_first_plain_second",
      "template <class T, class U> struct Pa { static constexpr int v = 0; };\n#ifdef B\ntemplate <class T> struct Pa<T, const __typeof_unqual__(T)>;\n#else\ntemplate <class T> struct Pa<T, const T>;\n#endif\ntemplate <class T> struct Pa<T, const T> { static constexpr int v = 1; };\nint use = Pa<volatile int, const int>::v;\n",
      "changed use", "static_assert(Pa<volatile int, const int>::v == 0);", "static_assert(Pa<volatile int, const int>::v == 0);")
probe("zz_k03_fn_tmpl_redecl_dep_typeof",
      "template <class T> int f(T *, T);\n#ifdef B\ntemplate <class T> int f(T *, __typeof_unqual__(T)) { return 1; }\n#else\ntemplate <class T> int f(T *, T) { return 1; }\n#endif\n",
      "changed f")
for n, (body, expect, pa, pb) in P.items():
    d = os.path.join(OUT, n); os.makedirs(d, exist_ok=True)
    proof = f"#ifdef PROOF\n#ifdef B\n{pb}\n#else\n{pa}\n#endif\n#endif\n" if (pa or pb) else ""
    open(os.path.join(d, "t.cpp"), "w").write('#include "side.h"\n' + body + proof)
    open(os.path.join(d, "expect.txt"), "w").write(expect + "\n")
print(len(P))
