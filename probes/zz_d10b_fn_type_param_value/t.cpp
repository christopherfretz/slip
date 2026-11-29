#include "side.h"
#ifdef B
void (*fp)(_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)));
#else
void (*fp)(_BitInt(8));
#endif
