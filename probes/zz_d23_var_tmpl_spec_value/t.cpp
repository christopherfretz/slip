#include "side.h"
template <bool> constexpr int vt = 0;
#ifdef B
template <> constexpr int vt<__is_same(__typeof_unqual__(_Atomic int), int)> = 1;
#else
template <> constexpr int vt<false> = 1;
#endif
int use = vt<true>;
#ifdef PROOF
#ifdef B
static_assert(vt<true> == 1);
#else
static_assert(vt<true> == 0);
#endif
#endif
