#include "side.h"
// WP-106 fix round 4 (SF-2, re-check d's `zz_m2_addrspace_k4`): K1 over
// an address space alone (no `_Atomic` in the unit), at a K4 position:
// the specialisation's first declaration is `X<false>`, so its arguments
// as written hold no sugar. clang reads `X<true>` (`X<true>().f()` is
// `long`); Kiln reads `X<false>`. The gate (`arena_holds_unqual_typeof`)
// must count `ExtQual` among the kinds K1 misreads, or this is a silent
// equal against `template <> struct X<false> { long f(); };`.
// WP-218: Kiln WP-3735 with WP-3800 fixed K1 over an address space at `76435783a`, so the TU is no longer
// refused. Side B writes the old misreading: the pair must differ, which
// asserts the fixed reading (a silent equal before the fix).
template <bool> struct X { int f(); };
#ifndef B
template <> struct X<false>;
template <> struct X<__is_same(__typeof_unqual__(__attribute__((address_space(1))) int), int)> { long f(); };
#else
template <> struct X<false> { long f(); };
#endif
#if defined(PROOF) && !defined(B)
static_assert(__is_same(decltype(X<true>().f()), long));
static_assert(__is_same(__typeof_unqual__(__attribute__((address_space(1))) int), int));
#endif
