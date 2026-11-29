#include "side.h"
// §4.3 TypeView `Decltype.expr`: non-dependent decltype expression is sugar.
#ifdef B
decltype(2) v;
#else
decltype(1) v;
#endif
