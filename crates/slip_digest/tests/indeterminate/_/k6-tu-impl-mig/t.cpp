#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q2, side
// A. The implicit guide of a constructor with a value-dependent
// explicit-specifier. Every unit of the TU is refused
// (`walk::refuse_k6_tu`).
template <class T, class U> constexpr bool operator==(const T&, const U&) { return true; }
// a dependency that stays in the old root
namespace old { template <class T> constexpr bool operator==(const T&, const T&) { return false; } }
#ifndef B
namespace old { struct X {}; }
#else
namespace nu { struct X {}; }
#endif
template <class T> struct W { T t; };
template <class T> struct H { H(T); explicit(!(T{} == T{})) H(W<T>); };
#ifndef B
H v4 = W<old::X>{};
#else
H v4 = W<nu::X>{};
#endif
