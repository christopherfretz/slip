#include "side.h"
// WP-106 FR2 (WA3 / n27 / Kiln WP-3735): non-dependent __typeof_unqual__(address_space(1) int) refused until Kiln WP-3735 strips address spaces.
// WP-218: Kiln WP-3735 with WP-3800 fixed K1 over an address space at `76435783a`, so the TU is no longer
// refused. Side B writes the old misreading: the pair must differ, which
// asserts the fixed reading (a silent equal before the fix).
#ifndef B
__typeof_unqual__(__attribute__((address_space(1))) int) *v;
#else
__attribute__((address_space(1))) int *v;
#endif
#if defined(PROOF) && !defined(B)
static_assert(__is_same(decltype(v), int *));
#endif
