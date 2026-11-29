#include "side.h"
int h(int) noexcept;
template <class T> int h(T);
template <bool> struct X { static constexpr int v = 0; };
#ifdef B
template <> struct X<noexcept(h(static_cast<__typeof_unqual__(_Atomic int)>(0)))> { static constexpr int v = 1; };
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
