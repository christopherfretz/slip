#include "side.h"
// std: c++20
// WP-218 fix round 4, SF-1 (re-check d R3; ledger row 77, Kiln batch item
// 31): as `differ/_/wp218-fr4-d25-value-dependent-new`, with side B's
// `pick(H2<int> *)` declared after the template. The new-expression is
// value-dependent only, so clang 19 binds `pick` at the definition, where
// only `pick(const void *)` is visible: `use` is `long` on both sides
// (`.build/review-218/d/clang/d25b.cpp`: the same `f<1>()` is `long`, and a
// type-dependent `new H2(t)` is bound at the instantiation, `int`). If Kiln
// made the value-dependent `new` dependent, `pick` would be bound at the
// instantiation, `use` would be `int` on side B, and this pair would report
// `changed use` (a wrong answer row 77's `None` check no longer catches).
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
long pick(const void *);
template <int N> auto f() { return pick(new H2(N)); }
#ifdef B
int pick(H2<int> *);
#endif
auto use = f<1>();
#ifdef PROOF
static_assert(__is_same(decltype(use), long));
#endif
