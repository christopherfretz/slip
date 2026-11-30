// std: c++20
#include "side.h"
// WP-211 (MF-B, eq_q1_spec_rows_dependent_nttp_type, pending Kiln K1):
// instantiated class template whose friend head has a dependent member type
// `typename V::type v`. Side A's `check_friend_class_head` substitutes the
// pattern redeclaration's head under `spec = Y_redecl` (producing a SpecRef
// for `A::type` on `N::Y::<operands>`), while Side B returns early at
// `prev == t` (`kiln_sema/src/templ/subst/decls.rs:2315,2388-2416`) and
// records no SpecRef for `V::type` at all.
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
