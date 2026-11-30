#include "side.h"
// §4.3 TypeView `DependentBitInt`.
#ifdef B
template <int N> struct S { void (*m)(int, _BitInt(N)); };
#else
template <int N> struct S { void (*m)(_BitInt(N), int); };
#endif
