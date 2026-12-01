#include "side.h"
// std: c++20
// WP-218 fix round 3: ledger row 51's known over-refusal (review b L16,
// fix round 3 W5). In a pattern, Kiln records `new TT(i)` through a
// template template parameter with an undeduced CTAD placeholder (batch
// item 30), but the expression is type-dependent there, so Kiln binds and
// types it at the instantiation as clang 19 does (`g<H2>` allocates an
// `H2<int>`). Row 51's guard reads the allocated type only, so it refuses
// the whole TU (`kiln/new-ctad-undeduced`). Was part of
// `equal/_/wp218-fr2-ttp-ctad-variants`. When Kiln records the placeholder
// as dependent (item 30 or 31), the refusal goes and this file moves back
// to an `equal` pair.
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
template <template <class> class TT> void g(int i) { delete new TT(i); }
void u() { g<H2>(1); }
