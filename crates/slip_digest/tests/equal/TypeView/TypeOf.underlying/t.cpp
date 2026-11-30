#include "side.h"
// §4.3 TypeView `TypeOf.underlying`: non-dependent typeof is sugar.
#ifdef B
int v;
#else
__typeof__(1) v;
#endif
