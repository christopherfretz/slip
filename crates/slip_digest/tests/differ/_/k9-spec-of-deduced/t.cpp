#include "side.h"
// WP-106 fix round 5 (MF-1, re-check e's w05, the regression from fix
// round 4's SF-1): K9 through a specialisation. clang reads `S<int>`;
// Kiln reads `S<AS1 int>`, the same as `S<AS1 int> s;` written, which was
// a silent equal once MF2's case 1 was deleted. Refused whole
// (`walk::refuse_k9_tu`).
// WP-218: Kiln WP-3800 fixed K9 at `76435783a`, so the TU is no longer
// refused. Side B writes the old misreading: the pair must differ, which
// asserts the fixed reading (a silent equal before the fix).
#define AS1 __attribute__((address_space(1)))
template <class T> struct S {};
AS1 int g;
auto g1 = g;
#ifndef B
S<decltype(g1)> s;
#else
S<AS1 int> s;
#endif
#if defined(PROOF) && !defined(B)
static_assert(__is_same(decltype(s), S<int>));
static_assert(!__is_same(S<int>, S<AS1 int>));
#endif
