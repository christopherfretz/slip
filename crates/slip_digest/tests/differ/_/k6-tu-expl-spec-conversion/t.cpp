#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K-e1, re-check e SL-e1): re-check e's k3, an
// explicit specialization of a conversion function template. Before
// WP-218 every unit of the TU was refused (`walk::refuse_k6_tu`).
// WP-218: Kiln WP-3794 (`da7f2a3ba`) fixed K-e1 at `76435783a`: the
// explicit specialization keeps the template's evaluated explicit-specifier,
// so the TU is no longer refused. Side B declares a better `a::operator==` returning `false`, which makes the specialization explicit: the pair must differ.
namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
#ifdef B
namespace a { constexpr bool operator==(X, X) { return false; } }
#endif
struct S { template <class U> constexpr explicit(!(U{} == U{})) operator U() const { return U{}; } };
template <> constexpr S::operator a::X() const { return a::X{}; }
constexpr bool vk3 = __is_convertible(S, a::X);
#if defined(PROOF) && !defined(B)
static_assert(vk3);
#elif defined(PROOF)
static_assert(!vk3);
#endif
