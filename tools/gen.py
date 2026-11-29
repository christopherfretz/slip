import os, sys
P = "/Volumes/AgentWork/slip-helper/.build/review-126/d/probes/"
H = '// std: c++20\n#include "side.h"\n'
C = "template<class T> concept C = sizeof(T) > 0;\ntemplate<class T> concept D = sizeof(T) > 1;\n"
pr = {}
# ---------------- Q1: attack the side-B span rule (expected equal: valid requalification)
pr["eq_q1_two_friends_one_macro"] = H + C + r'''
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
#ifdef B
#define TWO template<class U> requires C<U> friend class N::X; template<int v> requires (v > 0) friend struct N::Y;
#else
#define TWO template<class U> requires C<U> friend class X; template<int v> requires (v > 0) friend struct Y;
#endif
struct S { TWO };
}
'''
pr["eq_q1_two_friends_one_macro_param"] = H + C + r'''
#define TWO(q) template<class U> requires C<U> friend class q X; template<int v> requires (v > 0) friend struct q Y;
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
struct S {
#ifdef B
  TWO(N::)
#else
  TWO()
#endif
};
}
'''
pr["eq_q1_head_by_macro_arg"] = H + C + r'''
#define FR(h, n) h friend class n;
namespace N {
template<class U> requires C<U> class X;
struct S {
#ifdef B
  FR(template<class U> requires C<U>, N::X)
#else
  FR(template<class U> requires C<U>, X)
#endif
};
}
'''
pr["eq_q1_macro_arg_head_and_body_name"] = H + C + r'''
#define FRK(h, n, e) h friend class n; static constexpr int k = e;
namespace N {
constexpr int K = 3;
template<class U> requires C<U> class X;
struct S {
#ifdef B
  FRK(template<class U> requires C<U>, N::X, K)
#else
  FRK(template<class U> requires C<U>, X, K)
#endif
};
}
'''
pr["eq_q1_macro_friend_then_member_same_invocation"] = H + C + r'''
#ifdef B
#define FRM template<int v> requires (v > K) friend struct N::Y; static_assert(K > 0);
#else
#define FRM template<int v> requires (v > K) friend struct Y; static_assert(K > 0);
#endif
namespace N {
constexpr int K = 3;
template<int v> requires (v > K) struct Y;
struct S { FRM };
}
'''
pr["eq_q1_include_twice_two_classes"] = (H + C + r'''
namespace N {
template<class U> requires C<U> class X;
struct S1 {
#include "fr.h"
};
struct S2 {
#include "fr.h"
};
}
''', {"fr.h": "#ifdef B\ntemplate<class U> requires C<U> friend class N::X;\n#else\ntemplate<class U> requires C<U> friend class X;\n#endif\n"})
pr["eq_q1_include_twice_one_class"] = (H + C + r'''
namespace N {
template<class U> requires C<U> class X;
struct S {
#include "fr.h"
#include "fr.h"
};
}
''', {"fr.h": "#ifdef B\ntemplate<class U> requires C<U> friend class N::X;\n#else\ntemplate<class U> requires C<U> friend class X;\n#endif\n"})
pr["eq_q1_include_mid_head"] = (H + C + r'''
namespace N {
template<class U> requires C<U> && D<U> class X;
struct S {
#ifdef B
  template<class U> requires C<U>
#include "mid.h"
  friend class N::X;
#else
  template<class U> requires C<U>
#include "mid.h"
  friend class X;
#endif
};
}
''', {"mid.h": "&& D<U>\n"})
pr["eq_q1_unresolved_next_to_resolved"] = H + C + r'''
template<class T> struct O { template<class U> requires C<U> struct In; };
namespace N {
template<class U> requires C<U> class X;
template<class V> struct S {
  template<class U> requires C<U> friend struct O<V>::In;
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
};
}
'''
pr["eq_q1_unresolved_and_resolved_one_macro"] = H + C + r'''
template<class T> struct O { template<class U> requires D<U> struct In; };
#ifdef B
#define FF template<class U> requires D<U> friend struct O<V>::In; template<class U> requires C<U> friend class N::X;
#else
#define FF template<class U> requires D<U> friend struct O<V>::In; template<class U> requires C<U> friend class X;
#endif
namespace N {
template<class U> requires C<U> class X;
template<class V> struct S { FF };
}
'''
pr["eq_q1_head_name_also_in_body"] = H + C + r'''
namespace N {
constexpr int K = 3;
template<class U> requires C<U> class X;
template<int v> requires (v > K) struct Y;
struct S {
  static_assert(C<int>);
  static constexpr int k = K;
#ifdef B
  template<class U> requires C<U> friend class N::X;
  template<int v> requires (v > K) friend struct N::Y;
#else
  template<class U> requires C<U> friend class X;
  template<int v> requires (v > K) friend struct Y;
#endif
  int m[K];
};
}
'''
pr["eq_q1_spec_rows_dependent_nttp_type"] = H + r'''
struct A { using type = int; };
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<typename V::type v> friend struct N::Y;
#else
  template<typename V::type v> friend struct Y;
#endif
};
S<A> s;
}
'''
pr["eq_q1_spec_rows_dependent_requires"] = H + C + r'''
struct A { static constexpr int k = 1; };
namespace N {
template<class V> struct S {
  template<int v> requires (v > V::k) friend struct Z;
};
template<class U> requires C<U> class X;
template<class V> struct T {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
  static constexpr int q = V::k;
};
T<A> t;
}
'''
pr["eq_q1_old_root_migration_macro"] = H + C + r'''
namespace old { template<class U> requires C<U> class X; template<int v> requires (v > 0) struct Y; }
#define GRANT(q) template<class U> requires C<U> friend class q X; template<int v> requires (v > 0) friend struct q Y;
namespace nu {
struct S {
#ifdef B
  GRANT(::old::)
#else
  GRANT(old::)
#endif
};
}
'''
# ---------------- Q1: meaning changes, clang accepts both: must differ
pr["df_q1_nttp_type_outer_in_two_friend_macro"] = H + C + r'''
namespace N {
template<class U> requires C<U> class X;
template<int v> struct Y;
#ifdef B
#define TWO template<class U> requires C<U> friend class N::X; template<int v> friend struct N::Y;
#else
#define TWO template<class U> requires C<U> friend class N::X; template<V v> friend struct N::Y;
#endif
template<class V> struct S { TWO };
}
'''
pr["df_q1_concept_outer_macro_arg"] = H + C + r'''
#define FR(h, n) h friend class n;
namespace N {
template<class U> class X;
template<class V> struct S {
#ifdef B
  FR(template<class U> requires D<V>, N::X)
#else
  FR(template<class U> requires C<V>, N::X)
#endif
};
}
'''
pr["df_q1_constant_outer_include_twice"] = (H + C + r'''
namespace N {
template<int v> struct Y;
template<class V> struct S1 {
#include "fr.h"
};
template<class V> struct S2 {
#include "fr.h"
};
}
''', {"fr.h": "#ifdef B\ntemplate<int v> requires (v > alignof(V)) friend struct N::Y;\n#else\ntemplate<int v> requires (v > sizeof(V)) friend struct N::Y;\n#endif\n"})
pr["df_q1_ttp_concept_outer_unresolved_neighbour"] = H + C + r'''
template<class T> struct O { template<class U> struct In; };
namespace N {
template<template<class> class TT> struct Z;
template<class V> struct S {
  template<class U> friend struct O<V>::In;
#ifdef B
  template<template<class> class TT> requires D<TT<V>> friend struct N::Z;
#else
  template<template<class> class TT> requires C<TT<V>> friend struct N::Z;
#endif
};
}
'''
pr["df_q1_nttp_type_unqualified_both"] = H + r'''
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<long v> friend struct Y;
#else
  template<V v> friend struct Y;
#endif
};
}
'''
pr["df_q1_constant_differs_same_value_outer"] = H + r'''
namespace N {
constexpr int K = 1; constexpr int L = 1;
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<int v> requires (v > L + sizeof(V)) friend struct N::Y;
#else
  template<int v> requires (v > K + sizeof(V)) friend struct N::Y;
#endif
};
}
'''
pr["df_q1_head_also_in_body_change_head_only"] = H + C + r'''
namespace N {
template<class U> class X;
template<class V> struct S {
  static_assert(C<int>);
#ifdef B
  template<class U> requires D<V> friend class N::X;
#else
  template<class U> requires C<V> friend class N::X;
#endif
};
}
'''
# ---------------- Q2: memo bypass
pr["eq_q2_alias_discards_param_member_form"] = H + r'''
template<class> using Discard = int;
template<class T> struct O {
  template<class U, Discard<U> p> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, Discard<U> p> friend struct O::In;
#else
    template<class U, Discard<U> p> friend struct In;
#endif
  };
};
O<int>::S<long> s;
'''
pr["eq_q2_inst_dependent_decltype_member_form"] = H + r'''
template<class T> struct O {
  template<class U, decltype(sizeof(sizeof(U))) p> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, decltype(sizeof(sizeof(U))) p> friend struct O::In;
#else
    template<class U, decltype(sizeof(sizeof(U))) p> friend struct In;
#endif
  };
};
'''
pr["eq_q2_inst_dependent_array_member_form"] = H + r'''
template<class T> struct O {
  template<class U, int (*p)[sizeof(sizeof(U))]> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, int (*p)[sizeof(sizeof(U))]> friend struct O::In;
#else
    template<class U, int (*p)[sizeof(sizeof(U))]> friend struct In;
#endif
  };
};
'''
pr["eq_q2_nondep_decltype_and_default_arg"] = H + r'''
template<class Aa, class Bb = Aa*> struct Yd;
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p, Yd<int> *q> struct X;
template<class V> struct S {
  Yd<int> *m;
  decltype(K) n = 0;
#ifdef B
  template<class U, decltype(K) p, Yd<int> *q> friend struct N::X;
#else
  template<class U, decltype(K) p, Yd<int> *q> friend struct X;
#endif
};
S<int> s;
}
'''
pr["df_q2_inst_dependent_decltype_differs"] = H + r'''
namespace N {
template<class U, unsigned long p> struct X;
template<class V> struct S {
#ifdef B
  template<class U, decltype(sizeof(sizeof(V))) p> friend struct N::X;
#else
  template<class U, decltype(sizeof(sizeof(U))) p> friend struct N::X;
#endif
};
}
'''
# ---------------- Q3: M3 (refs.rs writes a template parameter while base set)
pr["eq_q3_ttp_nested_nttp_concept_arg_member"] = H + r'''
template<class T, int k> concept Eq1 = sizeof(T) == k;
template<class T> struct O {
  template<template<int n, Eq1<n> W> class TT> struct In;
  template<class V> struct S {
#ifdef B
    template<template<int n, Eq1<n> W> class TT> friend struct O::In;
#else
    template<template<int n, Eq1<n> W> class TT> friend struct In;
#endif
  };
};
'''
pr["eq_q3_nttp_concept_arg_member"] = H + r'''
template<class T, int k> concept Eq1 = sizeof(T) == k;
template<class T> struct O {
  template<int n, Eq1<n> W> struct In;
  template<class V> struct S {
#ifdef B
    template<int n, Eq1<n> W> friend struct O::In;
#else
    template<int n, Eq1<n> W> friend struct In;
#endif
  };
};
'''
pr["eq_q3_outer_param_concept_arg_member"] = H + r'''
template<class T, class U> concept Same = __is_same(T, U);
template<class T> struct O {
  template<class U, Same<T> W> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, Same<T> W> friend struct O::In;
#else
    template<class U, Same<T> W> friend struct In;
#endif
  };
};
'''
pr["eq_q3_ttp_friend_concept_member"] = H + r'''
template<class T, template<class> class Q> concept CQ = sizeof(Q<T>) > 0;
template<class T> struct O {
  template<template<class> class TT, CQ<TT> W> struct In;
  template<class V> struct S {
#ifdef B
    template<template<class> class TT, CQ<TT> W> friend struct O::In;
#else
    template<template<class> class TT, CQ<TT> W> friend struct In;
#endif
  };
};
'''
pr["eq_q3_nttp_concept_arg_ns"] = H + r'''
template<class T, int k> concept Eq1 = sizeof(T) == k;
namespace N {
template<int n, Eq1<n> W> struct X;
template<int... ns> requires (Eq1<int, ns> && ...) struct X2;
template<class V> struct S {
#ifdef B
  template<int n, Eq1<n> W> friend struct N::X;
  template<int... ns> requires (Eq1<int, ns> && ...) friend struct N::X2;
#else
  template<int n, Eq1<n> W> friend struct X;
  template<int... ns> requires (Eq1<int, ns> && ...) friend struct X2;
#endif
};
S<int> s;
}
'''

