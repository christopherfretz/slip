// std: c++20
#include "side.h"
// Kiln WP-3710 (`9ffbe68af`): dependent CTAD placeholders canonicalize per
// template in `new` expressions (determinate and distinct). Split from
// `ctad-dependent-template-distinct` by WP-218 fix round 3 when the `new`
// shape was refused under ledger row 81; live again in WP-233 after Kiln
// WP-3880 (pin 7445c40de).
template <class T> struct A { A(T); };
template <class T> struct K { K(T); };
#ifdef B
template <class T> auto new_fn(T t) -> decltype(new K(t));
#else
template <class T> auto new_fn(T t) -> decltype(new A(t));
#endif
