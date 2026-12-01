#include "side.h"
// WP-106 fix round 5 (MF-1): the only address space of the TU is a
// value-dependent one in a template never instantiated, so the type arena
// holds a `DependentAddrSpace` and no `ExtQual`. Nothing here deduces from
// an address-space lvalue, so this is an over-refusal: the whole-TU rule
// refuses every unit all the same. Pins the `DependentAddrSpace` arm of
// `types::arena_holds_addr_space`.
// WP-218: Kiln WP-3800 fixed K9 at the pin `76435783a`,
// so the TU is no longer refused; side A and side B are the same file and
// the pair is equal (clang 19 checked with `-DPROOF`).
template <int N> struct S { __attribute__((address_space(N))) int *m; int k; };
int v;
#ifdef PROOF
static_assert(sizeof(v) == sizeof(int));
#endif
