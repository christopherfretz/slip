#include "side.h"
// std: c++20
// WP-218 fix round 1, review SF-1 (ledger row 80): side B adds a deduction
// guide changing what `vt2<int>` deduces (`H2<int> *` on side A, `H2<long> *`
// on side B; `-DPROOF` and `-DB -DPROOF` pass in clang 19). Fixed in WP-233
// by Kiln WP-3912 (pin 7445c40de): Kiln now deduces `vt2<int>` and reports
// `changed use`.
template <class T> struct H2 { H2(T) {} };
#ifdef B
H2(int) -> H2<long>;
#endif
template <class T> inline H2 vt2 = T{};
auto *use = &vt2<int>;
#ifdef PROOF
#ifndef B
static_assert(__is_same(decltype(vt2<int>), H2<int>));
#else
static_assert(__is_same(decltype(vt2<int>), H2<long>));
#endif
#endif
