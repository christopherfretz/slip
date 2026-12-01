#include "side.h"
// WP-106 fix round 3 (Y27): `__typeof_unqual__` of a dependent address
// space (`DependentAddrSpace`): clang strips the address space at
// instantiation, Kiln keeps it (K1), so `m` is refused.
// WP-218: Kiln WP-3800 fixed K9 at the pin `76435783a`,
// so the TU is no longer refused; side A and side B are the same file and
// the pair is equal (clang 19 checked with `-DPROOF`).
template <int N> struct S {
    __typeof_unqual__(__attribute__((address_space(N))) int) *m;
};
