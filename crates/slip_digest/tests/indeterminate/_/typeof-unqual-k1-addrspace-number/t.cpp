#include "side.h"
// WP-106 fix round 4 (MF, re-check d's e01): K1 in an `address_space`
// number, of which Kiln keeps only the folded space (K8), here K1 over an
// address space itself, with no `_Atomic` in the unit. clang reads
// address space 2; Kiln reads 1, the same as `address_space(1)` written.
__attribute__((address_space(1 + __is_same(__typeof_unqual__(__attribute__((address_space(3))) int), int)))) int *p;
#ifdef PROOF
static_assert(__is_same(decltype(p), __attribute__((address_space(2))) int *));
#endif
