#include "side.h"
template <class F> struct FT { static constexpr int v = 0; };
#ifdef B
template <> struct FT<void(const __typeof_unqual__(_Atomic int))> { static constexpr int v = 1; };
#else
template <> struct FT<void(const _Atomic int)> { static constexpr int v = 1; };
#endif
int use = FT<void(int)>::v;
#ifdef PROOF
#ifdef B
static_assert(FT<void(int)>::v == 1);
#else
static_assert(FT<void(int)>::v == 0);
#endif
#endif
