#include "side.h"
// §4.3 TypeView `Decltype.expr`: non-dependent decltype expression is sugar.
int x, y;
#ifdef B
decltype(y) v;
#else
decltype(x) v;
#endif
