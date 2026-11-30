#include "side.h"
// §4.3 TypeView `DependentBitInt.width`.
#ifdef B
template <int N> struct S { _BitInt(N + 1) m; };
#else
template <int N> struct S { _BitInt(N) m; };
#endif
