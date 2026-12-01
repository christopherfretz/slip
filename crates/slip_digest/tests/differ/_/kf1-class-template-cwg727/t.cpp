#include "side.h"
// std: c++20
// WP-218 review WA-1 (ledger row 77, K-f1 / CWG727 in a class template): clang 19
// keeps the dependent explicit-specifier of an in-class explicit
// specialization of a constructor template of a class template; Kiln
// 76435783a drops it. Side A: W<int>(short) is explicit (N = 1), v calls
// f(...); side B: not explicit (N = 4), v calls f(W<int>).
#ifndef B
constexpr int N = 1;
#else
constexpr int N = 4;
#endif
template <class T> struct W { template <class U> explicit(sizeof(U) > N) W(U) {} template <> W(short) {} };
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
