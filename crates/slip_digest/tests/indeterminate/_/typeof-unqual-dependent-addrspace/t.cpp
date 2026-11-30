#include "side.h"
// WP-106 fix round 3 (Y27): `__typeof_unqual__` of a dependent address
// space (`DependentAddrSpace`): clang strips the address space at
// instantiation, Kiln keeps it (K1), so `m` is refused.
template <int N> struct S {
    __typeof_unqual__(__attribute__((address_space(N))) int) *m;
};
