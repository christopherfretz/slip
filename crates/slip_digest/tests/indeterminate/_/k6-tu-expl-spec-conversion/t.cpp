#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K-e1, re-check e SL-e1): re-check e's k3, an
// explicit specialization of a conversion function template. Every unit
// of the TU is refused (`walk::refuse_k6_tu`).
namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
struct S { template <class U> constexpr explicit(!(U{} == U{})) operator U() const { return U{}; } };
template <> constexpr S::operator a::X() const { return a::X{}; }
constexpr bool vk3 = __is_convertible(S, a::X);
#ifdef PROOF
static_assert(vk3);
#endif
