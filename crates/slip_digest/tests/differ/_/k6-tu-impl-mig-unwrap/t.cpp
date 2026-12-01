#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K6, re-check e WA-e1): re-check e's q9, side
// A of the pair `relocate old => :: nu`. Clang deduces `H<W<old::X>>`
// (the implicit guide from `H(W<T>)` is explicit, since
// `old::operator==` is chosen); on side B, `H<nu::X>`. Kiln reads the
// guide as `explicit(true)` on both sides, and `v4` read equal. Every
// unit of the TU was refused before WP-218 (`walk::refuse_k6_tu`).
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
template <class T> struct W { T t; };
template <class T> struct Un { using type = T; };
template <class T> struct Un<W<T>> { using type = int; };
template <class T> struct H { H(T); explicit(!(typename Un<T>::type{} == typename Un<T>::type{})) H(W<T>); };
#ifndef B
H v4 = W<old::X>{};
#else
H v4 = W<nu::X>{};
#endif
