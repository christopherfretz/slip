#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's p4, the
// side with the added guide (here side A). Every unit of the TU is
// refused (`walk::refuse_k6_tu`).
template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
#ifndef B
template <class U> explicit(sizeof(U) == 0) G(U) -> G<long>;
#endif
template <class T> using GA = G<T>;
struct X {};
GA v1 = X{};
G v2 = X{};
