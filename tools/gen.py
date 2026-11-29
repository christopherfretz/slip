import os, shutil
P = "/Volumes/AgentWork/slip-helper/.build/review-211/probes/"
H = '// std: c++20\n#include "side.h"\n'
C = "template<class T> concept C = sizeof(T) > 0;\n"
pr = {}
def q(name, src, files=None):
    pr[name] = (H + src, files or {})

# ---------------- Q4
q("df_q4_inline_and_direct", r'''
namespace N {
inline namespace I { template<class T> constexpr int peek(const T&); }
template<class T> constexpr int peek(const T&);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
template<class T> constexpr int I::peek(const T&) { if constexpr (requires { S<T>::secret; }) return 1; else return 0; }
}
constexpr int i_has = N::I::peek(1);
#ifdef CHECK
#ifdef B
static_assert(i_has == 1);
#else
static_assert(i_has == 0);
#endif
#endif
''')
q("df_q4_inline_and_direct_noinst", r'''
namespace N {
inline namespace I { template<class T> int peek(const T&); }
template<class T> int peek(const T&);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
''')
q("df_q4_direct_then_inline", r'''
namespace N {
template<class T> constexpr int peek(const T&);
inline namespace I { template<class T> constexpr int peek(const T&); }
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
template<class T> constexpr int I::peek(const T&) { if constexpr (requires { S<T>::secret; }) return 1; else return 0; }
}
constexpr int i_has = N::I::peek(1);
''')
q("inv_q4_later_decl", r'''
namespace N {
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
template<class T> int peek(const T&);
}
''')
q("df_q4_class_in_inline_ns", r'''
namespace N {
template<class T> int peek(const T&);
inline namespace I {
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
}
''')
q("inv_q4_using_directive", r'''
namespace M { template<class T> int peek(const T&); }
namespace N {
using namespace M;
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
''')
q("eq_q4_nested_depth", r'''
namespace N {
template<class T> int peek(const T&);
template<class V> struct S {
  template<class U> struct In {
#ifdef B
    template<class T> friend int N::peek(const T&);
#else
    template<class T> friend int peek(const T&);
#endif
  };
};
}
''')
q("eq_q4_abbrev_cand", r'''
namespace N {
int peek(const auto&);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
''')
q("eq_q4_abbrev_friend", r'''
namespace N {
template<class T> int peek(const T&);
template<class V> struct S {
#ifdef B
  friend int N::peek(const auto&);
#else
  friend int peek(const auto&);
#endif
};
}
''')
sig = {
 "expr_equiv": ("template<int K> int peek(int(&)[K+1])", "template<int K> friend int {q}peek(int(&)[1+K])"),
 "headreq_vs_trailing": ("template<class T> requires C<T> int peek(const T&)", "template<class T> friend int {q}peek(const T&) requires C<T>"),
 "tc_vs_headreq": ("template<C T> int peek(const T&)", "template<class T> requires C<T> friend int {q}peek(const T&)"),
 "nttp_type": ("template<long K> int peek(int(&)[K])", "template<int K> friend int {q}peek(int(&)[K])"),
 "nttp_auto": ("template<auto K> int peek(int(&)[K])", "template<int K> friend int {q}peek(int(&)[K])"),
 "pack": ("template<class... T> int peek(const T&...)", "template<class T> friend int {q}peek(const T&)"),
 "ttp_variadic": ("template<template<class> class TT, class T> int peek(const TT<T>&)", "template<template<class...> class TT, class T> friend int {q}peek(const TT<T>&)"),
 "ret_auto": ("template<class T> auto peek(const T&)", "template<class T> friend int {q}peek(const T&)"),
 "ret_decltype": ("template<class T> auto peek(const T& t) -> decltype(t)", "template<class T> friend auto {q}peek(const T& t) -> const T&"),
 "noexcept_cand": ("template<class T> int peek(const T&) noexcept", "template<class T> friend int {q}peek(const T&)"),
 "noexcept_dep": ("template<class T> int peek(const T&) noexcept(sizeof(T) > 1)", "template<class T> friend int {q}peek(const T&) noexcept(sizeof(T) > 2)"),
 "param_order": ("template<class T, class U> int peek(const T&, const U&)", "template<class U, class T> friend int {q}peek(const T&, const U&)"),
 "requires_other": ("template<class T> int peek(const T&) requires C<T>", "template<class T> friend int {q}peek(const T&) requires (sizeof(T) > 0)"),
 "const_param": ("template<class T> int peek(T)", "template<class T> friend int {q}peek(const T)"),
}
for n, (cand, fr) in sig.items():
    q(("eq_q4_sig_" if n == "const_param" else "df_q4_sig_") + n, C + "namespace N {\n" + cand + ";\ntemplate<class V> struct S {\n#ifdef B\n  " + fr.format(q="N::") + ";\n#else\n  " + fr.format(q="") + ";\n#endif\n};\n}\n")

