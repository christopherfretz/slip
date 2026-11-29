#include "side.h"
template <class T> concept C = __is_same(T, const int);
template <bool> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<C<const __typeof_unqual__(_Atomic int)>> { static constexpr int v = 1; };
#else
template <> struct X<false> { static constexpr int v = 1; };
#endif
int use = X<true>::v;
#ifdef PROOF
#ifdef B
static_assert(X<true>::v == 1);
#else
static_assert(X<true>::v == 0);
#endif
#endif
