#include "side.h"
using AI = _Atomic int;
using AI2 = AI;
template <class T> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<const __typeof_unqual__(AI2)> { static constexpr int v = 1; };
#else
template <> struct X<const AI2> { static constexpr int v = 1; };
#endif
int use = X<const int>::v;
#ifdef PROOF
#ifdef B
static_assert(X<const int>::v == 1);
#else
static_assert(X<const int>::v == 0);
#endif
#endif
