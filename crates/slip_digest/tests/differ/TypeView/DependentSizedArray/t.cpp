#include "side.h"
// §4.3 TypeView `DependentSizedArray`.
#ifdef B
template <int N> struct S { int m[4]; };
#else
template <int N> struct S { int m[N]; };
#endif
