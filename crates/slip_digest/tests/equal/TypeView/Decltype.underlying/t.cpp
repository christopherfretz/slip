#include "side.h"
// §4.3 TypeView `Decltype.underlying`: non-dependent decltype is sugar.
#ifdef B
int v;
#else
decltype(1) v;
#endif
