#include "side.h"
// std: c++20
// WP-218 re-check c, WA-1 (ledger row 81, Kiln batch item 31): a dependent
// class template argument deduction in a new-expression of a template
// pattern, the overload chosen from it (`use` is `long` on side A and `int`
// on side B in clang 19 `-DPROOF`). Fixed in WP-233 by Kiln WP-3880
// (pin 7445c40de): `new H2(t)` is now type-dependent, so `f`'s pattern
// records `pick`'s lookup set and `use` changes between sides.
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
