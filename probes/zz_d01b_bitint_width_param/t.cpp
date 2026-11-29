#include "side.h"
#ifdef B
int f(_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) x);
#else
int f(_BitInt(8) x);
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(f), int(_BitInt(9))));
#else
static_assert(__is_same(decltype(f), int(_BitInt(8))));
#endif
#endif
