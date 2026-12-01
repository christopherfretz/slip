// std: c++20
#include "side.h"
// Kiln WP-3710 (`9ffbe68af`): dependent CTAD placeholders canonicalize per
// template across variables, functional casts (`CXXUnresolvedConstructExpr`),
// and `new` expressions (all determinate and distinct).
template <class T> struct A { A(T); };
template <class T> struct K { K(T); };
#ifdef B
template <class T> void var_fn(T t) { K x(t); (void)x; }
template <class T> auto cast_fn(T t) -> decltype(K(t));
template <class T> auto new_fn(T t) -> decltype(new K(t));
#else
template <class T> void var_fn(T t) { A x(t); (void)x; }
template <class T> auto cast_fn(T t) -> decltype(A(t));
template <class T> auto new_fn(T t) -> decltype(new A(t));
#endif
