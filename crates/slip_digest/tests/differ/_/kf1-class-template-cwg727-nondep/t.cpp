#include "side.h"
// std: c++20
// WP-218 review WA-1 (ledger row 75, K-f1, non-dependent explicit): clang 19 keeps `explicit` on an
// in-class explicit specialization of a constructor template of a class
// template; Kiln 76435783a drops it. Side A explicit, side B not: v calls
// f(...) on side A and f(W<int>) on side B.
template <class T> struct W {
#ifndef B
  template <class U> explicit W(U) {}
#else
  template <class U> W(U) {}
#endif
  template <> W(short) {}
};
int f(W<int>);
int f(...);
short s = 0;
int v = f(s);
#ifdef PROOF
#ifndef B
static_assert(!__is_convertible(short, W<int>));
#else
static_assert(__is_convertible(short, W<int>));
#endif
#endif
