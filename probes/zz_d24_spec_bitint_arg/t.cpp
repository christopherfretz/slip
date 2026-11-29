#include "side.h"
template <class T> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))> { static constexpr int v = 1; };
#else
template <> struct X<_BitInt(8)> { static constexpr int v = 1; };
#endif
int use = X<_BitInt(9)>::v;
#ifdef PROOF
#ifdef B
static_assert(X<_BitInt(9)>::v == 1);
#else
static_assert(X<_BitInt(9)>::v == 0);
#endif
#endif
