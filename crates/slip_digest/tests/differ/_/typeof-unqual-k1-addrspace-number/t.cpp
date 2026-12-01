#include "side.h"
// WP-106 fix round 4 (MF, re-check d's e01): K1 in an `address_space`
// number, of which Kiln keeps only the folded space (K8), here K1 over an
// address space itself, with no `_Atomic` in the unit. clang reads
// address space 2; Kiln reads 1, the same as `address_space(1)` written.
// WP-218: Kiln WP-3735 with WP-3800 fixed K1 over an address space at `76435783a`, so the TU is no longer
// refused. Side B writes the old misreading: the pair must differ, which
// asserts the fixed reading (a silent equal before the fix).
#ifndef B
__attribute__((address_space(1 + __is_same(__typeof_unqual__(__attribute__((address_space(3))) int), int)))) int *p;
#else
__attribute__((address_space(1))) int *p;
#endif
#if defined(PROOF) && !defined(B)
static_assert(__is_same(decltype(p), __attribute__((address_space(2))) int *));
#endif