# ---------------- Q4: friend function template in a class template
pr["eq_q4_fn_tmpl_unq_to_qual_in_tmpl"] = H + r"""
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
"""
pr["eq_q4_fn_tmpl_qual_requal_in_tmpl"] = H + r"""
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#ifdef B
  template<class T> friend int ::N::peek(const T &);
#else
  template<class T> friend int N::peek(const T &);
#endif
};
}
"""
pr["eq_q4_fn_tmpl_qual_requal_plain_class"] = H + r"""
namespace N {
template<class T> int peek(const T &);
struct S {
#ifdef B
  template<class T> friend int ::N::peek(const T &);
#else
  template<class T> friend int N::peek(const T &);
#endif
};
}
"""
pr["eq_q4_fn_nontmpl_unq_to_qual_in_tmpl"] = H + r"""
namespace N {
int g(int);
template<class V> struct S {
#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
};
}
"""
pr["eq_q4_fn_tmpl_migration_old_root_in_tmpl"] = H + r"""
namespace old { template<class T> int peek(const T &); }
namespace nu {
template<class V> struct S {
#ifdef B
  template<class T> friend int ::old::peek(const T &);
#else
  template<class T> friend int old::peek(const T &);
#endif
};
}
"""
pr["eq_q4_fn_tmpl_unq_to_qual_in_tmpl_inst"] = H + r"""
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
S<int> s;
}
"""

