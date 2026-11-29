#include "side.h"
#ifdef B
int a[1 + __is_same(__typeof_unqual__(_Atomic int), int)];
#else
int a[1];
#endif
#ifdef PROOF
#ifdef B
static_assert(sizeof(a) == 8);
#else
static_assert(sizeof(a) == 4);
#endif
#endif
