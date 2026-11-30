#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q10,
// side A. The alias guide takes a pointer, and its explicit-specifier
// calls a function ADL finds. Every unit of the TU is refused
// (`walk::refuse_k6_tu`).
constexpr bool tweak(...) { return false; }
// a dependency that stays in the old root
namespace old { template <class T> constexpr bool tweak(const T &) { return true; } }
#ifndef B
namespace old { struct X {}; }
#else
namespace nu { struct X {}; }
#endif
template <class T> struct G { G(T); template <class U> G(U, int = 0); };
template <class U> explicit(tweak(U{})) G(U *) -> G<long>;
template <class T> using GA = G<T>;
#ifndef B
GA v1 = (old::X *)nullptr;
#else
GA v1 = (nu::X *)nullptr;
#endif