# ---------------- MF-A
q("eq_mfa_inherited_default", r'''
namespace N {
constexpr int K = 2;
template<class U = int, decltype(K+0) p = K> struct X;
struct S {
#ifdef B
  template<class U, decltype(K+0) p> friend struct N::X;
#else
  template<class U, decltype(K+0) p> friend struct X;
#endif
};
}
''')
q("eq_mfa_member_default", r'''
namespace N {
constexpr int K = 2;
struct O {
  template<decltype(K+0) p = K> struct In;
  struct S {
#ifdef B
    template<decltype(K+0) p> friend struct O::In;
#else
    template<decltype(K+0) p> friend struct In;
#endif
  };
};
}
''')
q("df_mfa_friend_only_decl", r'''
namespace N {
constexpr int K = 2;
constexpr long L = 2;
struct S {
#ifdef B
  template<decltype(L+0) p> friend struct X;
#else
  template<decltype(K+0) p> friend struct X;
#endif
};
}
''')
q("df_mfa_same_type_other_name", r'''
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int p> struct X;
template<class V> struct S {
#ifdef B
  template<decltype(L+0) p> friend struct N::X;
#else
  template<decltype(K+0) p> friend struct X;
#endif
};
S<int> s;
}
''')
q("df_mfa_unq_both_other_name", r'''
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int p> struct X;
template<class V> struct S {
#ifdef B
  template<decltype(L+0) p> friend struct X;
#else
  template<decltype(K+0) p> friend struct X;
#endif
};
S<int> s;
}
''')
q("df_mfa_member_unq_both_other_name", r'''
namespace N {
constexpr int K = 2;
constexpr int L = 2;
struct O {
  template<int p> struct In;
  struct S {
#ifdef B
    template<decltype(L+0) p> friend struct In;
#else
    template<decltype(K+0) p> friend struct In;
#endif
  };
};
}
''')

# ---------------- MF-B
q("eq_mfb_partial_spec", r'''
namespace N {
template<int> struct Y;
template<class V> struct S;
template<class V> struct S<V*> {
#ifdef B
  template<V v> friend struct N::Y;
#else
  template<V v> friend struct Y;
#endif
};
S<int*> s;
}
''')
q("eq_mfb_explicit_spec", r'''
namespace N {
template<int> struct Y;
template<class V> struct S {};
template<> struct S<int> {
#ifdef B
  template<int v> friend struct N::Y;
#else
  template<int v> friend struct Y;
#endif
};
S<int> s;
}
''')
q("eq_mfb_member_class", r'''
namespace N {
template<int> struct Y;
template<class V> struct S {
  struct M {
#ifdef B
    template<V v> friend struct N::Y;
#else
    template<V v> friend struct Y;
#endif
  };
};
S<int>::M m;
}
''')
q("df_mfb_partial_spec_head", r'''
namespace N {
template<int> struct Y;
template<class V> struct S;
template<class V> struct S<V*> {
#ifdef B
  template<int v> friend struct Y;
#else
  template<V v> friend struct Y;
#endif
};
S<int*> s;
}
''')
q("df_mfb_explicit_spec_target", r'''
namespace N {
template<int> struct Y;
template<int> struct Z;
template<class V> struct S {};
template<> struct S<int> {
#ifdef B
  template<int v> friend struct Z;
#else
  template<int v> friend struct Y;
#endif
};
S<int> s;
}
''')
q("df_mfb_two_specs_name", r'''
namespace N {
constexpr int K = 1;
constexpr int L = 1;
template<int> struct Y;
template<class V> struct S {
#ifdef B
  template<decltype(V{} + L) v> friend struct Y;
#else
  template<decltype(V{} + K) v> friend struct Y;
#endif
};
S<int> a;
S<short> b;
}
''')

