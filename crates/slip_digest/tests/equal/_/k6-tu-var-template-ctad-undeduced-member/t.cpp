#include "side.h"
// std: c++20
// WP-218 fix round 1, review SF-1 (former ledger row 80 refusal): static data
// member template CTAD (`.build/review-218/clang/ksm3.cpp`). Fixed in WP-233
// by Kiln WP-3912 (pin 7445c40de): Kiln now deduces `SM::vt2<int>` as
// `H2<int>` matching clang 19, so the TU is no longer refused and this pair
// is equal.
template <class T> struct H2 { H2(T) {} };
struct SM { template <class T> static inline H2 vt2 = T{}; };
auto *use = &SM::vt2<int>;
#ifdef PROOF
static_assert(__is_same(decltype(SM::vt2<int>), H2<int>));
#endif
