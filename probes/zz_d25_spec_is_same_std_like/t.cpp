#include "side.h"
template <class A, class B2> constexpr bool is_same_v = false;
template <class A> constexpr bool is_same_v<A, A> = true;
template <bool> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<is_same_v<const __typeof_unqual__(_Atomic int), const int>> { static constexpr int v = 1; };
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
