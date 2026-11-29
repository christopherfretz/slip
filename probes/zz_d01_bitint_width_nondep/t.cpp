#include "side.h"
#ifdef B
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) v;
#else
_BitInt(8) v;
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(v), _BitInt(9)));
#else
static_assert(__is_same(decltype(v), _BitInt(8)));
#endif
#endif
