#include "side.h"
// std: c++20
// WP-218 re-check c, WA-1 (ledger row 55, Kiln batch item 31): a dependent
// class template argument deduction in a new-expression of a template
// pattern, the overload chosen from it. clang 19: `use` is `long` on side A
// and `int` on side B, which declares `pick(H2<int> *)` (`-DPROOF`; the
// reviewer's `.build/review-218/c/clang/newctad.cpp`). At the pin Kiln
// records `new H2(t)`'s allocated type as the placeholder with `deduced`
// `None`, not dependent, so the new-expression is not type-dependent and
// `pick` is bound at the definition: `long` on both sides.
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
long pick(const void *);
#ifdef B
int pick(H2<int> *);
#define EXP int
#else
#define EXP long
#endif
template <class T> auto f(T t) { return pick(new H2(t)); }
auto use = f(1);
#ifdef PROOF
static_assert(__is_same(decltype(use), EXP));
#endif
