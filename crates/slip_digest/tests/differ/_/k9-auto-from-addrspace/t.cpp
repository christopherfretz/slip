#include "side.h"
// WP-106 fix round 5 (MF-1, re-check e's w01): Kiln K9. Deducing from an
// lvalue whose type has an address space, Kiln keeps the address space;
// clang's lvalue-to-rvalue conversion drops it, so `g1` is `int`. Kiln
// reads `AS1 int`, the same as `AS1 int g1 = g;` written, which was a
// silent equal. The type arena holds an `ExtQual`, so every unit of the
// TU is refused (`walk::refuse_k9_tu`).
// WP-218: Kiln WP-3800 fixed K9 at `76435783a`, so the TU is no longer
// refused. Side B writes the old misreading: the pair must differ, which
// asserts the fixed reading (a silent equal before the fix).
#define AS1 __attribute__((address_space(1)))
AS1 int g;
#ifndef B
auto g1 = g;
#else
AS1 int g1 = g;
#endif
#if defined(PROOF) && !defined(B)
static_assert(__is_same(decltype(g1), int));
static_assert(!__is_same(AS1 int, int));
#endif
