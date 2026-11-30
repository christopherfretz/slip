// std: c++20
#include "side.h"
// WP-211 (Q4, eq_q4_fn_tmpl_unq_to_qual_in_tmpl_inst): unqualified -> qualified friend fn template, instantiated.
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
