// std: c++20
#include "side.h"
// WP-211 (Q4, eq_q4_fn_nontmpl_unq_to_qual_in_tmpl): non-template friend fn in class template, uninstantiated.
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
