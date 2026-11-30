#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's p3, side
// A. A guide's explicit-specifier reads a variable the pair changes;
// through an alias and directly. Every unit of the TU is refused
// (`walk::refuse_k6_tu`).
#ifndef B
constexpr bool flag = true;
#else
constexpr bool flag = false;
#endif
template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
template <class U> explicit(flag && sizeof(U) > 0) G(U) -> G<long>;
template <class T> using GA = G<T>;
struct X {};
GA v1 = X{};
G v2 = X{};
