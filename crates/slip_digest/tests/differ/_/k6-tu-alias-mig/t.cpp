#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q1, side
// A. CTAD through an alias template whose target's guide has a
// value-dependent explicit-specifier. Before WP-218 every unit of the TU was refused
// (`walk::refuse_k6_tu`).
template <class T, class U> constexpr bool operator==(const T&, const U&) { return true; }
// a dependency that stays in the old root
// WP-218: Kiln WP-3794 (`da7f2a3ba`) fixed K6 at `76435783a`: a synthesized deduction guide keeps and evaluates the constructor's explicit-specifier,
// so the TU is no longer refused and the pair differs as clang 19 reads it
// (the deduced types checked against clang; `-DPROOF` where the file has it).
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
