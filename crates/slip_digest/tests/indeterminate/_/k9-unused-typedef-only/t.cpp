#include "side.h"
// WP-106 fix round 5 (MF-1): the only address space of the TU is in a
// typedef no declaration uses. Nothing deduces from an address-space
// lvalue, so this is an over-refusal: the type arena holds the `ExtQual`
// and the whole-TU rule refuses every unit all the same.
typedef __attribute__((address_space(1))) int G;
int v;
int f(int x) { return x + v; }
#ifdef PROOF
static_assert(!__is_same(G, int));
#endif
