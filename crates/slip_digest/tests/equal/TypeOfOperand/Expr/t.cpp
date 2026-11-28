#include "side.h"
// §4.3 TypeOfOperand `Expr`: non-dependent typeof(expr) is sugar.
int a;
#ifdef B
int v;
#else
__typeof__(a) v;
#endif
