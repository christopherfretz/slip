#include "side.h"
// §4.3 TypeView `Decltype.underlying`: non-dependent decltype is sugar.
int x;
#ifdef B
int v;
#else
decltype(x) v;
#endif
