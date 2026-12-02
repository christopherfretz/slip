#include "side.h"
// std: c++20
// WP-218 fix round 3 (review b L16, fix round 3 W5; former ledger row 81
// over-refusal): `new TT(i)` through a template template parameter. Fixed in
// WP-233 by Kiln WP-3880 (pin 7445c40de), which records the placeholder as
// dependent, so the TU is no longer refused and this pair is equal.
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
template <template <class> class TT> void g(int i) { delete new TT(i); }
void u() { g<H2>(1); }
