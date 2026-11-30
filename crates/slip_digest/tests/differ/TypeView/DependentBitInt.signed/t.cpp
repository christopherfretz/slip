#include "side.h"
// §4.3 TypeView `DependentBitInt.signed`.
#ifdef B
template <int N> struct S { unsigned _BitInt(N) m; };
#else
template <int N> struct S { _BitInt(N) m; };
#endif
