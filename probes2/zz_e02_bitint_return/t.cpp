#include "side.h"
#ifdef B
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) f();
#else
_BitInt(8) f();
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(f()), _BitInt(9)));
#else
static_assert(__is_same(decltype(f()), _BitInt(8)));
#endif
#endif
