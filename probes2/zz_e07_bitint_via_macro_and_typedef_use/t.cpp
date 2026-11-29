#include "side.h"
#define W (8 + __is_same(__typeof_unqual__(_Atomic int), int))
#ifdef B
int g(_BitInt(W));
#else
int g(_BitInt(8));
#endif
#ifdef PROOF
#ifdef B
static_assert(__is_same(decltype(g), int(_BitInt(9))));
#else
static_assert(__is_same(decltype(g), int(_BitInt(8))));
#endif
#endif
