#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q6, the
// side with the added guide (side B of the pair; here side A). Adding a
// guide with a value-dependent explicit-specifier changes clang's
// deduction through the alias; the unit with the guide is refused.
// Every unit of the TU is refused (`walk::refuse_k6_tu`).
template <class T> struct G { G(T); template <class U> G(U, int = 0); };
#ifndef B
template <class U> explicit(sizeof(U) == 0) G(U) -> G<long>;
#endif
template <class T> using GA = G<T>;
struct X {};
GA v1 = X{};
