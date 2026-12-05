#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's p3, side
// A. A guide's explicit-specifier reads a variable the pair changes;
// through an alias and directly. Before WP-218 every unit of the TU was refused
// (`walk::refuse_k6_tu`).
// WP-218: Kiln WP-3794 (`da7f2a3ba`) fixed K6 at `76435783a`: a synthesized deduction guide keeps and evaluates the constructor's explicit-specifier,
// so the TU is no longer refused and the pair differs as clang 19 reads it
// (the deduced types checked against clang; `-DPROOF` where the file has it).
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
