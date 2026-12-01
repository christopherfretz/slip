#include "side.h"
// WP-106 fix round 5 (MF-1, re-check e's w08): K9 through template
// argument deduction and the overload choice. clang deduces `T = int`,
// picks `pick<int>` (`sizeof` 1) and reads `_BitInt(9)`; Kiln deduces
// `T = AS1 int`, fails the substitution, picks `pick(...)` (`sizeof` 2)
// and reads `_BitInt(10)`, the same as `_BitInt(10) v;` written, which was
// a silent equal. Refused whole (`walk::refuse_k9_tu`).
// WP-218: Kiln WP-3800 fixed K9 at `76435783a`, so the TU is no longer
// refused. Side B writes the old misreading: the pair must differ, which
// asserts the fixed reading (a silent equal before the fix).
#define AS1 __attribute__((address_space(1)))
AS1 int g;
template <class T> char pick(T);
short pick(...);
#ifndef B
_BitInt(8 + sizeof(pick(g))) v;
#else
_BitInt(10) v;
#endif
#if defined(PROOF) && !defined(B)
static_assert(__is_same(decltype(v), _BitInt(9)));
#endif
