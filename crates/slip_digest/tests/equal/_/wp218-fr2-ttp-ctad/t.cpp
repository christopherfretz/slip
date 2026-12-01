#include "side.h"
// std: c++20
// WP-218 fix round 2, MF-1 (review b Q2, over-refusal by ledger row 54's
// guard): CTAD through a template template parameter, `TT(i)`, is valid
// C++17 (clang 19 and Kiln agree: `mk<H2>(1)` is `H2<int>`,
// `.build/review-218/b/clang/q2.cpp` V=4). Kiln types the pattern's `TT(i)`
// (a `CXXUnresolvedConstructExpr`) with a CTAD placeholder whose `deduced` is
// `None`, not `QualType::DEPENDENT` (Kiln request in the 2026-12-03 batch).
// Before fix round 2 `walk::var_ctad_undeduced` tripped on it and every unit
// of the TU was refused `kiln/var-template-ctad-undeduced`, `unrelated`
// included; the gate now reads only name expressions. The pair is the same
// file on both sides: it is equal.
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
template <template <class> class TT> auto mk(int i) { return TT(i); }
auto m = mk<H2>(1);
int unrelated(int x) { return x + 1; }
