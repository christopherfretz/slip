#include "side.h"
// WP-106 fix round 3 (G): the pair `equal/TypeOfOperand/Expr` had before
// WP-156 gave `__typeof__(a)` an operand unit naming `a`.
int a;
#ifdef B
int v;
#else
__typeof__(a) v;
#endif
