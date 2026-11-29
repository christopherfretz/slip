#include "side.h"
_Atomic int ai;
template <class T> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<const __typeof_unqual__(decltype(ai))> { static constexpr int v = 1; };
#else
template <> struct X<const decltype(ai)> { static constexpr int v = 1; };
#endif
int use = X<const int>::v;
#ifdef PROOF
#ifdef B
static_assert(X<const int>::v == 1);
#else
static_assert(X<const int>::v == 0);
#endif
#endif
