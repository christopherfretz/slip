#include "side.h"
// std: c++20
// WP-218 fix round 4, SF-1 (re-check d D25; ledger row 81, Kiln batch item
// 31): a class template argument deduction in a new-expression whose
// argument is value-dependent only (`N`, an `int` non-type template
// parameter). It is not type-dependent, so clang 19 deduces `H2<int>` at the
// definition and binds `pick` there: side B, which declares
// `pick(H2<int> *)` before the template, has `use` as `int`; side A `long`
// (`-DPROOF`; `.build/review-218/d/clang/d.cpp` V=25). At the pin Kiln
// records the allocated type with `deduced` `None` and picks `long` on both
// sides, so row 81's guard refuses the TU. Kiln's fix must deduce here, not
// make it dependent (`differ/_/wp218-fr4-r3-value-dependent-new-after`).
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
