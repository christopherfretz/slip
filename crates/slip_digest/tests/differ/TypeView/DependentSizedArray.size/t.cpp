#include "side.h"
// §4.3 TypeView `DependentSizedArray.size`.
#ifdef B
template <int N> struct S { int m[N + 1]; };
#else
template <int N> struct S { int m[N]; };
#endif
