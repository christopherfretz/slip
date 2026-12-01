#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K-e1, re-check e SL-e1): re-check e's k2,
// `S2`. A value-dependent explicit-specifier with no operator lookup:
// clang keeps `explicit(sizeof(U) > 0)`, true for `a::X`, so `a::X`
// does not convert to `S2`; Kiln read the specialization as not
// explicit and `__is_convertible` as true. Before WP-218 every unit of the TU
// was refused (`walk::refuse_k6_tu`).
// WP-218: Kiln WP-3794 (`da7f2a3ba`) fixed K-e1 at `76435783a`: the
// explicit specialization keeps the template's evaluated explicit-specifier,
// so the TU is no longer refused. Side B raises the bound so the specialization is not explicit: the pair must differ.
namespace a { struct X {}; }
#ifndef B
struct S2 { template <class U> constexpr explicit(sizeof(U) > 0) S2(U) {} };
#else
struct S2 { template <class U> constexpr explicit(sizeof(U) > 4096) S2(U) {} };
#endif
template <> constexpr S2::S2(a::X) {}
constexpr bool vc2 = __is_convertible(a::X, S2);
#if defined(PROOF) && !defined(B)
static_assert(!vc2);
#elif defined(PROOF)
static_assert(vc2);
#endif
