#include "side.h"
#ifdef B
__attribute__((address_space(1 + __is_same(__typeof_unqual__(_Atomic int), int)))) int *p;
#else
__attribute__((address_space(1))) int *p;
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(p), __attribute__((address_space(2))) int *));
#else
static_assert(!__is_same(decltype(p), __attribute__((address_space(2))) int *));
#endif
#endif
