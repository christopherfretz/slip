#include "side.h"
#ifdef B
unsigned _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) u = 0;
#else
unsigned _BitInt(8) u = 0;
#endif
