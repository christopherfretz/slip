// std: c++20
#include "side.h"
// Kiln WP-3710 (`9ffbe68af`): dependent CTAD placeholders canonicalize per
// template in `new` expressions (determinate and distinct). Split from
// `ctad-dependent-template-distinct` by WP-218 fix round 3: the `new`
// shape is refused at the pin (ledger row 77), the others are not.
template <class T> struct A { A(T); };
template <class T> struct K { K(T); };
#ifdef B
template <class T> auto new_fn(T t) -> decltype(new K(t));
#else
template <class T> auto new_fn(T t) -> decltype(new A(t));
#endif
