#include "side.h"
// std: c++20
// WP-218 fix round 4, SF-1 (re-check d D25; ledger row 81, Kiln batch item
// 31): CTAD in a new-expression whose argument is value-dependent only (`N`).
// Clang 19 deduces `H2<int>` at the definition and binds `pick` there (`int`
// on side B, `long` on side A; `-DPROOF`). Fixed in WP-233 by Kiln WP-3880
// (pin 7445c40de), which deduces it at the definition (changing `f` and `use`;
// `differ/_/wp218-fr4-r3-value-dependent-new-after` pins the after-template case).
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
long pick(const void *);
#ifdef B
int pick(H2<int> *);
#define EXP int
#else
#define EXP long
#endif
template <int N> auto f() { return pick(new H2(N)); }
auto use = f<1>();
#ifdef PROOF
static_assert(__is_same(decltype(use), EXP));
#endif
