#include "side.h"
template <bool> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<__is_same(__typeof_unqual__(_Atomic int), int)> { static constexpr int v = 1; };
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
