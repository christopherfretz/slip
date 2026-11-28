#include "side.h"
// §4.3 TypeOfOperand `Expr.0`: two expressions of same type in typeof.
int a, b;
#ifdef B
__typeof__(b) v;
#else
__typeof__(a) v;
#endif
