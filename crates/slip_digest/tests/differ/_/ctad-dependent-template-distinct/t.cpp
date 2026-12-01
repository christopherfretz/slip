// std: c++20
#include "side.h"
// Kiln WP-3710 (`9ffbe68af`): dependent CTAD placeholders canonicalize per
// template across variables and functional casts
// (`CXXUnresolvedConstructExpr`), all determinate and distinct. The `new`
// shape is `ctad-dependent-template-distinct-new` (WP-218 fix round 3:
// refused at the pin, ledger row 77).
template <class T> struct A { A(T); };
template <class T> struct K { K(T); };
#ifdef B
template <class T> void var_fn(T t) { K x(t); (void)x; }
template <class T> auto cast_fn(T t) -> decltype(K(t));
#else
template <class T> void var_fn(T t) { A x(t); (void)x; }
template <class T> auto cast_fn(T t) -> decltype(A(t));
#endif
