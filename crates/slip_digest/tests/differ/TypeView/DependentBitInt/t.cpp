#include "side.h"
// §4.3 TypeView `DependentBitInt`.
#ifdef B
template <int N> struct S { int m; };
#else
template <int N> struct S { _BitInt(N) m; };
#endif
