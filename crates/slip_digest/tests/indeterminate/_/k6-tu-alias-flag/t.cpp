#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q5, side
// A. The guide's explicit-specifier reads a variable the pair changes.
// Every unit of the TU is refused (`walk::refuse_k6_tu`).
#ifndef B
constexpr bool flag = true;
#else
constexpr bool flag = false;
#endif
template <class T> struct G { G(T); template <class U> G(U, int = 0); };
template <class U> explicit(flag && sizeof(U) > 0) G(U) -> G<long>;
template <class T> using GA = G<T>;
struct X {};
GA v1 = X{};
