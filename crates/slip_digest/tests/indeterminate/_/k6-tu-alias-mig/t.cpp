#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q1, side
// A. CTAD through an alias template whose target's guide has a
// value-dependent explicit-specifier. Every unit of the TU is refused
// (`walk::refuse_k6_tu`).
template <class T, class U> constexpr bool operator==(const T&, const U&) { return true; }
// a dependency that stays in the old root
namespace old { template <class T> constexpr bool operator==(const T&, const T&) { return false; } }
#ifndef B
namespace old { struct X {}; }
#else
namespace nu { struct X {}; }
#endif
template <class T> struct G { G(T); template <class U> G(U, int = 0); };
template <class U> explicit(!(U{} == U{})) G(U) -> G<long>;
template <class T> using GA = G<T>;
#ifndef B
GA v1 = old::X{};
#else
GA v1 = nu::X{};
#endif
