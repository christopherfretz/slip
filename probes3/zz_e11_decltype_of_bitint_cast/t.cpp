#include "side.h"
#ifdef B
decltype((_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)))0) x;
#else
decltype((_BitInt(8))0) x;
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(x), _BitInt(9)));
#else
static_assert(__is_same(decltype(x), _BitInt(8)));
#endif
#endif
