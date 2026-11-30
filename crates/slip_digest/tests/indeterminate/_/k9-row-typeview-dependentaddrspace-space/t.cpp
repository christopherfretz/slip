#include "side.h"
// §4.3 TypeView `DependentAddrSpace.space`.
#ifdef B
template <int N> struct S { __attribute__((address_space(N + 1))) int *m; };
#else
template <int N> struct S { __attribute__((address_space(N))) int *m; };
#endif