# ---------------- Q2 split of eq_q2_nondep_decltype_and_default_arg
def q2v(head, members, tmpl, inst):
    st = "template<class V> struct S" if tmpl else "struct S"
    return H + "template<class Aa, class Bb = Aa*> struct Yd;\nnamespace N {\nconstexpr int K = 2;\ntemplate<class U, %s> struct X;\n%s {\n%s#ifdef B\n  template<class U, %s> friend struct N::X;\n#else\n  template<class U, %s> friend struct X;\n#endif\n};\n%s}\n" % (head, st, members, head, head, "S<int> s;\n" if inst else "")
pr["eq_q2v1_decltypeK_tmpl_inst_members"] = q2v("decltype(K) p", "  decltype(K) n = 0;\n", True, True)
pr["eq_q2v2_Yd_tmpl_inst_members"] = q2v("Yd<int> *q", "  Yd<int> *m;\n", True, True)
pr["eq_q2v3_decltypeK_plain"] = q2v("decltype(K) p", "", False, False)
pr["eq_q2v4_decltypeK_tmpl_noinst"] = q2v("decltype(K) p", "", True, False)
pr["eq_q2v5_decltypeK_tmpl_inst"] = q2v("decltype(K) p", "", True, True)
pr["eq_q2v6_Yd_plain"] = q2v("Yd<int> *q", "", False, False)
pr["eq_q2v7_Yd_tmpl_inst"] = q2v("Yd<int> *q", "", True, True)
pr["eq_q2v8_decltypeK_plain_members"] = q2v("decltype(K) p", "  decltype(K) n = 0;\n", False, False)
pr["eq_q2v9_int_tmpl_inst"] = q2v("int p", "", True, True)
pr["eq_q2v10_decltypeK_Yd_plain"] = q2v("decltype(K) p, Yd<int> *q", "", False, False)
pr["eq_q2v11_decltypeK_Yd_tmpl_noinst"] = q2v("decltype(K) p, Yd<int> *q", "", True, False)
# Q4 controls
pr["eq_q4_fn_nontmpl_unq_to_qual_plain_class"] = H + "namespace N {\nint g(int);\nstruct S {\n#ifdef B\n  friend int N::g(int);\n#else\n  friend int g(int);\n#endif\n};\n}\n"
pr["eq_q4_fn_tmpl_unq_to_qual_plain_class"] = H + "namespace N {\ntemplate<class T> int peek(const T &);\nstruct S {\n#ifdef B\n  template<class T> friend int N::peek(const T &);\n#else\n  template<class T> friend int peek(const T &);\n#endif\n};\n}\n"
# Q1 spec-row variants
pr["eq_q1_spec_rows_outer_nttp_type_V"] = H + "namespace N {\ntemplate<int v> struct Y;\ntemplate<class V> struct S {\n#ifdef B\n  template<V v> friend struct N::Y;\n#else\n  template<V v> friend struct Y;\n#endif\n};\nS<int> s;\n}\n"
pr["eq_q1_spec_rows_outer_nttp_type_V_noinst"] = H + "namespace N {\ntemplate<int v> struct Y;\ntemplate<class V> struct S {\n#ifdef B\n  template<V v> friend struct N::Y;\n#else\n  template<V v> friend struct Y;\n#endif\n};\n}\n"
pr["eq_q1_spec_rows_dependent_nttp_type_noinst"] = H + "struct A { using type = int; };\nnamespace N {\ntemplate<int v> struct Y;\ntemplate<class V> struct S {\n#ifdef B\n  template<typename V::type v> friend struct N::Y;\n#else\n  template<typename V::type v> friend struct Y;\n#endif\n};\n}\n"
pr["eq_q1_spec_rows_qual_requal_dependent_nttp_type"] = H + "struct A { using type = int; };\nnamespace N {\ntemplate<int v> struct Y;\ntemplate<class V> struct S {\n#ifdef B\n  template<typename V::type v> friend struct ::N::Y;\n#else\n  template<typename V::type v> friend struct N::Y;\n#endif\n};\nS<A> s;\n}\n"
pr["eq_q1_spec_rows_unq_both_dependent_nttp_type"] = H + "struct A { using type = int; };\nstruct A2 { using type = int; };\nnamespace N {\ntemplate<int v> struct Y;\ntemplate<class V> struct S {\n  template<typename V::type v> friend struct Y;\n};\n#ifdef B\nS<A> s;\n#else\nS<A> s;\n#endif\n}\n"

