#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q7, side
// A. A constructor's explicit-specifier reads a variable the pair
// changes. Every unit of the TU is refused (`walk::refuse_k6_tu`).
#ifndef B
constexpr bool flag = true;
#else
constexpr bool flag = false;
#endif
template <class T> struct W { T t; };
template <class T> struct H { H(T); explicit(flag && sizeof(T) > 0) H(W<T>); };
struct X {};
H v4 = W<X>{};
