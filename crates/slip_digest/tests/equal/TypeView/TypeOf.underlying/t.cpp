#include "side.h"
// §4.3 TypeView `TypeOf.underlying`: non-dependent typeof is sugar.
int x;
#ifdef B
int v;
#else
__typeof__(x) v;
#endif
