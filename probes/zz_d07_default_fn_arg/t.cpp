#include "side.h"
#ifdef B
int f(int x = __is_same(__typeof_unqual__(_Atomic int), int));
#else
int f(int x = false);
#endif
