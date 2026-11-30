#include "side.h"
// §4.3 TypeView `DependentAddrSpace.pointee`.
#ifdef B
template <int N> struct S { __attribute__((address_space(N))) long *m; };
#else
template <int N> struct S { __attribute__((address_space(N))) int *m; };
#endif