# ---------------- MF1 class: names inside written types of the friend head (signature path)
def ty(pre, head, tmpl=False, inst=False):
    st = "template<class V> struct S" if tmpl else "struct S"
    return H + pre + "namespace N {\nconstexpr int K = 2;\nusing Sz = unsigned long;\ntemplate<class U, %s> struct X;\n%s {\n#ifdef B\n  template<class U, %s> friend struct N::X;\n#else\n  template<class U, %s> friend struct X;\n#endif\n};\n%s}\n" % (head, st, head, head, "S<int> s;\n" if inst else "")
pr["eq_ty1_typedef_nttp"] = ty("", "Sz n")
pr["eq_ty2_global_typedef_nttp"] = ty("using GSz = unsigned long;\n", "GSz n")
pr["eq_ty3_arg_constant"] = ty("template<int> struct Arr;\n", "Arr<K> *p")
pr["eq_ty4_array_bound"] = ty("", "int (*p)[K]")
pr["eq_ty5_typedef_nttp_in_tmpl_inst"] = ty("", "Sz n", True, True)
pr["eq_ty6_std_size_t"] = ty("namespace std { using size_t = decltype(sizeof(0)); }\n", "std::size_t n")
pr["eq_ty7_decltypeK_member_form"] = H + "constexpr int K = 2;\ntemplate<class T> struct O {\n  template<class U, decltype(K) p> struct In;\n  template<class V> struct S {\n#ifdef B\n    template<class U, decltype(K) p> friend struct O::In;\n#else\n    template<class U, decltype(K) p> friend struct In;\n#endif\n  };\n};\n"

for name, v in pr.items():
    body, extra = (v, {}) if isinstance(v, str) else v
    d = P + name
    os.makedirs(d, exist_ok=True)
    open(d + "/t.cpp", "w").write(body)
    for f, c in extra.items():
        open(d + "/" + f, "w").write(c)
print(len(pr))