# ---------------- MF-C / include
q("eq_mfc_same_macro_twice_one_line", r'''
#define FR1(n) template<decltype(K+0) k> friend struct n;
namespace N {
constexpr int K = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR1(N::X) FR1(N::Y)
#else
  FR1(X) FR1(Y)
#endif
};
}
''')
q("df_mfc_same_macro_twice_one_line", r'''
#define FR1(c, n) template<decltype(c+0) k> friend struct n;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR1(K, N::X) FR1(L, N::Y)
#else
  FR1(K, X) FR1(K, Y)
#endif
};
}
''')
q("eq_mfc_macro_in_arg", r'''
#define KK K
#define FR(e, n) template<decltype(e+0) k> friend struct n; static constexpr int z = e;
namespace N {
constexpr int K = 2;
template<int> struct X;
struct S {
#ifdef B
  FR(KK, N::X)
#else
  FR(KK, X)
#endif
};
}
''')
q("df_mfc_macro_in_arg_body", r'''
#define KK K
#define LL L
#define FR(e, f, n) template<decltype(e+0) k> friend struct n; static constexpr int z = f;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
struct S {
#ifdef B
  FR(KK, LL, N::X)
#else
  FR(KK, KK, X)
#endif
};
}
''')
q("df_mfc_macro_in_arg_head", r'''
#define KK K
#define LL L
#define FR(e, f, n) template<decltype(e+0) k> friend struct n; static constexpr int z = f;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
struct S {
#ifdef B
  FR(LL, KK, N::X)
#else
  FR(KK, KK, X)
#endif
};
}
''')
q("eq_mfc_nested_macro", r'''
#define HD(e) template<decltype(e+0) k>
#define FR2(n, m) HD(K) friend struct n; HD(K) friend struct m;
namespace N {
constexpr int K = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR2(N::X, N::Y)
#else
  FR2(X, Y)
#endif
};
}
''')
q("df_mfc_nested_macro", r'''
#define HD(e) template<decltype(e+0) k>
#define FR2(a, n, b, m) HD(a) friend struct n; HD(b) friend struct m;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR2(K, N::X, L, N::Y)
#else
  FR2(K, X, K, Y)
#endif
};
}
''')
q("eq_mfc_counter", r'''
#define FRC(n) template<decltype(K + __COUNTER__) k> friend struct n;
namespace N {
constexpr int K = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FRC(N::X) FRC(N::Y)
#else
  FRC(X) FRC(Y)
#endif
};
}
''')
q("eq_mfc_include_twice_noguard", r'''
namespace N {
constexpr int K = 2;
template<int> struct X;
struct S {
#include "fr.h"
#include "fr.h"
};
}
''', {"fr.h": "#ifdef B\ntemplate<decltype(K+0) k> friend struct N::X;\n#else\ntemplate<decltype(K+0) k> friend struct X;\n#endif\n"})
q("eq_mfc_include_twice_guard", r'''
namespace N {
constexpr int K = 2;
template<int> struct X;
struct S {
#include "fr.h"
#include "fr.h"
};
}
''', {"fr.h": "#pragma once\n#ifdef B\ntemplate<decltype(K+0) k> friend struct N::X;\n#else\ntemplate<decltype(K+0) k> friend struct X;\n#endif\n"})
q("df_mfc_include_twice_two_friends", r'''
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#define NM X
#define CC K
#include "fr.h"
#undef NM
#undef CC
#define NM Y
#ifdef B
#define CC L
#else
#define CC K
#endif
#include "fr.h"
};
}
''', {"fr.h": "#ifdef B\ntemplate<decltype(CC+0) k> friend struct N::NM;\n#else\ntemplate<decltype(CC+0) k> friend struct NM;\n#endif\n"})
q("eq_mfc_split_include_define", r'''
#define HEAD template<decltype(K+0) k> requires (k > 0)
namespace N {
constexpr int K = 2;
template<int k> requires (k > 0) struct X;
struct S {
  HEAD
#include "nm.h"
};
}
''', {"nm.h": "#ifdef B\nfriend struct N::X;\n#else\nfriend struct X;\n#endif\n"})
q("df_mfc_split_include_define", r'''
#ifdef B
#define HEAD template<decltype(L+0) k> requires (k > 0)
#else
#define HEAD template<decltype(K+0) k> requires (k > 0)
#endif
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int k> requires (k > 0) struct X;
struct S {
  HEAD
#include "nm.h"
};
}
''', {"nm.h": "#ifdef B\nfriend struct N::X;\n#else\nfriend struct X;\n#endif\n"})
q("df_mfc_body_after_split_include", r'''
#define HEAD template<decltype(K+0) k> requires (k > 0)
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int k> requires (k > 0) struct X;
struct S {
  HEAD
#include "nm.h"
};
}
''', {"nm.h": "#ifdef B\nfriend struct N::X; static constexpr int z = L;\n#else\nfriend struct X; static constexpr int z = K;\n#endif\n"})

