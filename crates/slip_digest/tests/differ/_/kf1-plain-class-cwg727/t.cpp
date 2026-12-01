#include "side.h"
// std: c++20
// WP-218 review (control of ledger row 77, K-f1 / CWG727 in a non-template
// class): clang 19 and Kiln 76435783a both keep the dependent
// explicit-specifier of an in-class explicit specialization of a
// constructor template of a non-template class (Kiln WP-3794). Side A:
// W(short) is explicit (N = 1), v calls f(...); side B: not explicit
// (N = 4), v calls f(W).
#ifndef B
constexpr int N = 1;
#else
constexpr int N = 4;
#endif
struct W { template <class U> explicit(sizeof(U) > N) W(U) {} template <> W(short) {} };
int f(W);
int f(...);
short s = 0;
int v = f(s);
#ifdef PROOF
#ifndef B
static_assert(!__is_convertible(short, W));
#else
static_assert(__is_convertible(short, W));
#endif
#endif
