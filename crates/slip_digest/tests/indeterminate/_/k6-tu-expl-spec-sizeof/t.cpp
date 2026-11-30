#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K-e1, re-check e SL-e1): re-check e's k2,
// `S2`. A value-dependent explicit-specifier with no operator lookup:
// clang keeps `explicit(sizeof(U) > 0)`, true for `a::X`, so `a::X`
// does not convert to `S2`; Kiln reads the specialization as not
// explicit and `__is_convertible` as true. Every unit of the TU is
// refused (`walk::refuse_k6_tu`).
namespace a { struct X {}; }
struct S2 { template <class U> constexpr explicit(sizeof(U) > 0) S2(U) {} };
template <> constexpr S2::S2(a::X) {}
constexpr bool vc2 = __is_convertible(a::X, S2);
#ifdef PROOF
static_assert(!vc2);
#endif