q("kiln_cv_nttp_friend", r"""
namespace N {
constexpr int K = 2;
template<int> struct X;
struct S {
#ifdef B
  template<decltype(K) k> friend struct N::X;
#else
  template<decltype(K) k> friend struct X;
#endif
};
}
""")
q("kiln_cv_nttp_plain", r"""
namespace N {
constexpr int K = 2;
template<int> struct X;
#ifdef B
template<decltype(K) k> struct X;
#else
template<const int k> struct X;
#endif
}
""")
q("df_q4_class_in_nested_ns", r"""
namespace N {
template<class T> int peek(const T&);
namespace M {
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
}
""")
q("df_q4_class_in_inline_ns_inst", r"""
namespace N {
template<class T> constexpr int peek(const T&);
inline namespace I {
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
}
template<class T> constexpr int peek(const T&) { if constexpr (requires { S<T>::secret; }) return 1; else return 0; }
}
constexpr int has = N::peek(1);
#ifdef CHECK
#ifdef B
static_assert(has == 1);
#else
static_assert(has == 0);
#endif
#endif
""")
q("df_q4_class_in_inline_ns_plain", r"""
namespace N {
template<class T> int peek(const T&);
inline namespace I {
class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
}
""")
q("df_q4_inline_and_direct_plain", r"""
namespace N {
inline namespace I { template<class T> int peek(const T&); }
template<class T> int peek(const T&);
class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
""")
q("df_q4_inline_only_cand_plus_using", r"""
namespace M { template<class T> int peek(const T&, int); }
namespace N {
using M::peek;
template<class T> int peek(const T&);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
""")
q("df_q4_class_in_inline_ns_nontmpl", r"""
namespace N {
int g(int);
inline namespace I {
template<class V> class S {
#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
};
}
}
""")

q("df_q4_class_in_nested_ns_inst", r"""
namespace N {
template<class T> constexpr int peek(const T&);
namespace M {
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
}
template<class T> constexpr int peek(const T&) { if constexpr (requires { M::S<T>::secret; }) return 1; else return 0; }
}
constexpr int has = N::peek(1);
#ifdef CHECK
#ifdef B
static_assert(has == 1);
#else
static_assert(has == 0);
#endif
#endif
""")
q("df_q4_class_in_nested_ns_used", r"""
namespace N {
template<class T> int peek(const T&);
namespace M {
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
S<int> s;
}
}
""")
q("df_q4_class_in_inline_ns_used", r"""
namespace N {
template<class T> int peek(const T&);
inline namespace I {
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
S<int> s;
}
}
""")
q("df_q4_inline_and_direct_used", r"""
namespace N {
inline namespace I { template<class T> int peek(const T&); }
template<class T> int peek(const T&);
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
S<int> s;
}
""")

q("kiln_k1_qualified_mismatch", r"""
namespace N {
template<int v> struct Y;
template<class V> struct S {
  template<V v> friend struct N::Y;
};
S<long> s;
}
""")
q("kiln_k1_unqualified_mismatch", r"""
namespace N {
template<int v> struct Y;
template<class V> struct S {
  template<V v> friend struct Y;
};
S<long> s;
}
""")
T = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211/crates/slip_digest/tests/equal/_/"
for d in ["wp211-mfb-dependent-nttp-type-inst", "wp211-q4-fn-nontmpl-uninst", "wp211-q4-fn-nontmpl-inst", "wp211-q4-fn-nontmpl-macro", "wp211-q4-fn-nontmpl-include"]:
    fs = {f: open(T + d + "/" + f).read() for f in os.listdir(T + d) if f not in ("t.cpp", "expect.txt")}
    pr["pend_" + d] = (open(T + d + "/t.cpp").read(), fs)

q("df_q4_inline_and_direct_plain_check", r"""
namespace N {
inline namespace I { template<class T> constexpr int peek(const T&); }
template<class T> constexpr int peek(const T&);
class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
template<class T> constexpr int I::peek(const T&) { if constexpr (requires { T::secret; }) return 1; else return 0; }
}
constexpr int i_has = N::I::peek(N::S{});
#ifdef CHECK
#ifdef B
static_assert(i_has == 1);
#else
static_assert(i_has == 0);
#endif
#endif
""")
for n in ["df_q4_inline_and_direct", "df_q4_class_in_nested_ns_inst", "df_q4_inline_and_direct_plain_check"]:
    src, fs = pr[n]
    pr["kiln_chk_" + n[3:]] = (src.replace('#include "side.h"\n', '#include "side.h"\n#define CHECK 1\n', 1), fs)

if os.path.exists(P):
    shutil.rmtree(P)
os.makedirs(P)
for n, (src, files) in pr.items():
    os.makedirs(P + n)
    open(P + n + "/t.cpp", "w").write(src)
    for f, s in files.items():
        open(P + n + "/" + f, "w").write(s)
print(len(pr))
