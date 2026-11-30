#include "side.h"
// §4.3 TypeView `Decayed.adjusted`: adjusted pointer type.
#ifdef B
void (*v)(int *);
#else
void (*v)(int[4]);
#endif
