#include "side.h"
// §4.3 TypeView `DependentSizedArray.elem`.
#ifdef B
template <int N> struct S { long m[N]; };
#else
template <int N> struct S { int m[N]; };
#endif
